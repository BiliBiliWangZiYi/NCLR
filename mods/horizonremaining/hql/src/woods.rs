//! What ties the forests and the hunt to the game: reads the player list, the scoreboard, the chat,
//! the blocks and who is near, and draws what `trees`, `hotf`, `isles` and `hunt` make of it.
//!
//! `WOODS` is always taken before the window's own lock, never while it is held.

use crate::digs::{CUBE, Mark, Slots, draw_slots, edges, far, held_id, middle, read_perks, sees, tell, tracer};
use crate::haul::{Hauls, Kind, RUNS, WHOLE, bare};
use crate::hollows::Fate;
use crate::hotf::{self, Daily};
use crate::hunt::{self, BIOMES, Beast, Goal, Hideyho, Safari, Tour};
use crate::isles::{self, BEACONS, Block, GALATEA, Honey, PLANTS, Ready, TORRHUS, Tuner};
use crate::paint::{self, Painter};
use crate::souls::Guide;
use crate::trees::{self, Details, Gifts, Part, Told};
use crate::ui::World;
use crate::{DATA, Game, board, coords, data, diana, etherwarp, hotm, hud, later, lockable, on, own_feet, own_name, own_place, party, stack, ui};
use mod_api::{ClientHost, CrosshairTarget, DrawContext, EntityRef, Hand, Identifier, MenuClick, MouseButton, SoundPlay, SubmitCustomGeometryEvent, WorldDepth, WorldLine, WorldQuad};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

type Point = [f64; 3];

/// The blocks of text of the forests, in the order of the HUD's.
pub const TEXTS: usize = 9;
const TREE: usize = 0;
const SWEEP: usize = 1;
const TRACKER: usize = 2;
const DAILY: usize = 3;
const HONEY: usize = 4;
const HUNT: usize = 5;
const GOAL: usize = 6;
const FUSION: usize = 7;
const SAFARI: usize = 8;

/// How often the slower things are looked at, in milliseconds, and how far who is near may be.
const OFTEN: u64 = 250;
const NEAR: f64 = 48.0;
/// Between two messages sent, and between two calls that the beacon is ready.
const SPACED: u64 = 1500;
const CALLS: u64 = 9 * 60_000;
/// The plants are looked for a layer at a time, so far around the player.
const AROUND: i32 = 20;
const HIGH: i32 = 10;
/// How long blocks that come after a cut are those of the tree, in milliseconds.
const FLIES: u64 = 10_000;

/// A creature seen: whom to outline.
struct Seen {
    entity: EntityRef,
    beast: Beast,
}
#[derive(Default)]
struct Woods {
    looked: u64,
    area: String,
    /// The tree being cut: its name, how far, who else cuts it.
    tree: Option<(String, u32, String)>,
    sweep: Option<f64>,
    held: String,
    throws: bool,
    /// The logs the axe in hand would cut, whether thrown, for which block, and when they were looked for.
    cuts: Vec<Block>,
    thrown: bool,
    aimed: Option<Block>,
    aims: u64,
    details: Details,
    gifts: Gifts,
    hauls: Hauls,
    lottery: String,
    bees: String,
    honey: Honey,
    /// Whether the beacon was ready when last looked at, and when the player was last told.
    beacon: Option<bool>,
    called: u64,
    /// The plants: those found so far in the layers looked at, and those of the last whole look.
    layer: i32,
    middle: Block,
    finding: Vec<(Block, usize)>,
    plants: Vec<(Block, usize)>,
    kinds: HashMap<mod_api::BlockKey, Option<usize>>,
    /// The numbers written on the blocks of the temples.
    signs: Vec<(Block, String, u32)>,
    solved: bool,
    seen: Vec<Seen>,
    sparkling: BTreeSet<u32>,
    bugs: Vec<(Point, u64, u32)>,
    tour: Tour,
    /// The way of the tour or of a quest.
    way: Option<(String, Guide)>,
    quest: Option<(&'static str, &'static str, Block)>,
    goal: Option<Goal>,
    goal_file: String,
    safari: Safari,
    biome: Option<usize>,
    hides: Hideyho,
    capsules: Option<i64>,
    reeled: bool,
    party: bool,
    sends: Vec<String>,
    sent: u64,
    marks: Vec<Mark>,
}
static WOODS: LazyLock<Mutex<Woods>> = LazyLock::new(Mutex::default);
fn woods() -> MutexGuard<'static, Woods> {
    WOODS.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Whether the player is where there is something to do here, and in the Critter Safari.
static HERE: AtomicBool = AtomicBool::new(false);
static WILD: AtomicBool = AtomicBool::new(false);
/// Whether the water is to be clear, and whether particles are looked at.
static CLEAR: AtomicBool = AtomicBool::new(false);
static BUGS: AtomicBool = AtomicBool::new(false);
/// Whether a Huntaxe is in hand, when it was last pressed, and whether that press went on.
static HUNTAXE: AtomicBool = AtomicBool::new(false);
static PRESSED: AtomicU64 = AtomicU64::new(0);
static PASSES: AtomicBool = AtomicBool::new(false);
/// When a log was last cut near, and the block displays that came: when, and whether they are a tree's.
static CUT: AtomicU64 = AtomicU64::new(0);
static FLYING: Mutex<BTreeMap<u32, (u64, bool)>> = Mutex::new(BTreeMap::new());
fn flying() -> MutexGuard<'static, BTreeMap<u32, (u64, bool)>> {
    FLYING.lock().unwrap_or_else(PoisonError::into_inner)
}
/// The number of the block displays among the kinds of entities, once asked.
static DISPLAYS: AtomicI32 = AtomicI32::new(-1);
/// The whispers and the level of the Heart of the Forest, as last told.
static HEART: Mutex<(Option<u32>, Option<u32>)> = Mutex::new((None, None));
/// What the scoreboard says of the Heart of the Forest.
pub fn heart() -> (Option<u32>, Option<u32>) {
    *HEART.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The world was left.
pub fn leave() {
    let mut w = woods();
    let w = &mut *w;
    w.area.clear();
    (w.tree, w.aimed, w.beacon, w.way, w.biome, w.capsules) = (None, None, None, None, None, None);
    (w.looked, w.aims, w.layer) = (0, 0, 0);
    w.cuts.clear();
    w.finding.clear();
    w.plants.clear();
    w.kinds.clear();
    w.signs.clear();
    w.seen.clear();
    w.sparkling.clear();
    w.bugs.clear();
    w.marks.clear();
    w.sends.clear();
    w.safari.clear();
    w.tour = Tour::default();
    w.hides = Hideyho::default();
    (w.solved, w.reeled) = (false, false);
    [&HERE, &WILD, &BUGS, &HUNTAXE].iter().for_each(|f| f.store(false, Relaxed));
    CUT.store(0, Relaxed);
    DISPLAYS.store(-1, Relaxed);
    flying().clear();
}
fn off() {
    if HERE.swap(false, Relaxed) {
        ui().hud.woods = Default::default();
    }
    [&WILD, &CLEAR, &BUGS, &HUNTAXE].iter().for_each(|f| f.store(false, Relaxed));
}
/// At each tick.
pub fn follow(host: &mut dyn ClientHost) {
    let now = host.millis();
    if !lockable(host) {
        return off();
    }
    CLEAR.store(on(host, "water_fog"), Relaxed);
    let Some(feet) = own_feet(host) else { return };
    let mut w = woods();
    let w = &mut *w;
    if now.saturating_sub(w.looked) >= OFTEN {
        w.looked = now;
        look(host, w, feet, now);
    }
    w.hauls.tick(now);
    w.hauls.save(&Game(host), now);
    if let Some(bar) = w.gifts.late(now) && on(host, "gift_short") {
        let _ = host.chat_line(paint::styled(&bar));
    }
    if !w.sends.is_empty() && now.saturating_sub(w.sent) >= SPACED {
        w.sent = now;
        later().send.push(w.sends.remove(0));
    }
    aim(host, w, now);
    reel(host, w, feet, now);
    grow(host, w, feet);
    if let Some((_, guide)) = &mut w.way {
        guide.track(feet);
    }
}

fn text_of(host: &dyn ClientHost, at: Block) -> Option<String> {
    let level = host.client_session().client_level()?;
    host.block_state_string(level.block_state(host, at)?)
}
/// The logs the axe in hand would cut.
fn aim(host: &dyn ClientHost, w: &mut Woods, now: u64) {
    let (near, thrown) = (on(host, "sweep_logs"), on(host, "sweep_throw") && w.throws);
    let sweep = w.sweep.filter(|_| trees::axe(&w.held) && (near || thrown));
    let Some(sweep) = sweep else {
        w.cuts.clear();
        w.aimed = None;
        return;
    };
    let area = w.area.clone();
    let wood = |at: Block| text_of(host, at).and_then(|s| trees::wood(trees::block(&s), &area));
    let ahead = match host.crosshair_target() {
        Some(CrosshairTarget::Block { pos, .. }) => Some([pos.x, pos.y, pos.z]),
        _ => None,
    };
    if ahead.is_some() && ahead == w.aimed && now.saturating_sub(w.aims) < OFTEN || ahead.is_none() && now.saturating_sub(w.aims) < 100 {
        return;
    }
    (w.aimed, w.aims, w.thrown) = (ahead, now, ahead.is_none());
    w.cuts.clear();
    let target = match ahead {
        Some(at) => Some(at).filter(|_| near),
        None if thrown => {
            let (Some(eye), Some(turn)) = (own_place(host), host.camera()) else { return };
            let solid = |at: Block| text_of(host, at).is_some_and(|s| !trees::block(&s).ends_with("air")) && !host.block_collision(at).is_empty();
            trees::throw(eye, etherwarp::look([turn.yaw, turn.pitch]), turn.pitch, &solid)
        }
        None => None,
    };
    let Some((at, kind)) = target.and_then(|at| Some((at, wood(at)?))) else { return };
    let most = trees::logs(kind, if w.thrown { sweep / 2.0 } else { sweep }).max(1);
    let name = text_of(host, at).map(|s| trees::block(&s).to_owned()).unwrap_or_default();
    // A tree of Torrhus is cut one colour at a time.
    let stem = name.trim_end_matches("_log").trim_end_matches("_wood").to_owned();
    let same = |near: Block| text_of(host, near).is_some_and(|s| {
        let near = trees::block(&s);
        trees::wood(near, &area).is_some() && near.trim_end_matches("_log").trim_end_matches("_wood") == stem
    });
    w.cuts = trees::cut(at, most, &same);
}
/// Tells when the creature on the lasso is to be reeled in.
fn reel(host: &mut dyn ClientHost, w: &mut Woods, feet: Point, now: u64) {
    if !hunt::LASSOS.contains(&w.held.as_str()) || !on(host, "lasso_alert") || !on(host, "notifs_hunt") {
        w.reeled = false;
        return;
    }
    let near = host.client_session().client_level().and_then(|level| level.entities_in(host, feet.map(|n| n - 24.0), feet.map(|n| n + 24.0)));
    let ready = near.unwrap_or_default().iter().any(|e| e.custom_name(host).ok().flatten().is_some_and(|n| data::plain(&n.plain()).trim() == "REEL"));
    if ready && !w.reeled {
        ui().hud.announce("lasso_alert", "REEL !".into(), Game(host).say("hql.lasso.now"), now);
        let _ = host.play_local_sound(&SoundPlay::ui("minecraft:block.note_block.pling"), 0);
    }
    w.reeled = ready;
}
/// Looks at one layer of blocks for the plants.
fn grow(host: &dyn ClientHost, w: &mut Woods, feet: Point) {
    let wanted: Vec<usize> = (0..PLANTS.len()).filter(|n| PLANTS[*n].3 == w.area && on(host, PLANTS[*n].0)).collect();
    if wanted.is_empty() {
        w.plants.clear();
        return;
    }
    let Some(level) = host.client_session().client_level() else { return };
    if w.layer == 0 {
        w.middle = coords::block(feet);
        w.finding.clear();
    }
    let [x, y, z] = w.middle;
    let y = y - HIGH + w.layer;
    for at in (-AROUND..=AROUND).flat_map(|a| (-AROUND..=AROUND).map(move |b| [x + a, y, z + b])) {
        let Some(state) = level.block_state(host, at) else { continue };
        let kind = *w.kinds.entry(state.block()).or_insert_with(|| {
            let text = host.block_state_string(state)?;
            PLANTS.iter().position(|p| p.1 == trees::block(&text))
        });
        let Some(kind) = kind.filter(|k| wanted.contains(k)) else { continue };
        // A honeyhive is of use when full, and one over a fence is a pot of honeycomb.
        if PLANTS[kind].1 == "bee_nest" {
            let full = host.block_state_string(state).is_some_and(|s| s.contains("honey_level=5"));
            if !full || text_of(host, [at[0], at[1] + 1, at[2]]).is_some_and(|s| s.contains("birch_fence")) {
                continue;
            }
        }
        if w.finding.len() < 200 {
            w.finding.push((at, kind));
        }
    }
    w.layer += 1;
    if w.layer > 2 * HIGH {
        w.layer = 0;
        w.plants = std::mem::take(&mut w.finding);
    }
}

/// Reads all that needn't be read at each tick.
fn look(host: &dyn ClientHost, w: &mut Woods, feet: Point, now: u64) {
    let game = Game(host);
    let area = crate::souls::island(&game.area()).to_owned();
    if area != w.area {
        w.area.clone_from(&area);
        w.way = None;
    }
    let (isle, wild) = (area == GALATEA || area == TORRHUS, hunt::safari(&area));
    let forest = isle || wild || area == "The Park" || area == "Hub";
    HERE.store(true, Relaxed);
    WILD.store(wild, Relaxed);
    BUGS.store(area == GALATEA && on(host, "mob_marks"), Relaxed);

    let held = host.local_held_stack(Hand::Main);
    let id = held_id(held.as_ref());
    if id != w.held {
        let lines = held.as_ref().map(|s| game.lines(s)).unwrap_or_default();
        w.throws = trees::axe(&id) && trees::throws(&id, &lines);
        HUNTAXE.store(id.contains("HUNTAXE") || lines.iter().any(|l| data::plain(l).contains("Ability: Absorptio")), Relaxed);
        w.held = id;
    }
    let unix = hud::unix();
    let tab: Vec<String> = if forest { host.client_session().client_tab_list().iter().flat_map(|t| &t.entries).map(|e| data::plain(&board::flat(&e.display))).collect() } else { Vec::new() };
    w.sweep = tab.iter().find_map(|l| trees::sweep(l));
    w.biome = if wild { board::latest().rows.iter().find_map(|r| hunt::biome(&data::plain(r))) } else { None };
    near(host, w, feet, now, unix);
    if isle {
        beacon(host, w, &tab, now);
        temples(host, w, feet);
    } else {
        w.signs.clear();
    }
    if wild {
        capsules(host, w);
        w.hides.follow(feet, now);
    }
    ways(host, w, feet);
    let own_way = w.way.as_ref().map(|(name, guide)| (name.clone(), guide.goal));
    w.marks.clear();
    if let Some((name, at)) = own_way {
        w.marks.push(Mark { name, at, rgb: 0x55_FF55, beam: false });
    }
    if on(host, "hideyho") {
        w.marks.extend(w.hides.places(now).iter().map(|at| Mark { name: "Hideyho ?".into(), at: *at, rgb: 0xAA_00AA, beam: false }));
    }
    for pot in w.honey.pots.iter().filter(|p| p.area == area && on(host, "comb_timer")) {
        let (left, rgb) = if pot.ready > unix { (hud::clock(pot.ready - unix), 0xFF_FF55) } else { (game.say("hql.honey.ready"), 0x55_FF55) };
        w.marks.push(Mark { name: format!("Honeycomb {left}"), at: pot.at, rgb, beam: false });
    }

    let say = |key: &str| game.say(key);
    for ready in w.honey.due(unix) {
        let (title, line, wanted) = match ready {
            Ready::Hives => ("Honeyhives".to_owned(), say("hql.honey.full"), "hive_remind"),
            Ready::Pot(area) => ("Honeycomb".to_owned(), say("hql.honey.pot").replace("{}", &area), "pop_comb"),
        };
        if on(host, wanted) {
            tell(&format!("§6{title}§7: §a{line}"));
            ui().hud.announce(wanted, title, line, now);
        }
    }
    let mut texts: [Vec<String>; TEXTS] = Default::default();
    let mut ui = ui();
    let ui = &mut *ui;
    ui.storage.load(&game);
    w.hauls.at(&game, ui.storage.file("woods"));
    let old = w.honey.file().to_owned();
    if !old.is_empty() && old == ui.storage.file("honey") {
        let text = w.honey.text();
        if game.load(&old).unwrap_or_default() != text {
            game.keep(&old, &text);
        }
    }
    w.honey.at(ui.storage.file("honey"), |file| game.load(file));
    let file = ui.storage.file("goal");
    if file != w.goal_file {
        w.goal = game.load(&file).and_then(|text| Goal::read(&text));
        w.goal_file = file;
    }
    let open = host.screen_menu().is_some();
    let hauled = |kind| ui.hud.haul(&w.hauls, kind, on(host, "wood_total"), open, &ui.prices, &DATA, &say);
    let recent = |kind, within| w.hauls.since(kind, within, now) || crate::haul::paused(Some(kind));
    if let Some((name, part, others)) = w.tree.as_ref().filter(|_| !on(host, "tree_axe") || trees::axe(&w.held)) {
        texts[TREE] = trees::progress_lines(name, *part, others, on(host, "tree_compact"));
    }
    texts[SWEEP] = w.details.lines(now);
    if recent(Kind::Trees, 300_000) {
        texts[TRACKER] = hauled(Kind::Trees);
    }
    if isle {
        texts[DAILY] = [("Lottery", &w.lottery), ("Beekeeper", &w.bees)].iter().filter(|d| !d.1.is_empty()).map(|(name, buff)| format!("§2{name}§7: §a{buff}")).collect();
        texts[HONEY] = w.honey.lines(unix, &say);
    }
    if recent(Kind::Hunt, 300_000) {
        texts[HUNT] = hauled(Kind::Hunt);
    }
    texts[GOAL] = w.goal.iter().map(Goal::line).collect();
    if recent(Kind::Fusion, 120_000) {
        texts[FUSION] = hauled(Kind::Fusion);
    }
    if wild {
        texts[SAFARI] = w.safari.lines(w.biome);
    }
    ui.hud.woods = texts;
}
/// Who is near: the tree being cut, the pots of honeycomb, and the creatures in view.
fn near(host: &dyn ClientHost, w: &mut Woods, feet: Point, now: u64, unix: u64) {
    w.tree = None;
    w.seen.clear();
    let area = w.area.clone();
    let (isle, wild) = (area == GALATEA || area == TORRHUS, hunt::safari(&area));
    if !isle && !wild {
        return;
    }
    let Some(level) = host.client_session().client_level() else { return };
    let eye = own_place(host).unwrap_or(feet);
    let (marks, sparkles, mobs) = (on(host, "mob_marks") && isle, on(host, "sparkling") && wild, on(host, "safari_mobs") && wild);
    let sparks = on(host, "pop_sparkling") && wild;
    let (mut stands, mut shulkers) = (Vec::<(Point, String)>::new(), Vec::new());
    for entity in level.entities_in(host, feet.map(|n| n - NEAR), feet.map(|n| n + NEAR)).unwrap_or_default() {
        let (Some(kind), Some(at)) = (entity.kind(host).map(|k| k.id(host).to_string()), entity.position(host)) else { continue };
        if kind.ends_with("player") {
            continue;
        }
        let name = entity.custom_name(host).ok().flatten().map(|n| data::plain(&n.plain())).unwrap_or_default();
        if kind.ends_with("shulker") {
            shulkers.push(at);
        }
        let mut beast = if marks || mobs { hunt::beast(&kind, &area, w.biome).or_else(|| hunt::tagged(&name, &area)) } else { None };
        if (sparkles || sparks) && name.contains("SPARKLING") {
            beast = Some(Beast { name: "SPARKLING", rgb: 0xFF_FF55, size: [0.9, -1.4] });
        }
        if let Some(beast) = beast {
            let high = [at[0], at[1] + beast.size[1] / 2.0, at[2]];
            let close = beast.name != "Birries" || crate::souls::far(at, feet) < 10.0;
            // Only what the player could see.
            if close && w.seen.len() < 40 && sees(host, eye, high) {
                let sparkling = beast.name == "SPARKLING";
                if sparkling && sparks && w.sparkling.insert(entity.id()) {
                    ui().hud.announce("pop_sparkling", "SPARKLING !".into(), name.trim().to_owned(), now);
                }
                if !sparkling || sparkles {
                    w.seen.push(Seen { entity, beast });
                }
            }
        }
        if isle && !name.is_empty() {
            stands.push((at, name));
        }
    }
    let own = own_name(host);
    let mut best: Option<(bool, f64)> = None;
    for (at, name) in &stands {
        if name.contains("Critter in: ") {
            let area = area.clone();
            w.honey.pot(name, &area, coords::block(*at), unix);
        }
        let Some((tree, part)) = trees::progress(name) else { continue };
        let beside = |s: &&(Point, String)| (s.0[0] - at[0]).abs() < 0.1 && (s.0[2] - at[2]).abs() < 0.1 && (s.0[1] - at[1]).abs() < 2.0 && s.1 != *name;
        let who: Vec<_> = stands.iter().filter(beside).map(|s| s.1.trim().to_owned()).collect();
        let mine = who.iter().any(|l| l.contains(&own) || l.contains(" players"));
        let rank = (!mine, crate::souls::far(*at, feet));
        if best.is_none_or(|b| rank.0 < b.0 || rank.0 == b.0 && rank.1 < b.1) {
            best = Some(rank);
            w.tree = Some((tree, part, who.into_iter().find(|l| *l != own).unwrap_or_default()));
        }
    }
    if isle && on(host, "shulker_route") {
        w.tour.follow(&area, feet, &shulkers);
    } else {
        w.tour.next = None;
    }
    w.bugs.retain(|b| now.saturating_sub(b.1) < 1000);
}
fn beacon(host: &dyn ClientHost, w: &mut Woods, tab: &[String], now: u64) {
    let state = board::under(tab, "Moonglade Beacon:").into_iter().find_map(|l| l.strip_prefix("Cooldown:").map(|r| r.contains("AVAILABLE")));
    let Some(ready) = state else { return };
    if ready && w.beacon != Some(true) && on(host, "beacon_alert") && (w.called == 0 || now.saturating_sub(w.called) >= CALLS) {
        w.called = now;
        ui().hud.announce("beacon_alert", "Moonglade Beacon".into(), Game(host).say("hql.beacon.ready"), now);
    }
    w.beacon = Some(ready);
}
/// The puzzles of both temples.
fn temples(host: &dyn ClientHost, w: &mut Woods, feet: Point) {
    w.signs.clear();
    w.solved = false;
    if w.area == GALATEA || w.area == TORRHUS {
        if on(host, "temple_forest") && far([-636, 60, 78], feet) < 30.0 {
            for (wall, floor) in isles::arrows() {
                let face = |at| text_of(host, at).filter(|s| s.contains("glazed_terracotta")).and_then(|s| isles::faces(&s));
                let (Some(wanted), Some(now)) = (face(wall), face(floor)) else { continue };
                let (text, rgb) = match isles::clicks(wanted, now) {
                    0 => continue,
                    n => (format!("{n:+}"), if n > 0 { 0x55_FF55 } else { 0xFF_AA00 }),
                };
                w.signs.push((floor, text, rgb));
            }
        }
        if on(host, "temple_desert") && far(isles::GLASS, feet) < 40.0 {
            w.solved = text_of(host, isles::SOLVED).is_some_and(|s| trees::block(&s).ends_with("air"));
            if !w.solved {
                let glass = |at: Block| text_of(host, at).and_then(|s| trees::block(&s).strip_suffix("_stained_glass").map(str::to_owned));
                let mut counts = BTreeMap::new();
                for at in trees::cut(isles::GLASS, 400, &|at| glass(at).is_some()) {
                    if let Some(colour) = glass(at) {
                        *counts.entry(colour).or_insert(0) += 1;
                    }
                }
                w.signs.extend(isles::order(&counts).into_iter().map(|(n, at)| (at, n.to_string(), 0x55_FF55)));
            }
        }
    }
}
/// Tells the party when the capsules are used up.
fn capsules(host: &dyn ClientHost, w: &mut Woods) {
    let all = host.local_inventory().unwrap_or_default();
    if all.iter().all(Option::is_none) {
        return;
    }
    let count: i64 = all.iter().flatten().filter(|s| held_id(Some(s)).ends_with("CRITTER_CAPSULE")).map(|s| i64::from(s.count())).sum();
    if count == 0 && w.capsules.is_some_and(|n| n > 0) {
        announce(host, w, &Game(host).say("hql.safari.capsules"));
    }
    w.capsules = Some(count);
}
fn announce(host: &dyn ClientHost, w: &mut Woods, what: &str) {
    if w.party && on(host, "safari_party") {
        w.sends.push(format!("pc {what}"));
    }
}
fn ways(host: &dyn ClientHost, w: &mut Woods, feet: Point) {
    if let Some((_, guide)) = &w.way && w.quest.is_some_and(|q| q.2 == guide.goal) && far(guide.goal, feet) < 4.0 {
        (w.way, w.quest) = (None, None);
    }
    if !on(host, "unlock_guide") {
        w.quest = None;
    }
    let goal = match (w.quest, w.tour.next) {
        (Some((who, area, at)), _) if area == w.area => Some((who.to_owned(), at)),
        (_, Some(at)) => Some((Game(host).say("hql.tour"), at)),
        _ => None,
    };
    match goal {
        Some((name, at)) => {
            if w.way.as_ref().is_none_or(|way| way.1.goal != at) {
                w.way = Guide::new(&w.area, at).map(|guide| (name, guide));
            }
        }
        None => w.way = None,
    }
}

/// Hears a message of the chat, `over` being what it shows under the pointer; what is to become of it.
pub fn hear(host: &mut dyn ClientHost, flat: &str, over: &[String], moved: &[(String, f64)]) -> Fate {
    if !lockable(host) {
        return Fate::Stays;
    }
    let line = data::plain(flat);
    let said = line.trim();
    let (now, game) = (host.millis(), Game(host));
    let mut w = woods();
    let w = &mut *w;
    if let Some(party) = party::joined(said) {
        w.party = party;
    }
    let short = on(host, "gift_short");
    match w.gifts.hear(flat, over, now) {
        Told::Other => {}
        Told::Some if short => return Fate::Goes,
        Told::Some => return Fate::Stays,
        Told::Whole(gift) => {
            w.hauls.add(Kind::Trees, RUNS, 1, now);
            for (name, n) in &gift.items {
                w.hauls.add(Kind::Trees, name, *n, now);
            }
            return match short {
                true if on(host, "gift_hide") => Fate::Goes,
                true => Fate::Becomes(gift.line(&|key| game.say(key))),
                false => Fate::Stays,
            };
        }
        // It was no gift after all: the bar is given back before what follows it.
        Told::Back(bar) if short => {
            let _ = host.chat_line(paint::styled(&bar));
        }
        Told::Back(_) => {}
    }
    let game = Game(host);
    match w.details.hear(flat, now) {
        Part::Other => {}
        Part::Some if on(host, "sweep_chat") => return Fate::Goes,
        Part::Last(line) if on(host, "sweep_chat") => return Fate::Becomes(line),
        _ => return Fate::Stays,
    }
    if let Some((title, rest)) = trees::timber(said) {
        w.hauls.add(Kind::Trees, WHOLE, 1, now);
        if on(host, "tree_title") {
            ui().hud.announce("tree_title", title, rest, now);
        }
        return Fate::Stays;
    }
    for (id, n) in moved.iter().filter(|m| m.1 > 0.0 && ["FIG_LOG", "MANGROVE_LOG", "HELIX_LOG"].iter().any(|l| m.0.ends_with(l))) {
        if let Some(item) = DATA.find(id) && w.hauls.since(Kind::Trees, 300_000, now) {
            w.hauls.add(Kind::Trees, &bare(DATA.item(item).name), *n as i64, now);
        }
    }
    if let Some(gain) = hunt::gain(&line) {
        let kind = if gain.fused { Kind::Fusion } else { Kind::Hunt };
        w.hauls.add(kind, RUNS, 1, now);
        w.hauls.add(kind, &format!("{} Shard", gain.name), gain.n, now);
        if let Some(goal) = &mut w.goal {
            let done = goal.count(&gain);
            game.keep(&w.goal_file, &goal.text());
            if done && on(host, "pop_goal") {
                ui().hud.announce("pop_goal", goal.name.clone(), game.say("hql.goal.done"), now);
            }
        }
        if hunt::safari(&w.area) && !gain.fused && let Some(biome) = w.safari.catch(&gain.name) {
            announce(host, w, &game.say("hql.safari.biome").replace("{}", BIOMES[biome].0));
        }
        return Fate::Stays;
    }
    if said.contains("PURE REPTILE") {
        w.hauls.add(Kind::Fusion, "Pure Reptile", 1, now);
    }
    if said.starts_with("New buff: ") && let Some((which, buff)) = hotf::daily(said) {
        match which {
            Daily::Lottery => w.lottery = buff,
            Daily::Beekeeper => w.bees = buff,
        }
        return Fate::Stays;
    }
    if let Some(feet) = own_feet(host) {
        let area = w.area.clone();
        w.honey.hear(said, &area, coords::block(feet), hud::unix());
        w.hides.hear(said, feet, now);
    }
    if on(host, "unlock_guide") && let Some(quest) = isles::quest(said) {
        w.quest = Some(quest);
        tell(&format!("§e{}§7: §a{} §8({} {} {})", quest.1, quest.0, quest.2[0], quest.2[1], quest.2[2]));
    }
    if on(host, "contest_chat") && let Some(left) = isles::contest(&line) {
        return left.map_or(Fate::Goes, Fate::Becomes);
    }
    Fate::Stays
}
/// `/hql shard`: true when it was that.
pub fn order(host: &dyn ClientHost, command: &str) -> bool {
    let Some(order) = hunt::order(command) else { return false };
    let game = Game(host);
    let mut w = woods();
    if w.goal_file.is_empty() {
        return true;
    }
    match order {
        hunt::Order::Help => {
            tell(&format!("§7{}", game.say("hql.goal.help")));
            return true;
        }
        hunt::Order::Stop => {
            w.goal = None;
            game.keep(&w.goal_file, "");
            tell(&format!("§7{}", game.say("hql.goal.stop")));
        }
        hunt::Order::Want(goal) => {
            tell(&goal.line());
            game.keep(&w.goal_file, &goal.text());
            w.goal = Some(goal);
            // Who writes the command wants it on screen.
            let mut ui = ui();
            if !ui.hud.has(hud::WOODS_AT + GOAL) {
                ui.hud.flip(&game, hud::WOODS_AT + GOAL);
            }
        }
    }
    true
}
/// Starts the session of the trackers again.
pub fn restart() {
    woods().hauls.restart();
}

/// Whether the player is in the Critter Safari.
pub fn wild() -> bool {
    WILD.load(Relaxed)
}
/// Whether the particles are looked at.
pub fn watches() -> bool {
    BUGS.load(Relaxed)
}
/// Whether the water is to be seen through.
pub fn clears() -> bool {
    CLEAR.load(Relaxed)
}
/// The use key was pressed, or is held: whether the Huntaxe is kept from opening its menu.
pub fn holds_back(host: &mut dyn ClientHost, press: bool, main: bool) -> bool {
    if !HUNTAXE.load(Relaxed) || !on(host, "misclick") {
        return false;
    }
    if !main {
        return !PASSES.load(Relaxed);
    }
    if !press {
        return true;
    }
    let now = host.millis();
    let last = PRESSED.swap(now, Relaxed);
    let twice = last > 0 && now.saturating_sub(last) <= 500;
    if twice {
        PRESSED.store(0, Relaxed);
    } else {
        let line = paint::styled(&format!("§e{}", Game(host).say("hql.misclick")));
        let _ = host.show_action_bar(line);
    }
    PASSES.store(twice, Relaxed);
    !twice
}
/// Reads the body of an `add_entity` packet.
pub fn comes(host: &dyn ClientHost, mut body: &[u8]) {
    if !HERE.load(Relaxed) {
        return;
    }
    let mut kind = DISPLAYS.load(Relaxed);
    if kind < 0 {
        let id = |name: &str| Identifier::parse(name).ok();
        let Some(found) = id("minecraft:entity_type").zip(id("minecraft:block_display")).and_then(|(list, name)| host.registry_protocol_id(&list, &name)) else { return };
        kind = found;
        DISPLAYS.store(kind, Relaxed);
    }
    let body = &mut body;
    let Some(id) = diana::varint(body) else { return };
    if diana::take::<16>(body).is_none() || diana::varint(body) != Some(kind) {
        return;
    }
    let now = host.millis();
    let cut = CUT.load(Relaxed);
    let mut all = flying();
    all.retain(|_, f| now.saturating_sub(f.0) < 60_000);
    if all.len() < 4000 {
        all.insert(u32::from_ne_bytes(id.to_ne_bytes()), (now, cut > 0 && now.saturating_sub(cut) < FLIES));
    }
}
/// Whether the entity numbered `id` is a piece of a tree that flies about.
pub fn flies(id: u32) -> bool {
    FLYING.try_lock().is_ok_and(|all| all.get(&id).is_some_and(|f| f.1))
}
/// The block at `at` changed: maybe a log that was cut.
pub fn changed(host: &dyn ClientHost, at: Block, old: mod_api::BlockState, new: mod_api::BlockState) {
    if !HERE.load(Relaxed) || old.block() == new.block() {
        return;
    }
    let (Ok(w), Some(feet)) = (WOODS.try_lock(), own_feet(host)) else { return };
    let log = host.block_state_string(old).is_some_and(|s| trees::wood(trees::block(&s), &w.area).is_some());
    if log && w.area != "Hub" && far(at, feet) < 40.0 {
        let now = host.millis();
        CUT.store(now, Relaxed);
        // They may come a little before the log goes.
        flying().values_mut().filter(|f| now.saturating_sub(f.0) < 1000).for_each(|f| f.1 = true);
    }
}
/// A particle came: maybe one of an Invisibug.
pub fn puff(host: &dyn ClientHost, puff: &diana::Puff) {
    let lone = diana::PARTICLES[puff.kind] == "crit" && puff.count == 1 && puff.speed == 0.0 && puff.spread == [0.0; 3];
    if !lone || !BUGS.load(Relaxed) {
        return;
    }
    let Ok(mut w) = WOODS.try_lock() else { return };
    let now = host.millis();
    if let Some(bug) = w.bugs.iter_mut().find(|b| crate::souls::far(b.0, puff.at) < 0.5) {
        *bug = (puff.at, now, bug.2 + 1);
    } else if w.bugs.len() < 50 {
        w.bugs.push((puff.at, now, 1));
    }
}

type Shape = (Vec<WorldQuad>, Vec<WorldLine>);
/// Draws all of it in the world.
pub fn mark(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Ok(w) = WOODS.try_lock() else { return };
    if !HERE.load(Relaxed) {
        return;
    }
    let (now, camera, turn) = (host.millis(), event.view.camera, host.camera());
    let look = turn.map(|t| etherwarp::look([t.yaw, t.pitch]));
    let mut put = |(quads, lines): Shape| {
        let _ = event.draw.quads(&quads);
        let _ = event.draw.lines(&lines);
    };
    if let (Some((_, guide)), Some(look)) = (&w.way, look) {
        put((Vec::new(), if guide.path().is_empty() { vec![tracer(camera, look, middle(guide.goal), 0x55_FF55)] } else { crate::souls::line(guide.path(), camera, look) }));
    }
    for mark in &w.marks {
        put(etherwarp::marked(mark.at, CUBE, mark.rgb, 0x40, WorldDepth::Tested));
    }
    let mut lines = Vec::new();
    let mut outline = |at: Block, rgb: u32| lines.extend(edges(at.map(|n| f64::from(n) - 0.002), at.map(|n| f64::from(n) + 1.002), rgb, WorldDepth::Tested));
    w.cuts.iter().for_each(|at| outline(*at, if w.thrown { 0xFF_AA00 } else { 0x55_FF55 }));
    w.plants.iter().for_each(|(at, kind)| outline(*at, PLANTS[*kind].2));
    for (at, _, rgb) in &w.signs {
        outline(*at, *rgb);
    }
    for Seen { entity, beast } in &w.seen {
        let Some([x, y, z]) = entity.position(host) else { continue };
        let [wide, high] = [beast.size[0] / 2.0, beast.size[1]];
        lines.extend(edges([x - wide, y + high.min(0.0), z - wide], [x + wide, y + high.max(0.0), z + wide], beast.rgb, WorldDepth::Tested));
    }
    for (at, ..) in w.bugs.iter().filter(|b| b.2 >= 4 && now.saturating_sub(b.1) < 500) {
        if own_place(host).is_some_and(|eye| sees(host, eye, *at)) {
            lines.extend(edges(at.map(|n| n - 0.3), at.map(|n| n + 0.3), 0xFF_5555, WorldDepth::Tested));
        }
    }
    if w.solved && w.area == TORRHUS && on(host, "temple_desert") {
        for (from, to) in isles::STATUES {
            lines.push(WorldLine::new(middle(from), middle(to), 0xE055_FF55, 3.0, WorldDepth::Tested));
            lines.extend(edges(to.map(f64::from), to.map(|n| f64::from(n) + 1.0), 0x55_FF55, WorldDepth::Tested));
        }
    }
    if on(host, "beacon_ray") && let Some(ready) = w.beacon {
        for (_, at) in BEACONS.iter().filter(|b| b.0 == w.area) {
            let [x, y, z] = middle(*at);
            lines.push(WorldLine::new([x, y + 1.0, z], [x, y + 80.0, z], if ready { 0xC055_FF55 } else { 0xC0FF_5555 }, 4.0, WorldDepth::Tested));
        }
    }
    put((Vec::new(), lines));
}
/// Writes the names over the marks.
pub fn names(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let (Ok(w), Some(camera)) = (WOODS.try_lock(), host.camera()) else { return };
    if !HERE.load(Relaxed) || !lockable(host) {
        return;
    }
    let (eye, screen): (Point, _) = (std::array::from_fn(|n| camera.position[n]), draw.size());
    let mut write = |label: &str, at: Point, rgb: u32| {
        if let Some([x, y]) = host.project(at).map(|at| paint::on_screen(at, screen)) {
            draw.text(label, [(x - draw.text_width(label) / 2.0).floor(), y.floor() - 4.0], 0xFF00_0000 | rgb, true);
        }
    };
    for mark in &w.marks {
        let [x, y, z] = middle(mark.at);
        write(&format!("{} {:.0}m", mark.name, far(mark.at, eye)), [x, y + 1.0, z], mark.rgb);
    }
    for (at, text, rgb) in &w.signs {
        write(text, middle(*at), *rgb);
    }
    if WILD.load(Relaxed) && w.biome.is_none() && on(host, "safari_names") {
        BIOMES.iter().for_each(|b| write(b.0, b.3, b.2));
    }
    for Seen { entity, beast } in w.seen.iter().filter(|s| s.beast.name != "SPARKLING") {
        if let Some([x, y, z]) = entity.position(host) {
            write(beast.name, [x, y + beast.size[1].max(0.0) + 0.4, z], beast.rgb);
        }
    }
}

/// What was read of the open menu, and when.
#[derive(Default)]
struct Menu {
    looked: u64,
    perks: Option<Slots>,
    tags: Vec<isles::Tag>,
    ready: Vec<usize>,
    deals: Vec<isles::Deal>,
    tuner: Tuner,
}
static MENU: LazyLock<Mutex<Menu>> = LazyLock::new(Mutex::default);
/// Marks the slots of the open menu, whose panel is at `rect`.
pub fn slots(host: &dyn ClientHost, draw: &mut dyn DrawContext, title: &str, rect: [f32; 4], ui: &crate::ui::Ui) {
    let forest = title.starts_with(hotf::MENU);
    let (perks, tunes) = (forest && on(host, "hotf_help"), title == isles::TUNES && on(host, "beacon_solver"));
    let hunted = title.ends_with("Hunting Box") && on(host, "shards_ready");
    let shop = isles::SHOPS.iter().any(|s| s.0 == title) && on(host, "starlyn_shop");
    let mut m = MENU.lock().unwrap_or_else(PoisonError::into_inner);
    let m = &mut *m;
    let Some(menu) = host.screen_menu().filter(|_| forest || tunes || hunted || shop) else {
        if m.looked > 0 {
            m.tuner.close();
            *m = Menu::default();
        }
        return;
    };
    let (now, game) = (host.millis(), Game(host));
    let place = |n: usize| host.screen_slot(n).map(|[x, y]| [rect[0] + x, rect[1] + y]);
    if now.saturating_sub(m.looked) >= if tunes { 20 } else { OFTEN } {
        m.looked = now.max(1);
        let stacks: Vec<_> = (0..54).map_while(|n| menu.slot(host, n)).collect();
        let lines: Vec<Option<Vec<String>>> = stacks.iter().map(|s| s.as_ref().map(|s| game.lines(s))).collect();
        if forest {
            let mut heart = HEART.lock().unwrap_or_else(PoisonError::into_inner);
            let told = |label: &str| lines.iter().flatten().find_map(|l| hotf::told(l, label));
            heart.0 = told("Forest Whispers:").or(heart.0);
            let tier = |l: &Vec<String>| {
                let name = data::plain(l.first()?);
                let n = name.trim().strip_prefix("Tier ")?.parse::<u32>().ok()?;
                l.iter().any(|l| data::plain(l).trim() == "UNLOCKED").then_some(n)
            };
            heart.1 = lines.iter().flatten().filter_map(tier).max().or(heart.1);
            // The tokens, on the item that tells of them.
            let Slots::Perks(mut all) = read_perks(&lines) else { return };
            all.extend(lines.iter().enumerate().filter_map(|(n, l)| Some((n, hotm::State::On, hotf::told(l.as_ref()?, "Tokens of the Forest:")?))));
            m.perks = Some(Slots::Perks(all));
            // What the menu says the daily perks give.
            let Ok(mut w) = WOODS.try_lock() else { return };
            for lines in lines.iter().flatten() {
                match lines.iter().find_map(|l| hotf::daily(l)).filter(|_| lines.first().is_some_and(|n| ["Lottery", "Beekeeper"].contains(&data::plain(n).trim()))) {
                    Some((Daily::Lottery, buff)) => w.lottery = buff,
                    Some((Daily::Beekeeper, buff)) => w.bees = buff,
                    None => {}
                }
            }
        }
        if tunes {
            let slots: Vec<_> = stacks.iter().zip(&lines).map(|(s, l)| Some((s.as_ref()?.item().id(host).to_string(), l.clone()?))).collect();
            m.tags = m.tuner.read(&slots, now);
        }
        if hunted {
            m.ready = hunt::ready(&lines, &|n| ui.shards.left(n));
        }
        if shop {
            let items: Vec<_> = stacks.iter().zip(&lines).enumerate().filter_map(|(n, (s, l))| Some((n, l.clone()?, s.as_ref()?.count() as u32))).collect();
            m.deals = isles::deals(&items, &DATA, &ui.prices);
        }
    }
    if perks && let Some(slots) = &m.perks {
        draw_slots(draw, slots, &place, rect, "");
    }
    if hunted {
        draw_slots(draw, &Slots::Done(m.ready.clone()), &place, rect, "");
    }
    if tunes {
        draw_tags(draw, &m.tags, &place);
    }
    if shop && !m.deals.is_empty() {
        draw_deals(draw, &isles::deal_lines(&m.deals), &game.say("hql.starlyn"), rect);
    }
}
pub fn draw_tags(draw: &mut dyn DrawContext, tags: &[isles::Tag], place: &dyn Fn(usize) -> Option<[f32; 2]>) {
    for tag in tags {
        let Some([x, y]) = place(tag.slot) else { continue };
        draw.fill([x, y, 16.0, 16.0], 0xD000_0000);
        for edge in [[x, y, 16.0, 1.0], [x, y + 15.0, 16.0, 1.0], [x, y + 1.0, 1.0, 14.0], [x + 15.0, y + 1.0, 1.0, 14.0]] {
            draw.fill(edge, 0xFF00_0000 | tag.rgb);
        }
        let wide = draw.text_width(&tag.text);
        draw.text(&tag.text, [(x + (16.0 - wide) / 2.0).floor(), y + 4.0], 0xFF00_0000 | tag.rgb, true);
    }
}
/// The panel beside a Starlyn sister's shop, on the side that has room.
pub fn draw_deals(draw: &mut dyn DrawContext, lines: &[(String, String)], title: &str, rect: [f32; 4]) {
    let mut p = Painter { draw, mouse: [-1.0; 2], zones: &mut Vec::<([f32; 4], ())>::new(), plain: false };
    let wide = (rect[0] - 6.0).min(190.0).floor();
    if wide < 90.0 {
        return;
    }
    let high = p.draw.size()[1];
    let fit = (((high - 28.0) / 10.0).max(1.0) as usize).min(lines.len());
    let tall = 19.0 + fit as f32 * 10.0;
    let (left, top) = ((rect[0] - 3.0 - wide).max(2.0).floor(), rect[1].min(high - tall - 2.0).max(2.0).floor());
    p.framed([left, top, wide, tall], paint::ORANGE, paint::WINDOW);
    let title = p.fit(title, wide - 10.0);
    p.text(&title, left + 5.0, top + 5.0, paint::ORANGE);
    for (n, (name, value)) in lines.iter().take(fit).enumerate() {
        let y = top + 17.0 + n as f32 * 10.0;
        let price = p.width(&data::plain(value));
        p.rich(name, left + 5.0, y, wide - 14.0 - price);
        p.rich(value, left + wide - 5.0 - price, y, price + 2.0);
    }
}
/// More lines for the tooltip of a perk.
pub fn tip(host: &dyn ClientHost, lines: &[String]) -> Vec<String> {
    if hotm::level(lines).is_none() || !on(host, "hotf_tip") { Vec::new() } else { hotf::tip(lines, &|key| Game(host).say(key)) }
}
/// Which button of the fusion's menus a key stands for: `again` for the last fusion, else to confirm.
pub fn fuse_slot(title: &str, names: &[String], again: bool) -> Option<usize> {
    if again && title.contains("Fusion Box") {
        return names.iter().position(|n| n.trim() == "Repeat Previous Fusion");
    }
    // The green block, always in the same place.
    (!again && title == "Confirm Fusion" && names.len() > 33 && !names[33].trim().is_empty()).then_some(33)
}
/// The names of what is in the open menu.
fn named(host: &dyn ClientHost) -> Vec<String> {
    let Some(menu) = host.screen_menu() else { return Vec::new() };
    (0..54).map_while(|n| menu.slot(host, n)).map(|s| s.and_then(|s| s.display_name_plain(host)).map(|n| data::plain(&n)).unwrap_or_default()).collect()
}
/// Asks for a click on it, once; true when the open menu is one of the fusion's.
pub fn fuse(host: &dyn ClientHost, title: &str, again: bool) -> bool {
    if !on(host, "fusion_keys") {
        return false;
    }
    let mut names = named(host);
    let Some(slot) = fuse_slot(title, &names, again) else { return false };
    later().fuse = Some((slot, names.swap_remove(slot)));
    true
}
/// The click asked for, at the next tick: only when the same thing is still there.
pub fn click(host: &mut dyn ClientHost, slot: usize, name: &str) {
    if named(host).get(slot).is_some_and(|n| n == name) && let Some(menu) = host.screen_menu() {
        menu.click(host, &[MenuClick::Pickup { slot: Some(slot), button: MouseButton::Left }]);
    }
}
/// Whether a stack is one to throw though its slot is locked: the coins of the Safari.
pub fn throwable(stack: &mod_api::ItemStack) -> bool {
    stack::tag(stack).and_then(|t| stack::text(t, "id")).is_some_and(|id| id == "SHINING_COIN" || id == "SHINING_COINS")
}