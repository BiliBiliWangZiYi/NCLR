//! What ties the mines to the game: reads the player list, the scoreboard, the chat, the blocks and
//! who is near, and draws what `hollows`, `dwarven`, `haul`, `cracks` and the others make of it.
//!
//! `DIGS` is always taken before the window's own lock, never while it is held.
use crate::compat::ClientCompat as _;

use crate::cracks::{self, Dig, Flow as Streak};
use crate::dwarven::{self, Commission, Kings, Lamp};
use crate::forge::{self, Cats, Rocks};
use crate::fossil::{self, Lying, Tile};
use crate::hollows::{self, Sure, AREA, CRYSTALS, Chests, Compass, Crystals, Detector, Fate, Filter, Hollows, PLACES, REGIONS, Region, Found, State, View, Wish};
use crate::worn::{self, Worn};
use crate::haul::{CORPSES, Hauls, Kind, Loot};
use crate::online::{self, Online};
use crate::routes::{self, Routes};
use crate::souls::Guide;
use crate::ui::World;
use crate::{DATA, Game, board, coords, data, diana, etherwarp, hotm, hud, later, lockable, on, own_feet, own_name, own_place, paint, party, profile, stack, ui};
use mod_api::{ClientHost, ClipBlock, ClipFluid, CrosshairTarget, DrawContext, EntityRef, Hand, Identifier, SubmitCustomGeometryEvent, Tag, WorldDepth, WorldLine, WorldQuad};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

type Block = [i32; 3];
type Point = [f64; 3];

const DWARVEN: &str = "Dwarven Mines";
const SHAFT: &str = "Mineshaft";
const CAVERNS: &str = "Deep Caverns";
/// By Rhys, at the bottom of the Deep Caverns, who opens the way to the Dwarven Mines.
pub const BOTTOM: Block = [-40, 13, -411];
/// The blocks of text of the mines, in the order of the HUD's.
pub const TEXTS: usize = 15;
const CRYSTAL: usize = 0;
const POWDER: usize = 1;
const NUCLEUS: usize = 2;
const COMMISSIONS: usize = 3;
const MINESHAFT: usize = 4;
const FOSSILS: usize = 5;
const CORPSE: usize = 6;
const COLD: usize = 7;
const SKY_MALL: usize = 8;
const GEMS: usize = 9;
const FLOW: usize = 10;
const FUEL: usize = 11;
const CULT: usize = 12;
const MONOLITH: usize = 13;
const KING: usize = 14;

/// Who breaks the blocks HQL cracks: no player has this number.
const BREAKER: i32 = -77_001;
/// How often the slower things are looked at, and the slowest, in milliseconds.
const OFTEN: u64 = 250;
const SELDOM: u64 = 1000;
/// Between two places told in the chat.
const SPACED: u64 = 4000;
/// How near a corpse is marked without being seen.
const BESIDE: f64 = 10.0;
/// How long a Mineshaft's portal stays.
const PORTAL: u64 = 60_000;

/// A place marked in the world with its name.
#[derive(Clone, Debug)]
pub struct Mark {
    pub name: String,
    pub at: Block,
    pub rgb: u32,
    pub beam: bool,
}
#[derive(Default)]
struct Digs {
    looked: u64,
    searched: u64,
    area: String,
    lobby: String,
    hollows: Hollows,
    rooms: crate::rooms::Rooms,
    /// The places told already, by the player or another, in each lobby.
    told: BTreeSet<(String, usize)>,
    online: Online,
    sends: Vec<String>,
    sent: u64,
    crystals: Crystals,
    compass: Compass,
    detector: Detector,
    chests: Chests,
    filter: Filter,
    hauls: Hauls,
    loot: Loot,
    /// Whether an apparatus costs less than the robot's six parts.
    apparatus: bool,
    commissions: Vec<Commission>,
    kings: Kings,
    kings_file: String,
    /// Whether their block shows, and so where they sit.
    throne: bool,
    puzzle: Option<Block>,
    /// The Dark Monolith once seen, and the places looked at without it.
    monolith: Option<Block>,
    empty: BTreeSet<usize>,
    lamps: Vec<Lamp>,
    rocks: Rocks,
    /// The cat that sleeps in the Golemforge, and the way to its next place.
    cats: Cats,
    cat_way: Option<Guide>,
    corpses: Vec<(usize, Block)>,
    /// Those opened: they need no mark any more.
    looted: BTreeSet<Block>,
    party: bool,
    ladder: Option<Block>,
    entered: u64,
    portal: u64,
    cold: i32,
    sky_mall: String,
    speed: Option<f64>,
    held: String,
    flowstate: i64,
    dig: Dig,
    streak: Streak,
    spark: Option<(Point, u64)>,
    routes: Routes,
    /// The way asked for, or that of the commission: its name and the way.
    way: Option<(String, Guide)>,
    asked: bool,
    /// The place reached last, that isn't shown again.
    reached: Option<Block>,
    mobs: Vec<(EntityRef, u32)>,
    ores: Vec<(Block, u32)>,
    marks: Vec<Mark>,
}
static DIGS: LazyLock<Mutex<Digs>> = LazyLock::new(Mutex::default);
fn digs() -> MutexGuard<'static, Digs> {
    DIGS.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Whether the player is where there is something to do here.
static MINES: AtomicBool = AtomicBool::new(false);
/// Whether the sound of the heat is to be kept from the player.
static HOT: AtomicBool = AtomicBool::new(false);
/// Until when a compass draws its line, and whether the particles are looked at for the pickaxe.
static WISHES: AtomicU64 = AtomicU64::new(0);
static STRIKES: AtomicBool = AtomicBool::new(false);
/// The numbers of the particles, in `diana::PARTICLES`' manner.
static NUMBERS: Mutex<Option<[i32; 5]>> = Mutex::new(None);
const HAPPY: usize = 0;
fn numbers(host: &dyn ClientHost) -> Option<[i32; 5]> {
    let mut known = NUMBERS.lock().unwrap_or_else(PoisonError::into_inner);
    if known.is_none() {
        let kind = Identifier::parse("minecraft:particle_type").ok()?;
        let id = |name: &str| host.registry_protocol_id(&kind, &Identifier::parse(name).ok()?);
        *known = Some([id("minecraft:happy_villager")?, id("minecraft:crit")?, -1, -1, -1]);
    }
    *known
}

pub fn far(at: Block, from: Point) -> f64 {
    dwarven::far(at, from)
}
pub fn tell(line: &str) {
    later().tell.push(format!("§6HQL §8> {line}"));
}
pub fn held_id(stack: Option<&mod_api::ItemStack>) -> String {
    stack.and_then(stack::tag).and_then(|t| stack::text(t, "id")).unwrap_or_default()
}
/// Whether nothing stands between the eye and `to`.
pub fn sees(host: &dyn ClientHost, eye: Point, to: Point) -> bool {
    let hit = host.client_session().client_level().and_then(|level| level.clip(host, eye, to, ClipBlock::Collider, ClipFluid::None));
    hit.is_some_and(|hit| {
        let at = hit.block.map(|n| f64::from(n) + 0.5);
        hit.miss || (0..3).map(|n| (at[n] - to[n]).powi(2)).sum::<f64>() < 2.5
    })
}

/// The world was left.
pub fn leave() {
    let mut d = digs();
    let d = &mut *d;
    d.hollows.leave();
    d.rooms.leave();
    d.compass.clear();
    d.detector.clear();
    d.chests.clear();
    d.dig.clear();
    (d.area, d.lobby) = (String::new(), String::new());
    (d.monolith, d.puzzle, d.ladder, d.spark, d.reached) = (None, None, None, None, None);
    (d.entered, d.portal, d.looked, d.searched) = (0, 0, 0, 0);
    d.empty.clear();
    d.lamps.clear();
    d.rocks = Rocks::default();
    d.cat_way = None;
    (d.corpses, d.looted) = Default::default();
    d.mobs.clear();
    d.ores.clear();
    d.marks.clear();
    d.commissions.clear();
    d.sends.clear();
    (d.way, d.asked) = (None, false);
    *NUMBERS.lock().unwrap_or_else(PoisonError::into_inner) = None;
    MINES.store(false, Relaxed);
    HOT.store(false, Relaxed);
    STRIKES.store(false, Relaxed);
}

/// At each tick.
pub fn follow(host: &mut dyn ClientHost) {
    let now = host.millis();
    if !lockable(host) {
        if MINES.swap(false, Relaxed) {
            ui().hud.mining = Default::default();
        }
        HOT.store(false, Relaxed);
        STRIKES.store(false, Relaxed);
        return;
    }
    let Some(feet) = own_feet(host) else { return };
    let mut d = digs();
    let d = &mut *d;
    if now.saturating_sub(d.looked) >= OFTEN {
        d.looked = now;
        look(host, d, feet, now);
    }
    d.routes.track(feet);
    if let Some(way) = &mut d.cat_way {
        way.track(feet);
    }
    if !MINES.load(Relaxed) {
        return;
    }
    d.hauls.tick(now);
    if let Some(corpse) = d.loot.closed(now) && on(host, "corpse_profit") {
        tell(&corpse.profit(&DATA, &ui().prices, &Game(host).say("hql.mine.key")));
    }
    d.hauls.save(&Game(host), now);
    if let Some(wish) = d.compass.tick(now) {
        wished(host, d, wish, feet);
    }
    if !d.sends.is_empty() && now.saturating_sub(d.sent) >= SPACED {
        d.sent = now;
        later().send.push(d.sends.remove(0));
    }
    if d.area == AREA && on(host, "ch_online") && let Some(base) = profile::base(&Game(host)) {
        let lobby = d.lobby.clone();
        if let Some(url) = d.online.ask(&base, &lobby, now) {
            let _ = host.http_get(&url, online::TOKEN);
        }
    }
    strike(host, d, now);
}
/// The pickaxe on a block.
fn strike(host: &mut dyn ClientHost, d: &mut Digs, now: u64) {
    let shows = on(host, "break_anim");
    let strikes = host.is_key_down("key.mouse.left") && host.screen_menu().is_none();
    let target = match host.crosshair_target() {
        Some(CrosshairTarget::Block { pos, state, .. }) if strikes => host.block_state_string(state).map(|s| ([pos.x, pos.y, pos.z], s)),
        _ => None,
    };
    STRIKES.store(target.is_some() && on(host, "precision"), Relaxed);
    let target = target.as_ref().map(|(at, state)| (*at, cracks::name(state)));
    let cracks = d.dig.step(target, d.speed, now);
    if shows && let Some(level) = host.client_session().client_level() {
        for (at, stage) in cracks {
            level.set_client_break_progress(host, BREAKER, at, stage);
        }
    }
}
/// What the two lines of the compass say.
fn wished(host: &dyn ClientHost, d: &mut Digs, wish: Wish, feet: Point) {
    let game = Game(host);
    let at = match wish {
        Wish::More => return tell(&format!("§e{}", game.say("hql.wish.more"))),
        Wish::Near => return tell(&format!("§c{}", game.say("hql.wish.near"))),
        Wish::Lost => return tell(&format!("§c{}", game.say("hql.wish.lost"))),
        Wish::There(at) => at,
    };
    let key = host.local_inventory().unwrap_or_default().iter().any(|s| held_id(s.as_ref()) == "JUNGLE_KEY");
    let foot = host.client_session().client_tab_list().and_then(|t| t.footer).map(|f| f.plain()).unwrap_or_default();
    let Some(which) = hollows::wished(feet, key, foot.contains("King's Scent")) else { return };
    // The square of a structure stays on its middle.
    d.hollows.gem(which, at, Sure::Compass);
    if !d.hollows.find(which, at) && !hollows::holds_crystal(which) {
        d.hollows.put(which, at);
    }
    tell(&format!("§d{}§7: §b{} {} {}", PLACES[which].name, at[0], at[1], at[2]));
}

/// The small server answered: what others found goes on the map.
pub fn answered(status: u16, body: &str, now: u64) {
    let mut d = digs();
    let d = &mut *d;
    if let Some((lobby, all)) = d.online.hear(status, body, now)
        && lobby == d.lobby
    {
        for found in all {
            d.hollows.find(found.which, found.at);
        }
    }
}
/// Tells the others of a place just found, once in each lobby.
fn share(host: &dyn ClientHost, d: &mut Digs, which: usize) {
    let Some(at) = d.hollows.all().iter().find(|f| f.which == which).map(|f| f.at) else { return };
    if on(host, "ch_online") && on(host, PLACES[which].share) {
        let lobby = d.lobby.clone();
        d.online.found(&lobby, Found { which, at });
    }
    if d.lobby.is_empty() || !d.told.insert((d.lobby.clone(), which)) {
        return;
    }
    if on(host, "ch_share") && on(host, PLACES[which].share) {
        d.sends.push(format!("ac {}", hollows::tell(which, at)));
    }
}

/// Reads all that needn't be read at each tick.
fn look(host: &dyn ClientHost, d: &mut Digs, feet: Point, now: u64) {
    let game = Game(host);
    let mut area = game.area();
    if area.contains(SHAFT) {
        SHAFT.clone_into(&mut area);
    }
    let mines = [AREA, DWARVEN, SHAFT, CAVERNS].contains(&area.as_str()) || area.contains("Glacite") || area.contains("Gold Mine") || area.contains("Golem");
    let entered = area != d.area;
    d.area.clone_from(&area);
    if !mines {
        d.marks = route_marks(host, d);
        if MINES.swap(false, Relaxed) {
            HOT.store(false, Relaxed);
            STRIKES.store(false, Relaxed);
            ui().hud.mining = Default::default();
            ui().hud.hollows = None;
        }
        return;
    }
    MINES.store(true, Relaxed);
    let tab: Vec<String> = host.client_session().client_tab_list().iter().flat_map(|t| &t.entries).map(|e| data::plain(&board::flat(&e.display))).collect();
    let rows: Vec<String> = board::latest().rows.iter().map(|r| data::plain(r).trim().to_owned()).collect();
    d.speed = tab.iter().find_map(|l| cracks::speed(l));
    d.commissions = dwarven::commissions(&board::under(&tab, "Commissions:"));
    if let Some(lobby) = rows.iter().find_map(|r| lobby(r)) {
        lobby.clone_into(&mut d.lobby);
    }
    d.cold = rows.iter().find_map(|r| dwarven::cold(r)).map_or(0, |cold| {
        chill(host, d.cold, cold, now);
        cold
    });
    let heat = rows.iter().find_map(|r| dwarven::heat(r)).unwrap_or(0);
    HOT.store(area == AREA && feet[1] <= 65.0 && heat >= 90 && on(host, "ch_heat"), Relaxed);

    let held = host.local_held_stack(Hand::Main);
    let id = held_id(held.as_ref());
    if id != d.held {
        d.dig.forget();
        d.held = id;
    }
    let enchants = held.as_ref().and_then(stack::tag).and_then(|t| stack::entry(t, "enchantments"));
    d.flowstate = match enchants {
        Some(Tag::Compound(map)) => stack::entry(map, "ultimate_flowstate").and_then(stack::whole).unwrap_or(0),
        _ => 0,
    };
    let fuel = held.as_ref().and_then(|s| dwarven::fuel(&game.lines(s)));

    let seldom = now.saturating_sub(d.searched) >= SELDOM;
    if seldom {
        d.searched = now;
    }
    let eye = [feet[0], feet[1] + 1.62, feet[2]];
    if area == AREA {
        look_hollows(host, d, &tab, &rows, feet, seldom);
    }
    if area == DWARVEN || area.contains("Glacite") {
        look_dwarven(host, d, feet, seldom);
    }
    if area == SHAFT {
        look_shaft(host, d, feet, eye, entered, now);
    }
    d.rocks.follow(if area.contains("Gold") || area.contains("Golem") { feet } else { [0.0; 3] });
    if (area.contains("Gold") || area.contains("Golem")) && seldom {
        d.lamps = if on(host, "golem_levers") && far(dwarven::LAMPS, feet) < 32.0 { find_lamps(host, eye) } else { Vec::new() };
    }
    look_cats(host, d, &area, feet, now);
    d.mobs = find_mobs(host, d, feet);
    if seldom {
        d.ores = if on(host, "comm_targets") { find_ores(host, d, feet) } else { Vec::new() };
    }
    ways(host, d, &area, feet);
    d.marks = marks(host, d, &area, feet, now);

    // What the blocks of the HUD say.
    let say = |key: &str| game.say(key);
    let (unix, total) = (hud::unix(), on(host, "mine_total"));
    let dwarven = area == DWARVEN || area.contains("Glacite");
    let mut texts: [Vec<String>; TEXTS] = Default::default();
    let mut ui = ui();
    let ui = &mut *ui;
    ui.storage.load(&game);
    let file = ui.storage.file("mining");
    d.hauls.at(&game, file);
    let file = ui.storage.file("kings");
    if file != d.kings_file {
        d.kings = Kings::read(&game.load(&file).unwrap_or_default());
        d.kings_file = file;
    }
    let price = |id: &str| ui.prices.any(id).unwrap_or(0.0);
    let parts: f64 = ["CONTROL_SWITCH", "ELECTRON_TRANSMITTER", "FTX_3070", "ROBOTRON_REFLECTOR", "SUPERLITE_MOTOR", "SYNTHETIC_HEART"].iter().map(|p| price(p)).sum();
    let whole = price("PRECURSOR_APPARATUS");
    d.apparatus = whole > 0.0 && whole < parts;
    let open = host.screen_menu().is_some();
    let hauled = |kind| ui.hud.haul(&d.hauls, kind, total, open, &ui.prices, &DATA, &say);
    let recent = |kind, within| d.hauls.since(kind, within, now) || crate::haul::paused(Some(kind));
    if area == AREA {
        texts[CRYSTAL] = d.crystals.lines(&say);
        texts[POWDER] = hauled(Kind::Powder);
        texts[NUCLEUS] = hauled(Kind::Nucleus);
    }
    if dwarven || area == SHAFT {
        if recent(Kind::Fossils, 600_000) {
            texts[FOSSILS] = hauled(Kind::Fossils);
        }
        if area == SHAFT || recent(Kind::Corpses, 600_000) {
            texts[CORPSE] = hauled(Kind::Corpses);
        }
        if d.cold > 0 {
            let colour = if d.cold >= 75 { 'c' } else if d.cold >= 50 { 'e' } else { 'b' };
            texts[COLD] = vec![format!("§b❄ {}§7: §{colour}{}§7/100", say("hql.cold"), d.cold)];
        }
        texts[MINESHAFT] = shaft_lines(d, &tab, &rows, &area, feet, now, &say);
    }
    texts[COMMISSIONS] = dwarven::commission_lines(&d.commissions, &say("hql.commissions"), &say("hql.commissions.done"));
    if !d.sky_mall.is_empty() {
        texts[SKY_MALL] = vec![format!("§6Sky Mall§7: §a{}", d.sky_mall)];
    }
    if recent(Kind::Gems, 300_000) {
        texts[GEMS] = hauled(Kind::Gems);
    }
    texts[FLOW] = d.streak.lines(d.flowstate, now);
    if let Some((left, most)) = fuel {
        let part = left / most;
        let colour = if part > 0.5 { 'a' } else if part > 0.2 { 'e' } else { 'c' };
        texts[FUEL] = vec![format!("§2{}§7: §{colour}{}§7/§a{}", say("hql.fuel"), data::long(left), data::brief(most))];
    }
    d.throne = dwarven && ui.hud.has(hud::MINES_AT + KING) && !d.kings.done();
    if dwarven {
        texts[CULT] = dwarven::cult(unix, &say);
        texts[MONOLITH] = hauled(Kind::Monolith);
        if !d.kings.done() {
            texts[KING] = d.kings.lines(unix, &say);
        }
    }
    ui.hud.mining = texts;
    ui.hud.hollows = (area == AREA).then(|| View {
        feet,
        places: d.hollows.all().iter().filter(|f| on(host, hollows::SHOWN[f.which])).map(|f| (f.which, f.at, crate::rooms::size(f.which))).collect(),
    });
}
/// Looks for the cat that sleeps, and for the way to its next place.
fn look_cats(host: &dyn ClientHost, d: &mut Digs, area: &str, feet: Point, now: u64) {
    if !(area.contains("Gold") || area.contains("Golem")) || !on(host, "golem_cats") {
        d.cat_way = None;
        return;
    }
    let game = Game(host);
    let file = {
        let mut ui = ui();
        ui.storage.load(&game);
        ui.storage.file("cats")
    };
    if file != d.cats.file {
        let text = game.load(&file).unwrap_or_default();
        d.cats = Cats::read(file, &text);
    }
    let near = host.client_session().client_level().and_then(|level| level.entities_in(host, feet.map(|n| n - 24.0), feet.map(|n| n + 24.0)));
    let cat = |e: &EntityRef| e.kind(host).is_some_and(|k| k.id(host).to_string().ends_with(":cat"));
    let cats: Vec<Point> = near.unwrap_or_default().iter().filter(|e| cat(e)).filter_map(|e| e.position(host)).collect();
    if d.cats.follow(feet, &cats, now) {
        game.keep(&d.cats.file, &d.cats.text());
        if d.cats.next().is_none() {
            tell(&format!("§a{}", game.say("hql.cats.done")));
        }
    }
    let goal = d.cats.next().map(|n| n.1);
    if d.cat_way.as_ref().map(|w| w.goal) != goal {
        d.cat_way = goal.and_then(|goal| Guide::new(area, goal));
    }
}
/// The server, beside the date on the scoreboard: "12/24/26 m123AB".
fn lobby(row: &str) -> Option<&str> {
    let mut words = row.split_whitespace();
    words.next().filter(|w| w.matches('/').count() == 2)?;
    words.next()
}
/// Warns as the cold comes.
fn chill(host: &dyn ClientHost, before: i32, cold: i32, now: u64) {
    if [25, 50, 75, 90].iter().any(|n| before < *n && cold >= *n) && on(host, "cold_alert") {
        ui().hud.announce("cold_alert", format!("❄ {cold}/100"), Game(host).say("hql.cold.warn"), now);
    }
}
fn look_hollows(host: &dyn ClientHost, d: &mut Digs, tab: &[String], rows: &[String], feet: Point, seldom: bool) {
    let lobby = d.lobby.clone();
    d.hollows.enter(&lobby);
    let crystals = board::under(tab, "Crystals:");
    if !crystals.is_empty() {
        d.crystals.list(&crystals);
    }
    let here = coords::block(feet);
    let inside = d.rooms.trust(rows.iter().find_map(|r| hollows::place(r)), here, host.millis());
    if let Some(which) = inside && !lobby.is_empty() {
        // One told in the wrong place is put right by who stands in it.
        if !d.hollows.find(which, here) && d.hollows.all().iter().any(|f| f.which == which && far(f.at, feet) > 150.0) {
            d.hollows.put(which, here);
        }
        share(host, d, which);
    }
    let (game, now) = (Game(host), host.millis());
    d.rooms.load(&game);
    if let Some((which, middle)) = d.rooms.walk(&lobby, inside, here) {
        d.hollows.put(which, middle);
    }
    d.rooms.save(&game, now);
    if !seldom {
        return;
    }
    let Some(level) = host.client_session().client_level() else { return };
    let (low, high) = (feet.map(|n| n - 20.0), feet.map(|n| n + 20.0));
    let divan = inside.is_some_and(|n| PLACES[n].name == "Mines of Divan");
    if let Some(which) = inside.filter(|n| hollows::holds_crystal(*n)) {
        look_crystal(host, d, which, feet);
    }
    for entity in level.entities_in(host, low, high).unwrap_or_default() {
        let Some(name) = entity.custom_name(host).ok().flatten().map(|n| data::plain(&n.plain())) else { continue };
        let Some(at) = entity.position(host) else { continue };
        if divan {
            d.detector.keeper(&name, at.map(|n| n.floor() as i32));
        }
        // A pet may be a Golden Dragon too, and bears its owner's name.
        let own = name.trim();
        if let Some(which) = hollows::person(own).filter(|_| own.starts_with("[NPC]") || own.split_whitespace().count() <= 3 && !own.starts_with('[') || own.contains("Boss Corleone")).filter(|n| PLACES[*n].name != "Dragon's Lair")
            && !lobby.is_empty()
        {
            d.hollows.find(which, coords::block(at));
            share(host, d, which);
        }
    }
}
/// How far the crystal of a structure is looked for.
const GLOWS: f64 = 48.0;
/// Looks for the crystal of the structure `which`, that the player is in.
fn look_crystal(host: &dyn ClientHost, d: &mut Digs, which: usize, feet: Point) {
    let Some(level) = host.client_session().client_level() else { return };
    for entity in level.entities_in(host, feet.map(|n| n - GLOWS), feet.map(|n| n + GLOWS)).unwrap_or_default() {
        let (Some(kind), Some(at)) = (entity.kind(host).map(|k| k.id(host).to_string()), entity.position(host)) else { continue };
        // By the name over it, or by what a stand wears.
        let is = !kind.ends_with("player") && entity.custom_name(host).ok().flatten().is_some_and(|n| hollows::crystal(&data::plain(&n.plain())) == Some(which))
            || kind.ends_with("armor_stand") && worn::seen().by(entity.id()) == Some(Worn::Crystal(which));
        if is {
            d.hollows.gem(which, coords::block(at), Sure::Seen);
            return;
        }
    }
    // The nearest end crystal, if that is what it is.
    let near = |at: &[f64; 3]| far(coords::block(*at), feet);
    if let Some(at) = worn::seen().crystals().iter().filter(|at| near(at) < GLOWS).min_by(|a, b| near(a).total_cmp(&near(b))) {
        d.hollows.gem(which, coords::block(*at), Sure::Seen);
    }
    if PLACES[which].name == "Mines of Divan" && let Some(at) = d.detector.middle() {
        d.hollows.gem(which, at, Sure::Keepers);
    }
}
fn look_dwarven(host: &dyn ClientHost, d: &mut Digs, feet: Point, seldom: bool) {
    let Some(level) = host.client_session().client_level() else { return };
    let block = |at: Block| host.block_state_string(level.block_state(host, at)?);
    if let Some(at) = d.puzzle && (far(at, feet) > 40.0 || block(at).is_some_and(|b| b.contains("air"))) {
        d.puzzle = None;
    }
    if !seldom || !on(host, "monolith_marks") {
        return;
    }
    if let Some(at) = d.monolith && block(at).is_some_and(|b| !b.contains("dragon_egg")) {
        d.monolith = None;
    }
    if d.monolith.is_some() {
        return;
    }
    for (n, at) in dwarven::MONOLITHS.into_iter().enumerate().filter(|m| far(m.1, feet) < 48.0) {
        let near = (-3..=3).flat_map(|x| (-3..=3).flat_map(move |y| (-3..=3).map(move |z| [at[0] + x, at[1] + y, at[2] + z])));
        let (mut found, mut loaded) = (None, false);
        for at in near {
            let Some(block) = block(at) else { continue };
            loaded = true;
            if block.contains("dragon_egg") {
                found = Some(at);
                break;
            }
        }
        if found.is_some() {
            d.monolith = found;
            return;
        }
        if loaded {
            d.empty.insert(n);
        }
    }
    // It comes back elsewhere: once all were looked at, they may hold it again.
    if d.empty.len() == dwarven::MONOLITHS.len() {
        d.empty.clear();
    }
}
fn look_shaft(host: &dyn ClientHost, d: &mut Digs, feet: Point, eye: Point, entered: bool, now: u64) {
    if entered || d.entered == 0 {
        (d.entered, d.portal) = (now, 0);
        let under = coords::block([feet[0], feet[1] - 1.0, feet[2]]);
        d.ladder = host.camera().map(|c| dwarven::ladder(under, c.yaw));
        (d.corpses, d.looted) = Default::default();
    }
    let Some(level) = host.client_session().client_level() else { return };
    let (low, high) = (feet.map(|n| n - 40.0), feet.map(|n| n + 40.0));
    for entity in level.entities_in(host, low, high).unwrap_or_default() {
        let Some(Worn::Corpse(kind)) = worn::seen().by(entity.id()) else { continue };
        let Some(at) = entity.position(host) else { continue };
        // A player may wear one: a corpse doesn't move and is a stand.
        let stands = entity.kind(host).is_some_and(|k| k.id(host).to_string().ends_with("armor_stand"));
        let block = coords::block(at);
        let known = d.corpses.iter().any(|c| far(c.1, block.map(|n| f64::from(n) + 0.5)) < 3.0);
        // Beside it nothing need be seen: it may stick in the ice.
        let near = || far(block, feet) < BESIDE || [1.0, 0.3, 1.7].iter().any(|up| sees(host, eye, [at[0], at[1] + up, at[2]]));
        if !stands || known || !near() {
            continue;
        }
        d.corpses.push((kind, block));
        if d.party && on(host, "corpse_share") {
            d.sends.push(format!("pc {}", coords::tell(Some(&format!("{} Corpse", CORPSES[kind].0)), block)));
        }
    }
}
/// The time before the portal goes or since the Mineshaft was entered, its kind, and how near the next is.
fn shaft_lines(d: &Digs, tab: &[String], rows: &[String], area: &str, feet: Point, now: u64, say: &dyn Fn(&str) -> String) -> Vec<String> {
    let mut out = Vec::new();
    if area == SHAFT {
        if let Some(kind) = dwarven::shaft(rows) {
            out.push(format!("§e{}§7: {kind}", say("hql.shaft.kind")));
        }
        let past = now.saturating_sub(d.entered) / 1000;
        out.push(format!("§e{}§7: §b{}", say("hql.shaft.since"), hud::clock(past)));
        for (n, (name, ..)) in CORPSES.iter().enumerate() {
            let states: Vec<_> = board::under(tab, "Frozen Corpses:").into_iter().filter(|l| l.starts_with(name)).collect();
            if states.is_empty() {
                continue;
            }
            let looted = states.iter().filter(|l| !l.contains("NOT LOOTED")).count();
            let seen = d.corpses.iter().filter(|c| c.0 == n).count();
            let colour = if looted == states.len() { 'a' } else { 'c' };
            out.push(format!("§f{name}§7: §{colour}{looted}/{} §8({} {seen})", states.len(), say("hql.shaft.seen")));
        }
    } else if d.portal > now {
        out.push(format!("§c{}§7: §e{}", say("hql.shaft.portal"), hud::clock((d.portal - now).div_ceil(1000))));
    }
    if area != SHAFT && dwarven::tunnels(feet) && let Some(line) = tab.iter().find_map(|l| l.trim().strip_prefix("Glacite Mineshafts:")) {
        out.push(format!("§ePity§7: §b{}", line.trim()));
    }
    if !out.is_empty() {
        out.insert(0, "§b§lMineshaft".to_owned());
    }
    out
}
fn find_lamps(host: &dyn ClientHost, eye: Point) -> Vec<Lamp> {
    let Some(level) = host.client_session().client_level() else { return Vec::new() };
    let [x, y, z] = dwarven::LAMPS;
    let around = (-8..=8).flat_map(|a| (-6..=6).flat_map(move |b| (-8..=8).map(move |c| [x + a, y + b, z + c])));
    let lit = |at: Block| {
        let state = host.block_state_string(level.block_state(host, at)?)?;
        state.contains("redstone_lamp").then(|| (at, state.contains("lit=true")))
    };
    dwarven::lamps(&around.filter_map(lit).collect::<Vec<_>>(), hud::unix(), eye)
}
/// The creatures to show: the golden goblins, and those the commissions want.
fn find_mobs(host: &dyn ClientHost, d: &Digs, feet: Point) -> Vec<(EntityRef, u32)> {
    let (goblins, wanted) = (d.area == AREA && on(host, "ch_goblin"), on(host, "comm_targets"));
    let wants: Vec<_> = d.commissions.iter().filter(|c| wanted && !c.done).filter_map(|c| dwarven::targets(&c.name)).filter(|t| !t.mobs.is_empty()).collect();
    if !goblins && wants.is_empty() {
        return Vec::new();
    }
    let Some(level) = host.client_session().client_level() else { return Vec::new() };
    let near = level.entities_in(host, feet.map(|n| n - 32.0), feet.map(|n| n + 32.0)).unwrap_or_default();
    let one = |entity: EntityRef| {
        let name = data::plain(&entity.custom_name(host).ok()??.plain());
        if goblins && ["Golden Goblin", "Diamond Goblin"].iter().any(|g| name.contains(g)) {
            return Some((entity, if name.contains("Diamond") { 0x55_FFFF } else { 0xFF_AA00 }));
        }
        // What fights shows its health.
        let want = wants.iter().find(|t| name.contains('❤') && t.mobs.iter().any(|m| name.contains(m)))?;
        Some((entity, want.rgb))
    };
    near.into_iter().filter_map(one).take(40).collect()
}
/// The blocks near that the commissions want.
fn find_ores(host: &dyn ClientHost, d: &Digs, feet: Point) -> Vec<(Block, u32)> {
    const AROUND: i32 = 8;
    let wants: Vec<_> = d.commissions.iter().filter(|c| !c.done).filter_map(|c| dwarven::targets(&c.name)).filter(|t| !t.blocks.is_empty()).collect();
    let Some(level) = host.client_session().client_level().filter(|_| !wants.is_empty()) else { return Vec::new() };
    let [x, y, z] = coords::block(feet);
    let mut out = Vec::new();
    for at in (-AROUND..=AROUND).flat_map(|a| (-AROUND..=AROUND).flat_map(move |b| (-AROUND..=AROUND).map(move |c| [x + a, y + b, z + c]))) {
        let Some(state) = level.block_state(host, at).and_then(|s| host.block_state_string(s)) else { continue };
        let name = cracks::name(&state);
        // "blue_stained_glass" is not "light_blue_stained_glass".
        let is = |b: &str| name.contains(b) && !(b == "blue_stained_glass" && name.starts_with("light_"));
        if let Some(want) = wants.iter().find(|t| t.blocks.iter().any(|b| is(b))) {
            out.push((at, want.rgb));
        }
    }
    out.sort_by(|a, b| far(a.0, feet).total_cmp(&far(b.0, feet)));
    out.truncate(80);
    out
}
/// The way to follow: that asked for, the one down the Deep Caverns, or to what a commission wants.
fn ways(host: &dyn ClientHost, d: &mut Digs, area: &str, feet: Point) {
    if let Some((_, guide)) = &d.way && far(guide.goal, feet) < if area == CAVERNS { 15.0 } else { 6.0 } {
        d.reached = Some(guide.goal);
        (d.way, d.asked) = (None, false);
    }
    if !d.asked {
        let goal = if area == CAVERNS && on(host, "deep_guide") {
            Some((Game(host).say("hql.deep"), BOTTOM))
        } else if area == DWARVEN && dwarven::tunnels(feet) && on(host, "tunnel_paths") {
            let all = d.commissions.iter().filter(|c| !c.done).flat_map(|c| dwarven::spots(&c.name)).filter(|s| dwarven::tunnels(s.1.map(f64::from)));
            // The one under way stays the one, though another may come nearer.
            let all: Vec<_> = all.collect();
            let same = d.way.as_ref().and_then(|w| all.iter().find(|s| s.1 == w.1.goal));
            same.or_else(|| all.iter().min_by(|a, b| far(a.1, feet).total_cmp(&far(b.1, feet)))).map(|s| (s.0.to_owned(), s.1))
        } else {
            None
        };
        match goal.filter(|g| d.reached != Some(g.1)) {
            Some((name, at)) => {
                if d.way.as_ref().is_none_or(|w| w.1.goal != at) {
                    d.way = Guide::new(area, at).map(|guide| (name, guide));
                }
            }
            None => d.way = None,
        }
    }
    if let Some((_, guide)) = &mut d.way {
        guide.track(feet);
    }
}
fn route_marks(host: &dyn ClientHost, d: &Digs) -> Vec<Mark> {
    if !on(host, "routes") {
        return Vec::new();
    }
    let colours = [0x55_FF55, 0x55_FFFF, 0x80_8080];
    d.routes.shown().into_iter().zip(colours).map(|((n, at), rgb)| Mark { name: n.to_string(), at, rgb, beam: rgb == colours[0] }).collect()
}
/// The places to mark in the world.
fn marks(host: &dyn ClientHost, d: &Digs, area: &str, feet: Point, now: u64) -> Vec<Mark> {
    let mut out = route_marks(host, d);
    let mut add = |name: &str, at: Block, rgb: u32, beam: bool| out.push(Mark { name: name.to_owned(), at, rgb, beam });
    if let Some((name, guide)) = &d.way {
        add(name, guide.goal, 0x55_FF55, false);
    }
    if area == AREA {
        if on(host, "ch_waypoints") {
            // On the crystal when there is one and its place is known, else in the middle.
            let shown = d.hollows.all().iter().filter(|f| on(host, hollows::SHOWN[f.which])).map(|f| (f.which, d.hollows.mark(f)));
            shown.filter(|(_, at)| far(*at, feet) > 12.0).for_each(|(which, at)| add(PLACES[which].name, at, PLACES[which].rgb, true));
        }
        if on(host, "ch_nucleus") && hollows::region(feet) != Region::Nucleus {
            add("Crystal Nucleus", [513, 106, 513], 0xFF_FFFF, true);
        }
        if on(host, "ch_detector") {
            // The chest is under the block told.
            d.detector.spots().iter().for_each(|at| add(&Game(host).say("hql.treasure"), *at, 0x55_FFFF, d.detector.spots().len() == 1));
        }
    }
    if area == DWARVEN || area.contains("Glacite") {
        if on(host, "comm_waypoints") {
            d.commissions.iter().filter(|c| !c.done).flat_map(|c| dwarven::spots(&c.name)).for_each(|(name, at)| add(name, at, 0x55_FFCC, false));
            if d.commissions.iter().any(|c| c.done) && !dwarven::tunnels(feet) {
                dwarven::EMISSARIES.into_iter().for_each(|at| add("Emissary", at, 0xFF_AA00, false));
            }
            if d.commissions.iter().any(|c| c.done) && dwarven::tunnels(feet) {
                add("Base Camp", dwarven::CAMP, 0xFF_AA00, false);
            }
        }
        if d.throne {
            add("King", dwarven::THRONE, 0xFF_AA00, false);
        }
        if let Some(at) = d.puzzle {
            add("Puzzler", at, 0x55_FF55, false);
        }
        if on(host, "monolith_marks") {
            match d.monolith {
                Some(at) if !sees(host, [feet[0], feet[1] + 1.62, feet[2]], middle(at)) => {}
                Some(at) => add("Dark Monolith", at, 0xAA_00FF, true),
                None => dwarven::MONOLITHS.into_iter().enumerate().filter(|m| !d.empty.contains(&m.0)).for_each(|(_, at)| add("Monolith ?", at, 0x80_40A0, false)),
            }
        }
    }
    if area == SHAFT {
        if on(host, "corpse_marks") {
            d.corpses.iter().filter(|c| !d.looted.contains(&c.1)).for_each(|(kind, at)| add(&format!("{} Corpse", CORPSES[*kind].0), *at, CORPSES[*kind].3, true));
        }
        if on(host, "shaft_marks") && let Some(at) = d.ladder.filter(|_| now.saturating_sub(d.entered) < 120_000) {
            add(&Game(host).say("hql.shaft.ladder"), at, 0xFF_FF55, false);
        }
    }
    out
}

/// Hears a message of the chat, with its colours as `§` codes; what is to become of it.
pub fn hear(host: &dyn ClientHost, flat: &str, moved: &[(String, f64)]) -> Fate {
    if !MINES.load(Relaxed) || !lockable(host) {
        return Fate::Stays;
    }
    let line = data::plain(flat);
    let said = line.trim();
    let (now, game) = (host.millis(), Game(host));
    let mut d = digs();
    let d = &mut *d;
    let apparatus = d.apparatus;
    d.loot.hear(&line, &mut d.hauls, apparatus, now);
    // The cat gave what it has: nothing more to look for.
    if said.contains("Feline Blueprint Scrap") && !said.contains(':') && !d.cats.file.is_empty() && d.cats.next().is_some() {
        d.cats.all(true);
        game.keep(&d.cats.file, &d.cats.text());
    }
    for (id, n) in moved.iter().filter(|m| m.1 > 0.0 && m.0.starts_with("ROUGH_") && m.0.ends_with("_GEM")) {
        if let Some(item) = DATA.find(id) {
            d.hauls.add(Kind::Gems, &crate::haul::bare(DATA.item(item).name), *n as i64, now);
        }
    }
    if let Some(kind) = crate::haul::opened(said) && let Some(feet) = own_feet(host) {
        let near = d.corpses.iter().filter(|c| c.0 == kind && far(c.1, feet) < BESIDE).min_by(|a, b| far(a.1, feet).total_cmp(&far(b.1, feet)));
        d.looted.extend(near.map(|c| c.1));
    }
    if d.kings.hear(&line, hud::unix()) && !d.kings_file.is_empty() {
        game.keep(&d.kings_file, &d.kings.text());
    }
    if said.starts_with("WOW! You found a Glacite Mineshaft portal!") {
        d.portal = now + PORTAL;
        if on(host, "pop_shaft") {
            ui().hud.announce("pop_shaft", "Glacite Mineshaft".into(), game.say("hql.shaft.found"), now);
        }
    } else if said.starts_with("MONOLITH! ") {
        d.monolith = None;
        d.empty.clear();
    } else if let Some(buff) = hotm::sky_mall(&line) {
        buff.clone_into(&mut d.sky_mall);
    } else if on(host, "fetchur") && let Some(item) = dwarven::fetchur(&line) {
        tell(&format!("§eFetchur§7: §a{item}"));
    } else if on(host, "puzzler") && let Some(at) = dwarven::puzzler(&line) {
        d.puzzle = Some(at);
        tell(&format!("§ePuzzler§7: §a{} {} {}", at[0], at[1], at[2]));
    }
    // Whether there is a party to tell of the corpses.
    if let Some(party) = party::joined(said) {
        d.party = party;
        if !party {
            d.sends.retain(|s| !s.starts_with("pc "));
        }
    }
    if let Some((from, told)) = party::message(said) {
        d.party = true;
        if d.area == SHAFT && from != own_name(host) && let (Some(kind), Some(at)) = (CORPSES.iter().position(|c| told.contains(&format!("{} Corpse", c.0))), coords::place(told)) {
            if d.corpses.iter().all(|c| far(c.1, at.map(|n| f64::from(n) + 0.5)) > 3.0) {
                d.corpses.push((kind, at));
            }
        }
    }
    if d.loot.corpse() && on(host, "corpse_profit") && let Some(price) = crate::haul::priced(&DATA, &ui().prices, &line) {
        return Fate::Becomes(format!("{} {price}", flat.trim_end()));
    }
    if d.area != AREA {
        return Fate::Stays;
    }
    if let (Some(which), Some(feet)) = (d.crystals.hear(&line), own_feet(host)) {
        d.hollows.gem(which, coords::block(feet), Sure::Taken);
    }
    if said == "CHEST LOCKPICKED" && let Some(eye) = own_place(host) {
        d.chests.open(eye);
    }
    if said.starts_with("The Wishing Compass can't seem to locate") {
        d.compass.clear();
    }
    if said.starts_with("You found ") && said.contains("Metal Detector") {
        d.detector.found();
    }
    if on(host, "pop_goblin") && let Some(goblin) = ["Golden Goblin", "Diamond Goblin"].iter().find(|g| said == format!("A {g} has spawned!")) {
        ui().hud.announce("pop_goblin", (*goblin).into(), game.say("hql.goblin"), now);
    }
    if let Some((which, at)) = hollows::told(&line) {
        d.hollows.find(which, at);
        if !d.lobby.is_empty() {
            d.told.insert((d.lobby.clone(), which));
        }
    } else if let (Some(which), Some(feet)) = (hollows::speaks(&line), own_feet(host)) && !d.lobby.is_empty() {
        d.hollows.find(which, coords::block(feet));
        share(host, d, which);
    }
    if on(host, "ch_filter") { d.filter.hear(flat, &line, now, &|key| game.say(key)) } else { Fate::Stays }
}
/// Whether a message tells of a place of the Crystal Hollows or of a corpse, which has a mark of its own.
pub fn tells(line: &str) -> bool {
    MINES.load(Relaxed) && DIGS.try_lock().is_ok_and(|d| d.area == AREA && hollows::told(line).is_some() || d.area == SHAFT && line.contains(" Corpse"))
}
/// Hears the action bar.
pub fn hear_bar(host: &dyn ClientHost, line: &str) {
    if MINES.load(Relaxed) && let (Some(away), Some(feet)) = (hollows::treasure(line), own_feet(host)) {
        digs().detector.hear(away, feet);
    }
}
/// Whether this sound, played at `pitch`, is that of the heat.
pub fn mutes(sound: &str, pitch: f32) -> bool {
    HOT.load(Relaxed) && sound == "minecraft:entity.wolf.pant" && pitch < 0.1
}
/// An item was used.
pub fn uses(host: &dyn ClientHost) {
    if MINES.load(Relaxed) && on(host, "ch_compass") && held_id(host.local_held_stack(Hand::Main).as_ref()) == "WISHING_COMPASS"
        && let (Some(eye), Ok(mut d)) = (own_place(host), DIGS.try_lock())
        && d.area == AREA
    {
        d.compass.uses(eye, host.millis());
        WISHES.store(host.millis() + 8000, Relaxed);
    }
}
/// Whether the corpse at `at` is known here, and so marked already.
pub fn has_corpse(at: Block) -> bool {
    DIGS.try_lock().is_ok_and(|d| d.area == SHAFT && d.corpses.iter().any(|c| far(c.1, at.map(|n| f64::from(n) + 0.5)) < 3.0))
}
/// In a Mineshaft, since when in milliseconds, and whether there is a party.
pub fn shaft(now: u64) -> Option<(u64, bool)> {
    let d = digs();
    (d.area == SHAFT && d.entered != 0).then(|| (now.saturating_sub(d.entered), d.party))
}
/// The player used a block: maybe one of the chests.
pub fn opens(host: &dyn ClientHost) {
    if MINES.load(Relaxed) && let (Some(CrosshairTarget::Block { pos, .. }), Ok(mut d)) = (host.crosshair_target(), DIGS.try_lock()) {
        d.chests.click([pos.x, pos.y, pos.z], host.millis());
    }
}
/// The player clicked: maybe one of the zoo's rocks.
pub fn pets(host: &dyn ClientHost) {
    if !MINES.load(Relaxed) || !on(host, "golem_rocks") {
        return;
    }
    let turn = host.local_player().and_then(|p| p.entity().rotation(host));
    if let (Some(eye), Some(turn), Ok(mut d)) = (own_place(host), turn, DIGS.try_lock())
        && let Some(rock) = forge::aimed(eye, etherwarp::look(turn))
    {
        d.rocks.click(rock);
    }
}
/// Reads the body of a packet of particles.
pub fn puffs(host: &dyn ClientHost, body: &[u8]) {
    let now = host.millis();
    let (wishes, strikes) = (now < WISHES.load(Relaxed), STRIKES.load(Relaxed));
    if !wishes && !strikes {
        return;
    }
    let Some(puff) = numbers(host).and_then(|ids| diana::Puff::read(body, &ids)) else { return };
    let Ok(mut d) = DIGS.try_lock() else { return };
    if wishes && puff.kind == HAPPY {
        d.compass.puff(puff.at, now);
    }
    // On the face of the block being mined.
    if strikes && let Some(at) = d.dig.at() && (0..3).all(|n| (f64::from(at[n]) - 0.2..=f64::from(at[n]) + 1.2).contains(&puff.at[n])) {
        d.spark = Some((puff.at, now));
    }
}
/// The block at `at` changed.
pub fn changed(host: &dyn ClientHost, at: Block, old: mod_api::BlockState, new: mod_api::BlockState) {
    if !MINES.load(Relaxed) {
        return;
    }
    let (Ok(mut d), Some(state)) = (DIGS.try_lock(), host.block_state_string(new)) else { return };
    let now = host.millis();
    // A pane only joins its neighbours differently.
    let other = host.block_state_string(old).is_none_or(|old| cracks::name(&old) != cracks::name(&state));
    if other && d.dig.changed(at, now) {
        d.streak.broke(now);
    }
    if d.area == AREA && let Some(feet) = own_feet(host) {
        let chest = ["chest", "trapped_chest"].contains(&cracks::name(&state));
        d.chests.change(at, chest && on(host, "ch_chests"), feet, now);
    }
}

/// `/hql route`, `/hql way`, `/hql cats` and `/hql mining reset`; true when it was one of them.
pub fn order(host: &dyn ClientHost, command: &str) -> bool {
    let game = Game(host);
    if let Some(found) = forge::order(command) {
        let mut d = digs();
        if !d.cats.file.is_empty() {
            d.cats.all(found);
            game.keep(&d.cats.file, &d.cats.text());
        }
        let key = if d.cats.file.is_empty() { "hql.cats.away" } else if found { "hql.cats.done" } else { "hql.cats.none" };
        tell(&format!("§7{}", game.say(key)));
        return true;
    }
    if let Some(order) = routes::order(command) {
        let Some(feet) = own_feet(host) else { return true };
        let mut d = digs();
        // It is shown once switched on: who writes the command wants it.
        if !on(host, "routes") {
            game.set("routes", "true");
        }
        let said = d.routes.order(&game, order, coords::block(feet));
        tell(&format!("§aRoute§7: {said}"));
        return true;
    }
    if let Some(name) = routes::way(command) {
        let (Some(feet), mut d) = (own_feet(host), digs()) else { return true };
        if name.eq_ignore_ascii_case("stop") {
            d.reached = d.way.take().map(|w| w.1.goal);
            d.asked = false;
            return true;
        }
        let area = game.area();
        let found = dwarven::named(&name, feet).filter(|_| area == DWARVEN).and_then(|(name, at)| Some((name, Guide::new(&area, at)?)));
        match found {
            Some((name, guide)) => {
                tell(&format!("§a{name}"));
                (d.way, d.asked, d.reached) = (Some((name, guide)), true, None);
            }
            None => tell(&format!("§7{}", game.say("hql.way.help"))),
        }
        return true;
    }
    let words: Vec<_> = command.trim().trim_start_matches('/').to_lowercase().split_whitespace().map(str::to_owned).collect();
    let reset = words == ["hql", "mining", "reset"];
    if reset {
        restart();
        tell(&format!("§7{}", game.say("hql.mine.reset")));
    }
    reset
}
/// Starts the session of the trackers again.
pub fn restart() {
    digs().hauls.restart();
}

type Shape = (Vec<WorldQuad>, Vec<WorldLine>);
pub const CUBE: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
pub fn middle(at: Block) -> Point {
    at.map(|n| f64::from(n) + 0.5)
}
/// Draws all of it in the world.
pub fn mark(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Ok(mut d) = DIGS.try_lock() else { return };
    let d = &mut *d;
    let mines = MINES.load(Relaxed);
    if !mines && d.marks.is_empty() {
        return;
    }
    let (now, camera, turn) = (host.millis(), event.view.camera, host.camera());
    let look = turn.map(|t| etherwarp::look([t.yaw, t.pitch]));
    let mut put = |(quads, lines): Shape| {
        // Refused when other mods filled the frame: the next one may have room.
        let _ = event.draw.quads(&quads);
        let _ = event.draw.lines(&lines);
    };
    // The ways first: they are what must show if room lacks.
    if let (Some((_, guide)), Some(look)) = (&d.way, look) && !guide.path().is_empty() {
        put((Vec::new(), crate::souls::line(guide.path(), camera, look)));
    }
    for mark in &d.marks {
        let (quads, mut lines) = etherwarp::marked(mark.at, CUBE, mark.rgb, 0x40, WorldDepth::Tested);
        if mark.beam {
            let [x, y, z] = middle(mark.at);
            lines.push(WorldLine::new([x, y + 0.5, z], [x, y + 50.0, z], 0xA000_0000 | mark.rgb, 3.0, WorldDepth::Tested));
        }
        put((quads, lines));
    }
    // From one place of a route to the next.
    let route = d.routes.shown();
    if let [now, next, ..] = route[..] && on(host, "routes") {
        put((Vec::new(), vec![WorldLine::new(middle(now.1), middle(next.1), 0xA055_FFFF, 2.0, WorldDepth::Tested)]));
    }
    if !mines {
        return;
    }
    if let (Some(first), Some(look)) = (route.first(), look) && on(host, "routes") {
        put((Vec::new(), vec![tracer(camera, look, middle(first.1), 0x55_FF55)]));
    }
    for lamp in d.lamps.iter().filter(|l| l.lit != l.goal) {
        put(etherwarp::marked(lamp.at, CUBE, if lamp.goal { 0x55_FF55 } else { 0xFF_5555 }, 0x80, WorldDepth::Tested));
    }
    if on(host, "golem_rocks") {
        // The next in green, the one after it in yellow.
        for ((_, at), rgb) in d.rocks.left().take(2).zip([0x55_FF55, 0xFF_FF55]).collect::<Vec<_>>().into_iter().rev() {
            put(etherwarp::marked(at, [0.1, 0.0, 0.1, 0.9, 0.75, 0.9], rgb, if rgb == 0x55_FF55 { 0x70 } else { 0x30 }, WorldDepth::Tested));
        }
    }
    if on(host, "golem_cats") && let (Some((_, at)), Some(way)) = (d.cats.next(), &d.cat_way) {
        if let Some(look) = look {
            put((Vec::new(), if way.path().is_empty() { vec![tracer(camera, look, middle(at), 0x55_FFFF)] } else { crate::souls::line(way.path(), camera, look) }));
        }
        put(crate::souls::shape(at, true));
    }
    if d.area == AREA {
        let chests = d.chests.all(now);
        for (at, _) in &chests {
            put(etherwarp::marked(*at, [0.06, 0.0, 0.06, 0.94, 0.88, 0.94], 0x55_FF55, 0x50, WorldDepth::Tested));
        }
        if on(host, "ch_barriers") && far([513, 118, 513], camera) < 90.0 {
            for (n, (_, _, rgb, from, to)) in CRYSTALS.iter().enumerate() {
                let bounds = std::array::from_fn(|n| if n < 3 { 0.0 } else { f64::from(to[n - 3] - from[n - 3]) });
                // One whose crystal waits to be placed shows more.
                let alpha = match d.crystals.states[n] {
                    State::Found => 0x50,
                    State::Missing => 0x20,
                    State::Placed => 0x08,
                };
                put(etherwarp::marked(*from, bounds, *rgb, alpha, WorldDepth::Tested));
            }
        }
        if on(host, "ch_walls") {
            put(hollows::walls(camera));
        }
    }
    for (entity, rgb) in &d.mobs {
        let Some([x, y, z]) = entity.position(host) else { continue };
        // The name stands over the head of whom it names.
        let bounds = [-0.4, -2.0, -0.4, 0.4, 0.0, 0.4];
        let (from, to) = ([x + bounds[0], y + bounds[1], z + bounds[2]], [x + bounds[3], y + bounds[4], z + bounds[5]]);
        put((Vec::new(), edges(from, to, *rgb, WorldDepth::Tested)));
    }
    let (mut quads, mut lines) = (Vec::new(), Vec::new());
    for (at, rgb) in &d.ores {
        let from = at.map(|n| f64::from(n) - 0.002);
        let to = at.map(|n| f64::from(n) + 1.002);
        lines.extend(edges(from, to, *rgb, WorldDepth::Tested));
    }
    if let Some((at, when)) = d.spark && now.saturating_sub(when) < 300 {
        let (from, to) = (at.map(|n| n - 0.12), at.map(|n| n + 0.12));
        lines.extend(edges(from, to, 0x55_FF55, WorldDepth::Tested));
    }
    put((std::mem::take(&mut quads), lines));
}
pub fn tracer(camera: Point, look: Point, to: Point, rgb: u32) -> WorldLine {
    WorldLine::new(std::array::from_fn(|n| camera[n] + look[n]), to, 0xD000_0000 | rgb, 2.5, WorldDepth::Tested)
}
/// The twelve edges of a box.
pub fn edges(from: Point, to: Point, rgb: u32, depth: WorldDepth) -> Vec<WorldLine> {
    let corner = |n: usize| std::array::from_fn(|axis| if n >> axis & 1 == 1 { to[axis] } else { from[axis] });
    let pairs = (0..8_usize).flat_map(|n| (0..3).filter(move |axis| n >> axis & 1 == 0).map(move |axis| (n, n | 1 << axis)));
    pairs.map(|(a, b)| WorldLine::new(corner(a), corner(b), 0xE000_0000 | rgb, 2.0, depth)).collect()
}
/// Writes the names over the marks, and draws the cold.
pub fn names(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let (Ok(mut d), Some(camera)) = (DIGS.try_lock(), host.camera()) else { return };
    let d = &mut *d;
    let mines = MINES.load(Relaxed);
    if !mines && d.marks.is_empty() || !lockable(host) {
        return;
    }
    let (eye, screen): (Point, _) = (std::array::from_fn(|n| camera.position[n]), draw.size());
    if mines && d.cold > 0 && on(host, "cold_screen") {
        frost(draw, d.cold);
    }
    let mut write = |label: &str, at: Point, rgb: u32| {
        if let Some([x, y]) = host.project(at).map(|at| paint::on_screen(at, screen)) {
            draw.text(label, [(x - draw.text_width(label) / 2.0).floor(), y.floor() - 4.0], 0xFF00_0000 | rgb, true);
        }
    };
    for mark in &d.marks {
        let [x, y, z] = middle(mark.at);
        write(&format!("{} {:.0}m", mark.name, far(mark.at, eye)), [x, y + 1.0, z], mark.rgb);
    }
    if mines && on(host, "golem_rocks") {
        for ((n, at), rgb) in d.rocks.left().take(2).zip([0x55_FF55, 0xFF_FF55]) {
            let [x, y, z] = middle(at);
            write(&format!("{n}/{}", forge::ROCKS.len()), [x, y + 0.7, z], rgb);
        }
    }
    if mines && d.cat_way.is_some() && on(host, "golem_cats") && let Some((n, at)) = d.cats.next() {
        let [x, y, z] = middle(at);
        write(&format!("Spot ({n}/{}) {:.0}m", forge::CATS.len(), far(at, eye)), [x, y + 1.0, z], 0x55_FFFF);
    }
    if d.area == AREA && mines {
        for (at, left) in d.chests.all(host.millis()).into_iter().filter(|c| sees(host, eye, middle(c.0))) {
            let [x, y, z] = middle(at);
            write(&format!("{left}s"), [x, y + 0.8, z], if left > 15 { 0x55_FF55 } else { 0xFF_5555 });
        }
        if on(host, "ch_walls") && hollows::region(eye) == Region::Nucleus {
            REGIONS.iter().for_each(|(name, rgb, at)| write(name, *at, *rgb));
        }
    }
}
/// The cold comes from the edges of the screen.
fn frost(draw: &mut dyn DrawContext, cold: i32) {
    const STEPS: usize = 10;
    let [w, h] = draw.size();
    let part = (cold as f32 / 100.0).clamp(0.0, 1.0);
    let deep = (h * 0.28 * part / STEPS as f32).ceil();
    for n in 0..STEPS {
        // One over the other: the nearer the edge, the more there are.
        let (by, alpha) = (deep * (n + 1) as f32, (22.0 * part) as u32);
        let colour = alpha << 24 | 0x9A_D8FF;
        draw.fill([0.0, 0.0, w, by], colour);
        draw.fill([0.0, h - by, w, by], colour);
        draw.fill([0.0, by, by, h - 2.0 * by], colour);
        draw.fill([w - by, by, by, h - 2.0 * by], colour);
    }
}

/// What the slots of a menu of the mines show.
#[derive(Clone, Debug, PartialEq)]
pub enum Slots {
    /// The perks: the slot, whether it is on, its level.
    Perks(Vec<(usize, hotm::State, u32)>),
    Fossil(fossil::Advice),
    /// The commissions that are done.
    Done(Vec<usize>),
}
static LYING: LazyLock<Vec<Lying>> = LazyLock::new(fossil::places);
/// The last look at such a menu, and when.
static MENU: Mutex<Option<(u64, Option<Slots>)>> = Mutex::new(None);
/// Marks the slots of the open menu, whose panel is at `rect`.
pub fn slots(host: &dyn ClientHost, draw: &mut dyn DrawContext, title: &str, rect: [f32; 4]) {
    let done = title == "Commissions" && on(host, "comm_done");
    let mountain = title.starts_with(hotm::MENU);
    let (fossils, perks) = (title == fossil::MENU && on(host, "fossil_solver"), mountain && on(host, "hotm_help"));
    let mut last = MENU.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(menu) = host.screen_menu().filter(|_| fossils || mountain || done) else {
        *last = None;
        return;
    };
    let now = host.millis();
    if last.as_ref().is_none_or(|l| now.saturating_sub(l.0) >= 150) {
        let lines: Vec<Option<Vec<String>>> = (0..54).map_while(|n| menu.slot(host, n)).map(|s| s.map(|s| Game(host).lines(&s))).collect();
        for label in ["Mithril Powder", "Gemstone Powder", "Glacite Powder"].into_iter().filter(|_| mountain) {
            if let Some(count) = lines.iter().flatten().find_map(|l| crate::hotf::told(l, &format!("{label}:"))) {
                board::holds(label, count);
            }
        }
        let found = if done { Some(read_done(&lines)) } else if fossils { read_fossil(&lines) } else { perks.then(|| read_perks(&lines)) };
        *last = Some((now, found));
    }
    let Some((_, Some(found))) = &*last else { return };
    draw_slots(draw, found, &|n| host.screen_slot(n).map(|[x, y]| [rect[0] + x, rect[1] + y]), rect, &Game(host).say("hql.fossil"));
}
pub fn read_fossil(lines: &[Option<Vec<String>>]) -> Option<Slots> {
    let name = |l: &Option<Vec<String>>| l.as_ref().and_then(|l| l.first()).map(|n| data::plain(n).trim().to_owned()).unwrap_or_default();
    let tiles: Vec<_> = lines.iter().map(|l| match name(l).as_str() {
        "Dirt" => Tile::Dirt,
        "Fossil" => Tile::Fossil,
        _ => Tile::Empty,
    }).collect();
    let progress = lines.iter().flatten().flatten().find_map(|l| fossil::progress(&data::plain(l)));
    fossil::advise(&LYING, &tiles, progress).map(Slots::Fossil)
}
pub fn read_done(lines: &[Option<Vec<String>>]) -> Slots {
    let done = |l: &Vec<String>| l.iter().skip(1).any(|l| { let l = data::plain(l); l.trim() == "COMPLETED" || l.contains("Click to claim reward") });
    Slots::Done(lines.iter().enumerate().filter(|(_, l)| l.as_ref().is_some_and(done)).map(|(n, _)| n).collect())
}
pub fn read_perks(lines: &[Option<Vec<String>>]) -> Slots {
    let perk = |(n, l): (usize, &Option<Vec<String>>)| l.as_ref().and_then(|l| Some((n, hotm::state(l)?, hotm::level(l).unwrap_or(0))));
    Slots::Perks(lines.iter().enumerate().filter_map(perk).collect())
}
pub fn draw_slots(draw: &mut dyn DrawContext, slots: &Slots, place: &dyn Fn(usize) -> Option<[f32; 2]>, rect: [f32; 4], word: &str) {
    match slots {
        Slots::Done(all) => {
            // The book still shows under it.
            for [x, y] in all.iter().filter_map(|n| place(*n)) {
                draw.fill([x, y, 16.0, 16.0], 0x9055_FF55);
            }
        }
        Slots::Perks(all) => {
            for (n, state, level) in all {
                let Some([x, y]) = place(*n) else { continue };
                let on = *state == hotm::State::On;
                let colour = if on { 0xFF55_FF55 } else { 0xFFFF_5555 };
                for edge in [[x, y, 16.0, 1.0], [x, y + 15.0, 16.0, 1.0], [x, y + 1.0, 1.0, 14.0], [x + 15.0, y + 1.0, 1.0, 14.0]] {
                    draw.fill(edge, colour);
                }
                if *level > 0 {
                    draw.text_scaled(&level.to_string(), [x + 2.0, y + 2.0], colour, true, 0.5);
                }
            }
        }
        Slots::Fossil(advice) => {
            if let Some([x, y]) = place(advice.tile) {
                draw.fill([x, y, 16.0, 16.0], 0xFF55_FF55);
                let label = format!("{:.0}%", advice.chance * 100.0);
                let wide = draw.text_width(&label) * 0.75;
                draw.text_scaled(&label, [(x + (16.0 - wide) / 2.0).floor().max(0.0), y + 5.0], 0xFF10_3010, false, 0.75);
            }
            let line = format!("{word} : {}", advice.left.join(", "));
            let wide = draw.text_width(&line);
            let left = (rect[0] + (rect[2] - wide) / 2.0).floor().clamp(0.0, (draw.size()[0] - wide).max(0.0));
            let top = (rect[1] - 13.0).max(1.0);
            draw.fill([(left - 3.0).max(0.0), top - 1.0, wide + 6.0, 11.0], 0xD000_0000);
            draw.text(&line, [left, top + 1.0], 0xFF55_FF55, true);
        }
    }
}
/// More lines for the tooltip of a perk.
pub fn tip(host: &dyn ClientHost, lines: &[String]) -> Vec<String> {
    if !MINES.load(Relaxed) && hotm::level(lines).is_none() || !on(host, "hotm_tip") {
        return Vec::new();
    }
    if hotm::level(lines).is_none() { Vec::new() } else { hotm::tip(lines, &|key| Game(host).say(key)) }
}
