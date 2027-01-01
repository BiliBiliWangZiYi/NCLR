//! What ties the farming to the game: reads the player list, the scoreboard, the chat, the blocks
//! and who is near, and shows what `farm`, `plots`, `guests` and `green` make of it.
//!
//! `GARDEN` is always taken before the window's own lock, never while it is held.
use crate::compat::ClientCompat as _;

use crate::data::{brief, long, plain, time};
use crate::digs::{CUBE, edges, far, held_id, sees, tell, tracer};
use crate::farm::{self, CROPS, Known, Pace, Rare, Rows, View, Wisdom};
use crate::green::{self, Composter, Leaf, Plan};
use crate::guests::{self, Contest, Jacob, Kept, Offer, Stats, Thanks};
use crate::haul::{Hauls, Kind, RUNS};
use crate::hollows::Fate;
use crate::json::Json;
use crate::paint;
use crate::plots::{self, Names, PLOTS, Said, State, Tab, Wait};
use crate::price::Prices;
use crate::ui::World;
use crate::{DATA, Game, board, diana, etherwarp, hud, isles, later, lockable, on, own_feet, own_place, stack, ui};
use mod_api::{ClientHost, CrosshairTarget, DrawContext, EntityRef, EquipmentSlot, Hand, Identifier, ItemStack, SoundPlay, SubmitCustomGeometryEvent, WorldDepth};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

type Point = [f64; 3];
type Block = [i32; 3];
type Rect = [f32; 4];

/// The blocks of text of the farming, in the order of the HUD's.
pub const TEXTS: usize = 15;
const MAIN: usize = 0;
const BEST: usize = 1;
const TOOL: usize = 2;
const ROW: usize = 3;
const RARE: usize = 4;
const FEVER: usize = 5;
const LEVEL: usize = 6;
const PEST: usize = 7;
const PROFIT: usize = 8;
const GUESTS: usize = 9;
const LIST: usize = 10;
const JACOB: usize = 11;
const GREEN: usize = 12;
const SERVED: usize = 13;
const COMPOST: usize = 14;
/// Where else one farms.
pub const FARMS: &str = "The Farming Islands";
const HOME: &str = "Garden";
/// How often the slower things are looked at, and what the player has counted, in milliseconds.
const OFTEN: u64 = 250;
const COUNTS: u64 = 1000;
const NEAR: f64 = 48.0;
/// How long the traces of the vacuum are looked at, and how long what they told stays.
const TRAIL: u64 = 5000;
const GUESS: u64 = 60_000;
/// How long the same speed must last to be the farm's.
const SETTLES: u64 = 60_000;
/// Before a contest starts, in seconds.
const SOON: u64 = 300;
/// The questions put to eliteskyblock.com, by their number, and how long an answer is good for.
const CONTESTS: u64 = 77_002;
const WEIGHT: u64 = 77_003;
const RANK: u64 = 77_004;
const FRESH: u64 = 10 * 60_000;
/// The keys that may be others with a farming tool in hand.
const MOVES: [&str; 8] = ["key.forward", "key.left", "key.back", "key.right", "key.jump", "key.sneak", "key.attack", "key.use"];
const SWAPS: &str = "farm_keys.txt";
/// The icons to choose from for the plots.
const ICONS: [&str; 16] = [
    "WHEAT", "CARROT_ITEM", "POTATO_ITEM", "NETHER_STALK", "PUMPKIN", "MELON", "INK_SACK:3", "SUGAR_CANE", "CACTUS", "RED_MUSHROOM", "DOUBLE_PLANT", "MOONFLOWER", "WILD_ROSE", "COMPOST", "CHEST", "BARRIER",
];

/// The other keys: those there usually are, those of the farm, and which are on now.
#[derive(Default)]
struct Swap {
    read: bool,
    farm: bool,
    sets: [Vec<String>; 2],
    since: u64,
}
/// The speed the player goes at, since when, and whether it was told to be wrong.
#[derive(Default)]
struct Going {
    speed: u32,
    since: u64,
    told: bool,
}
#[derive(Default)]
struct Garden {
    looked: u64,
    counted: u64,
    area: String,
    entered: u64,
    tab: Tab,
    known: [Known; 13],
    /// The file of the crops and that of the rest, and what they hold.
    files: [String; 2],
    kept: [String; 2],
    pace: Pace,
    rows: Rows,
    left: Option<(f64, f64)>,
    row_told: bool,
    walked: Option<(Point, u64, f64)>,
    wisdom: Wisdom,
    hauls: Hauls,
    held: String,
    crop: Option<usize>,
    tool: Option<(u32, f64)>,
    bountiful: bool,
    going: Going,
    wrong: u64,
    names: Names,
    vinyl: String,
    sprays: BTreeMap<usize, (String, u64)>,
    offers: BTreeMap<String, Offer>,
    stats: Stats,
    composter: Composter,
    stage: u64,
    icons: BTreeMap<usize, String>,
    states: BTreeMap<usize, State>,
    infested: Vec<usize>,
    kills: Vec<u64>,
    mantid: bool,
    cape: Option<bool>,
    worn: Vec<String>,
    has: HashMap<String, f64>,
    guess: Option<(Point, u64)>,
    trail: Vec<Point>,
    sucked: u64,
    seen: Vec<(EntityRef, u32)>,
    glow: Vec<(Block, u64)>,
    fever: u64,
    thanks: Thanks,
    jacob: Jacob,
    contest: Option<Contest>,
    contests: Vec<(u64, Vec<usize>)>,
    asked: [u64; 2],
    profile: (String, String),
    weight: Option<f64>,
    rank: Option<u64>,
    /// What was told already, until it is no longer so.
    told: BTreeSet<String>,
    leaf: Leaf,
    plan: Option<Plan>,
    /// Where the plan lies: the plot, then what is missing or wrong, and what is still to plant.
    house: Option<usize>,
    cells: Vec<(Block, String, u32)>,
    plants: BTreeMap<String, usize>,
    swap: Swap,
}
static GARDEN: LazyLock<Mutex<Garden>> = LazyLock::new(Mutex::default);
fn garden() -> MutexGuard<'static, Garden> {
    GARDEN.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Whether the player is where one farms, and in the Garden.
static HERE: AtomicBool = AtomicBool::new(false);
static OWN: AtomicBool = AtomicBool::new(false);
/// Whether the view is held still, whether it turns slowly, and whether a farming tool is in hand.
static STILL: AtomicBool = AtomicBool::new(false);
static SLOW: AtomicBool = AtomicBool::new(false);
/// When the vacuum last searched.
static SUCKED: AtomicU64 = AtomicU64::new(0);
/// How loud the drum of the Phantomleaf was, for the next tick.
static DRUMS: Mutex<Vec<f32>> = Mutex::new(Vec::new());
/// The numbers of the particles looked at, once asked.
static NUMBERS: Mutex<Option<[i32; 2]>> = Mutex::new(None);

/// The world was left.
pub fn leave() {
    let mut g = garden();
    let g = &mut *g;
    g.area.clear();
    (g.looked, g.entered, g.guess, g.left, g.walked, g.house, g.contest) = (0, 0, None, None, None, None, None);
    g.tab = Tab::default();
    g.rows.clear();
    g.seen.clear();
    g.glow.clear();
    g.trail.clear();
    g.kills.clear();
    g.cells.clear();
    g.leaf = Leaf::default();
    [&HERE, &OWN, &STILL, &SLOW].iter().for_each(|f| f.store(false, Relaxed));
    SUCKED.store(0, Relaxed);
    *NUMBERS.lock().unwrap_or_else(PoisonError::into_inner) = None;
}
/// Starts the session of the trackers again.
pub fn restart() {
    garden().hauls.restart();
}
fn ring(host: &dyn ClientHost) {
    let _ = host.play_local_sound(&SoundPlay::ui("minecraft:block.note_block.pling"), 0);
}
/// Shows an alert, once until `what` is no longer so.
fn alert(host: &dyn ClientHost, told: &mut BTreeSet<String>, is: bool, key: &str, what: &str, title: &str, line: String) {
    let name = format!("{key} {what}");
    if !is {
        told.remove(&name);
    } else if told.insert(name) && on(host, key) && on(host, "notifs_farming") {
        ui().hud.announce(key, title.to_owned(), line, host.millis());
        ring(host);
    }
}

/// At each tick.
pub fn follow(host: &mut dyn ClientHost) {
    let now = host.millis();
    let ours = lockable(host);
    {
        let mut g = garden();
        let farming = ours && HERE.load(Relaxed) && farm::farms(&g.held) && host.screen_menu().is_none() && host.editor_overlay().is_none();
        let farming = farming && on(host, "farm_keys");
        swap(host, &mut g.swap, farming, now);
    }
    if !ours {
        if HERE.swap(false, Relaxed) {
            ui().hud.farm = Default::default();
        }
        [&OWN, &STILL, &SLOW].iter().for_each(|f| f.store(false, Relaxed));
        return;
    }
    let Some(feet) = own_feet(host) else { return };
    let mut g = garden();
    let g = &mut *g;
    if now.saturating_sub(g.looked) >= OFTEN {
        g.looked = now;
        look(host, g, feet, now);
    }
    g.hauls.tick(now);
    g.hauls.save(&Game(host), now);
    if let Some(line) = g.thanks.done(now) && on(host, "guest_short") {
        let _ = host.chat_line(paint::styled(&line));
    }
    if !HERE.load(Relaxed) {
        return;
    }
    for volume in std::mem::take(&mut *DRUMS.lock().unwrap_or_else(PoisonError::into_inner)) {
        g.leaf.rings([feet[0], feet[2]], f64::from(volume));
    }
    walk(host, g, feet, now);
    if g.sucked != SUCKED.load(Relaxed) {
        g.sucked = SUCKED.load(Relaxed);
        g.trail.clear();
        g.guess = None;
    }
}
/// The end of the row, while farming.
fn walk(host: &dyn ClientHost, g: &mut Garden, feet: Point, now: u64) {
    if !g.pace.farming(now) {
        (g.left, g.walked) = (None, None);
        return;
    }
    let Some(crop) = g.pace.crop else { return };
    let at = [feet[0], feet[2]];
    if let Some(row) = g.rows.walk(at) {
        g.known[crop].row = Some(row);
    }
    // How fast that goes, by the last half second.
    let speed = match g.walked {
        Some((from, since, speed)) if now.saturating_sub(since) >= 500 => {
            let went = (feet[0] - from[0]).hypot(feet[2] - from[2]) * 1000.0 / now.saturating_sub(since) as f64;
            g.walked = Some((feet, now, went));
            if speed > 0.0 { went } else { speed }
        }
        Some((.., speed)) => speed,
        None => {
            g.walked = Some((feet, now, 0.0));
            0.0
        }
    };
    g.left = g.known[crop].row.and_then(|row| g.rows.left(row, at)).map(|left| (left, if speed > 0.5 { left / speed } else { 0.0 }));
    let close = g.left.is_some_and(|l| l.0 < 5.0);
    if close && !g.row_told && on(host, "pop_row") && on(host, "notifs_farming") {
        ui().hud.announce("pop_row", Game(host).say("hql.farm.row"), String::new(), now);
        ring(host);
    }
    g.row_told = close;
}
/// Puts the farm's own keys in the place of the usual ones, and back. What the player changes in the
/// game's controls stays with those that are on.
fn swap(host: &mut dyn ClientHost, s: &mut Swap, wanted: bool, now: u64) {
    if !s.read {
        s.read = true;
        if let Some(text) = Game(host).load(SWAPS) {
            let mut lines = text.lines();
            s.farm = lines.next() == Some("farm");
            for set in &mut s.sets {
                *set = lines.next().unwrap_or_default().split(' ').filter(|k| !k.is_empty()).map(str::to_owned).collect();
            }
        }
    }
    if wanted == s.farm {
        s.since = now;
        return;
    }
    // Not for an item that only passes through the hand.
    if now.saturating_sub(s.since) < 300 {
        return;
    }
    let all = host.all_keybinds();
    let held: Vec<String> = MOVES.iter().filter_map(|id| all.iter().find(|k| k.owner.is_empty() && k.id == *id).map(|k| k.key.clone())).collect();
    if held.len() < MOVES.len() {
        return;
    }
    s.sets[usize::from(s.farm)].clone_from(&held);
    (s.farm, s.since) = (wanted, now);
    let next = &mut s.sets[usize::from(wanted)];
    if next.len() < MOVES.len() {
        next.clone_from(&held);
    }
    // Kept before the change: a game that stops now finds the usual ones again.
    Game(host).keep(SWAPS, &format!("{}\n{}\n{}\n", if wanted { "farm" } else { "usual" }, s.sets[0].join(" "), s.sets[1].join(" ")));
    for (n, id) in MOVES.iter().enumerate() {
        let next = &s.sets[usize::from(wanted)][n];
        if *next != held[n] {
            host.set_keybind("", id, next, 0);
        }
    }
}

fn text_of(host: &dyn ClientHost, at: Block) -> Option<String> {
    let level = host.client_session().client_level()?;
    host.block_state_string(level.block_state(host, at)?)
}
fn number(tag: &mod_api::Compound, key: &str) -> Option<f64> {
    match stack::entry(tag, key)? {
        mod_api::Tag::Double(n) => Some(f64::from_bits(*n)),
        mod_api::Tag::Float(n) => Some(f64::from(f32::from_bits(*n))),
        tag => stack::whole(tag).map(|n| n as f64),
    }
}
fn night(host: &dyn ClientHost) -> bool {
    host.clock().is_some_and(|c| (12_500..23_500).contains(&c.day_time.rem_euclid(24_000)))
}
/// Reads the files of the profile, and writes those that changed.
fn keep(host: &dyn ClientHost, g: &mut Garden) {
    let game = Game(host);
    let files = {
        let mut ui = ui();
        ui.storage.load(&game);
        g.hauls.at(&game, ui.storage.file("farming"));
        ["farm", "garden"].map(|name| ui.storage.file(name))
    };
    if files != g.files {
        g.known = farm::read(&game.load(&files[0]).unwrap_or_default());
        read(g, &game.load(&files[1]).unwrap_or_default());
        g.files = files;
        g.kept = [farm::write(&g.known), write(g)];
        return;
    }
    for (n, text) in [farm::write(&g.known), write(g)].into_iter().enumerate() {
        if text != g.kept[n] {
            game.keep(&g.files[n], &text);
            g.kept[n] = text;
        }
    }
}
fn listed(all: &[(String, i64)]) -> String {
    all.iter().map(|(name, n)| format!("{n}*{name}")).collect::<Vec<_>>().join("|")
}
fn unlisted(text: &str) -> Vec<(String, i64)> {
    text.split('|').filter_map(|p| p.split_once('*').and_then(|(n, name)| Some((name.to_owned(), n.parse().ok()?)))).collect()
}
fn write(g: &Garden) -> String {
    let mut out = format!("names\t{}\nvinyl\t{}\ncomposter\t{}\nstage\t{}\nstats\t{}\n", g.names.text().replace('\n', "|"), g.vinyl, g.composter.text(), g.stage, g.stats.text());
    out.extend(g.sprays.iter().map(|(id, (what, until))| format!("spray\t{id}\t{what}\t{until}\n")));
    out.extend(g.icons.iter().map(|(id, icon)| format!("icon\t{id}\t{icon}\n")));
    out.extend(g.offers.iter().map(|(name, o)| format!("offer\t{name}\t{}\t{}\t{}\t{}\n", o.brass, o.xp, listed(&o.needs), listed(&o.gives))));
    out
}
fn read(g: &mut Garden, text: &str) {
    (g.names, g.vinyl, g.composter, g.stage, g.stats) = Default::default();
    g.sprays.clear();
    g.icons.clear();
    g.offers.clear();
    for line in text.lines() {
        let w: Vec<_> = line.split('\t').collect();
        match w[..] {
            ["names", names] => g.names = Names::read(&names.replace('|', "\n")),
            ["vinyl", name] => name.clone_into(&mut g.vinyl),
            ["composter", levels] => g.composter = Composter::read(levels),
            ["stage", at] => g.stage = at.parse().unwrap_or(0),
            ["stats", all] => g.stats = Stats::read(all),
            ["spray", id, what, until] => {
                if let (Ok(id), Ok(until)) = (id.parse(), until.parse()) {
                    g.sprays.insert(id, (what.to_owned(), until));
                }
            }
            ["icon", id, icon] => {
                if let Ok(id) = id.parse() {
                    g.icons.insert(id, icon.to_owned());
                }
            }
            ["offer", name, brass, xp, needs, gives] => {
                g.offers.insert(name.to_owned(), Offer { needs: unlisted(needs), gives: unlisted(gives), brass: brass.parse().unwrap_or(0), xp: xp.parse().unwrap_or(0) });
            }
            _ => {}
        }
    }
}

/// Reads all that needn't be read at each tick.
fn look(host: &dyn ClientHost, g: &mut Garden, feet: Point, now: u64) {
    let game = Game(host);
    let area = crate::souls::island(&game.area()).to_owned();
    if area != g.area {
        g.area.clone_from(&area);
        g.entered = now;
        g.told.retain(|t| t.starts_with("pop_crop") || t.starts_with("pop_green"));
        g.rows.clear();
    }
    let (own, farms) = (area == HOME, area == HOME || area == FARMS);
    OWN.store(own, Relaxed);
    crate::sounds::farms(own);
    if HERE.swap(farms, Relaxed) && !farms {
        ui().hud.farm = Default::default();
        STILL.store(false, Relaxed);
        SLOW.store(false, Relaxed);
    }
    let unix = hud::unix();
    keep(host, g);
    contests(host, g, now, unix);
    alert(host, &mut g.told, g.stage > 0 && unix >= g.stage, "pop_green", "", "Greenhouse", game.say("hql.green.grown"));
    if !farms {
        return;
    }
    hold(host, g, now);
    let tab: Vec<String> = host.client_session().client_tab_list().iter().flat_map(|t| &t.entries).map(|e| board::flat(&e.display)).collect();
    if own {
        g.tab = Tab::read(&tab);
        learn(host, g, now, unix);
    } else {
        g.tab = Tab::default();
        g.tab.fortune = tab.iter().find_map(|l| plain(l).trim().strip_prefix("Farming Fortune: ").and_then(|n| n.trim_start_matches(|c: char| !c.is_ascii_digit()).replace(',', "").parse().ok())).unwrap_or(0.0);
    }
    if now.saturating_sub(g.counted) >= COUNTS {
        g.counted = now;
        count(host, g);
    }
    near(host, g, feet, own, now);
    texts(host, g, now, unix);
}
/// What is in the hand, and what that is for.
fn hold(host: &dyn ClientHost, g: &mut Garden, now: u64) {
    let held = host.local_held_stack(Hand::Main);
    let id = held_id(held.as_ref());
    g.crop = farm::tooled(&id, night(host)).or_else(|| g.pace.crop.filter(|_| g.pace.farming(now)));
    let tag = held.as_ref().and_then(stack::tag);
    g.tool = tag.and_then(|t| Some((number(t, "levelable_lvl")? as u32, number(t, "levelable_exp").unwrap_or(0.0))));
    g.bountiful = tag.and_then(|t| stack::text(t, "modifier")).is_some_and(|m| m == "bountiful");
    SLOW.store(on(host, "farm_slow") && farm::farms(&id), Relaxed);
    if id != g.held {
        // The vacuum says what the Stereo Harmony plays.
        if id.contains("VACUUM") && let Some(lines) = held.as_ref().map(|s| Game(host).lines(s)) {
            plays(g, &lines);
        }
        g.held = id;
    }
}
fn plays(g: &mut Garden, lines: &[String]) {
    if let Some(name) = lines.iter().map(|l| plain(l)).find_map(|l| l.split_once("Now Playing: ").map(|n| n.1.trim().to_owned())) {
        g.vinyl = if name == "None" || name == "Nothing" { String::new() } else { name };
    }
}
/// What the player wears and has.
fn count(host: &dyn ClientHost, g: &mut Garden) {
    let worn: Vec<_> = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet].into_iter().filter_map(|slot| host.local_equipment(slot)).collect();
    g.mantid = worn.iter().filter_map(stack::tag).any(|t| stack::text(t, "modifier").is_some_and(|m| m == "mantid"));
    g.worn = worn.iter().map(|s| held_id(Some(s))).collect();
    g.has.clear();
    for stack in host.local_inventory().unwrap_or_default().iter().flatten() {
        *g.has.entry(held_id(Some(stack))).or_default() += f64::from(stack.count());
    }
    let ui = ui();
    for (_, id, n) in ui.sacks.items() {
        *g.has.entry(id.to_owned()).or_default() += n;
    }
    // The menu of the equipment, once opened, tells of the cape.
    let worn = ui.places.of("equipment");
    g.cape = (!worn.is_empty()).then(|| worn.iter().any(|s| s.contains("ZORROS_CAPE")));
}
/// What the player list says that is worth keeping, and what there is to tell of it.
fn learn(host: &dyn ClientHost, g: &mut Garden, now: u64, unix: u64) {
    let game = Game(host);
    let settled = now.saturating_sub(g.entered) > 5000;
    let tab = g.tab.clone();
    for (crop, tier, part) in &tab.crops {
        (g.known[*crop].tier, g.known[*crop].part) = (*tier, part.unwrap_or(-1.0));
    }
    if let Some((crop, own)) = tab.own {
        let bonus = tab.chance.filter(|c| c.1).map_or(0, |c| c.0);
        g.known[crop].fortune = (tab.fortune + own) * (1.0 - farm::malus(tab.alive.unwrap_or(0), bonus));
    }
    if let Some(crop) = g.pace.crop && g.pace.farming(now) {
        g.known[crop].speed = g.pace.speed();
        go(host, g, crop, now);
    }
    if tab.alive.is_some() || !tab.plots.is_empty() {
        g.infested = tab.plots.iter().filter_map(|p| g.names.id(p)).collect();
    }
    // The spray of the plot the player is on is told to the second.
    let here = own_feet(host).and_then(|f| plots::plot([f[0], f[2]]));
    if let (Some(id), Some(spray)) = (here, &tab.spray) && settled {
        match spray {
            Some((what, left)) => {
                let until = unix + left;
                if g.sprays.get(&id).is_none_or(|s| s.0 != *what || s.1.abs_diff(until) > 30) {
                    g.sprays.insert(id, (what.clone(), until));
                }
            }
            None => {
                if g.sprays.get(&id).is_some_and(|s| s.1 > unix + 30) {
                    g.sprays.remove(&id);
                }
            }
        }
    }
    let over: Vec<usize> = g.sprays.iter().filter(|s| s.1.1 <= unix).map(|s| *s.0).collect();
    for id in over {
        let (what, until) = g.sprays.remove(&id).unwrap_or_default();
        if unix - until < 60 {
            let name = g.names.name(id).to_owned();
            alert(host, &mut g.told, false, "pop_spray", &name, "", String::new());
            alert(host, &mut g.told, true, "pop_spray", &name, "Spray", game.say("hql.pest.spray_end").replacen("{}", &what, 1).replacen("{}", &name, 1));
        }
    }
    if let Some(left) = tab.stage {
        let at = unix + left;
        if g.stage.abs_diff(at) > 60 {
            g.stage = at;
        }
    }
    if !settled {
        return;
    }
    let t = &mut g.told;
    if tab.cooldown.is_some() {
        // Told only once it was waited for.
        if tab.cooldown != Some(Wait::Ready) {
            t.insert("waits".into());
        }
        let ready = tab.cooldown == Some(Wait::Ready);
        if !ready || t.contains("waits") {
            alert(host, t, ready, "pop_pestready", "", "Pests", game.say("hql.pest.ready"));
        }
    }
    match &tab.bonus {
        Some(Some(_)) => {
            t.insert("bonus".into());
            alert(host, t, false, "pop_phillip", "", "", String::new());
        }
        Some(None) if t.remove("bonus") => alert(host, t, true, "pop_phillip", "", "Pesthunter Phillip", game.say("hql.pest.bonus_end")),
        _ => {}
    }
    alert(host, t, !tab.full.is_empty(), "pop_trap", "full", "Pest Traps", format!("{} {}", game.say("hql.pest.full"), tab.full.join(", ")));
    alert(host, t, !tab.bare.is_empty(), "pop_trap", "bare", "Pest Traps", format!("{} {}", game.say("hql.pest.bare"), tab.bare.join(", ")));
    if let (Some(matter), Some(fuel)) = (tab.matter, tab.fuel) {
        let left = g.composter.lasts(matter, fuel);
        alert(host, &mut g.told, left <= 600.0, "pop_compost", "", "Composter", if left > 0.0 { game.say("hql.compost.soon") } else { game.say("hql.compost.empty") });
    }
    if let Some(here) = &tab.guests {
        g.offers.retain(|name, _| here.contains(name) || here.is_empty() && !settled);
    }
}
/// The speed the player farms at: one kept for a while is that of the crop's farm.
fn go(host: &dyn ClientHost, g: &mut Garden, crop: usize, now: u64) {
    let Some(speed) = ui().hud.speed.map(|s| s.round() as u32).filter(|s| *s > 0) else { return };
    if speed != g.going.speed {
        g.going = Going { speed, since: now, told: false };
        return;
    }
    let (since, walks) = (now.saturating_sub(g.going.since), g.known[crop].walks);
    if since >= SETTLES && g.pace.speed() > 5.0 {
        g.known[crop].walks = speed;
    } else if walks > 0 && walks != speed && since >= 3000 && !g.going.told {
        g.going.told = true;
        if on(host, "pop_speed") && on(host, "notifs_farming") {
            ui().hud.announce("pop_speed", CROPS[crop].name.to_owned(), Game(host).say("hql.farm.speed_wrong").replacen("{}", &speed.to_string(), 1).replacen("{}", &walks.to_string(), 1), now);
        }
    }
}
/// Asks for the contests to come and for the player's weight.
fn contests(host: &dyn ClientHost, g: &mut Garden, now: u64, unix: u64) {
    g.contests.retain(|c| c.0 + 1200 > unix);
    let wants = on(host, "pop_crop") || HERE.load(Relaxed);
    if wants && now >= g.asked[0] {
        g.asked[0] = now + if g.contests.iter().any(|c| c.0 > unix) { 6 * FRESH } else { FRESH };
        later().ask.push(("https://api.eliteskyblock.com/contests/at/now".into(), CONTESTS));
    }
    if OWN.load(Relaxed) && on(host, "farm_weight") && now >= g.asked[1] && let Some(player) = host.local_player() {
        g.asked[1] = now + FRESH;
        g.profile.0 = format!("{:032x}", player.uuid());
        later().ask.push((format!("https://api.eliteskyblock.com/weight/{}", g.profile.0), WEIGHT));
    }
    let next = g.contests.iter().find(|c| c.0 > unix && c.0 - unix <= SOON).cloned();
    if let Some((at, crops)) = next {
        let wanted: Vec<_> = crops.iter().filter(|c| on(host, farm::WANTED[**c])).map(|c| CROPS[*c].name).collect();
        alert(host, &mut g.told, !wanted.is_empty(), "pop_crop", &at.to_string(), "Jacob's Contest", format!("{} {}", wanted.join(", "), Game(host).say("hql.jacob.soon")));
    }
    // Its lines are on the scoreboard, wherever it is farmed.
    let old = g.contest.take();
    g.contest = guests::contest(&board::latest().rows);
    if let Some(old) = old.filter(|o| g.contest.is_none() && o.left < 90 && o.count > 0.0) && on(host, "jacob_sum") {
        let medal = old.medal.map(|m| format!(" §7- {}{}", guests::MEDALS[m].1, guests::MEDALS[m].0)).unwrap_or_default();
        tell(&format!("§eJacob's Contest§7: §f{} §6{}{medal}", CROPS[old.crop].name, long(old.count)));
        g.told.insert(format!("contest {}", old.crop));
    } else if g.contest.is_none() {
        g.contest = None;
    }
    if let Some(c) = &g.contest {
        g.told.retain(|t| !t.starts_with("contest "));
        g.told.insert(format!("contest {}", c.crop));
    }
}
/// An answer of eliteskyblock.com; whether it was one.
pub fn answered(number: u64, body: Option<&str>) -> bool {
    if ![CONTESTS, WEIGHT, RANK].contains(&number) {
        return false;
    }
    let Some(json) = body.and_then(Json::parse) else { return true };
    let mut g = garden();
    match number {
        CONTESTS => {
            if let Some(Json::Map(all)) = json.get("contests") {
                let crops = |list: &Json| list.list().map(|l| l.iter().filter_map(|c| farm::named(c.text()?)).collect::<Vec<_>>()).unwrap_or_default();
                g.contests = all.iter().filter_map(|(at, list)| Some((at.parse().ok()?, crops(list)))).collect();
                g.contests.sort_by_key(|c| c.0);
            }
        }
        WEIGHT => {
            let chosen = json.get("selectedProfileId").and_then(Json::text).unwrap_or_default().to_owned();
            let all = json.get("profiles").and_then(Json::list);
            let own = all.and_then(|l| l.iter().find(|p| p.get("profileId").and_then(Json::text) == Some(&chosen)).or(l.first()));
            g.weight = own.and_then(|p| p.get("totalWeight")).and_then(Json::number);
            if g.weight.is_some() && !chosen.is_empty() {
                later().ask.push((format!("https://api.eliteskyblock.com/leaderboard/farmingweight/{}/{chosen}", g.profile.0), RANK));
                g.profile.1 = chosen;
            }
        }
        _ => g.rank = json.get("rank").and_then(Json::number).filter(|n| *n > 0.0).map(|n| n as u64),
    }
    true
}
/// Whether a creature's name is that of a pest.
pub fn pest(name: &str) -> Option<&'static plots::Pest> {
    let marked = name.contains('\u{2764}') || name.contains('\u{d60}') || name.contains('\u{e07f}') || name.contains('\u{e018}');
    // "Moth" is in "Lunar Moth" too.
    plots::pests().filter(|p| marked && name.split(|c: char| !c.is_ascii_alphabetic() && c != ' ').any(|w| w.trim() == p.name || w.trim().ends_with(&format!(" {}", p.name)))).max_by_key(|p| p.name.len())
}
/// Who is near: the pests in view, and the Greenhouse's plants.
fn near(host: &dyn ClientHost, g: &mut Garden, feet: Point, own: bool, now: u64) {
    g.seen.clear();
    g.glow.retain(|b| b.1 > now);
    let Some(level) = host.client_session().client_level().filter(|_| own) else { return };
    let eye = own_place(host).unwrap_or(feet);
    let wanted = on(host, "pest_marks") || on(host, "pest_lines");
    let grows = g.contest.as_ref().map(|c| c.crop);
    let (mut stands, mut house) = (Vec::new(), None);
    let plans = g.plan.is_some() && on(host, "green_paste");
    for entity in level.entities_in(host, feet.map(|n| n - NEAR), feet.map(|n| n + NEAR)).unwrap_or_default() {
        let Some(at) = entity.position(host) else { continue };
        let name = entity.custom_name(host).ok().flatten().map(|n| plain(&n.plain())).unwrap_or_default();
        if wanted && g.seen.len() < 40 && let Some(pest) = pest(&name) && sees(host, eye, [at[0], at[1] + 0.4, at[2]]) {
            g.seen.push((entity, if grows.is_some() && pest.crop == grows { 0x55_FF55 } else { 0xFF_5555 }));
        }
        if name.contains("Carpenter") {
            house = plots::plot([at[0], at[2]]);
        }
        if plans {
            if entity.kind(host).is_some_and(|k| k.id(host).to_string().ends_with("armor_stand")) {
                stands.push((at, entity));
            }
        }
    }
    if house.is_some() {
        g.house = house;
    }
    if g.house.is_some_and(|id| plots::plot([feet[0], feet[2]]) != Some(id)) {
        g.house = None;
    }
    lay(host, g, &stands);
}
/// Compares the Greenhouse with the plan.
fn lay(host: &dyn ClientHost, g: &mut Garden, stands: &[(Point, EntityRef)]) {
    g.cells.clear();
    g.plants.clear();
    let (Some(plan), Some(id)) = (&g.plan, g.house) else { return };
    let corner = plots::corner(id).map(|n| n as i32 + 43);
    let mut there = HashMap::<[i32; 2], String>::new();
    for (at, entity) in stands {
        let cell = [at[0].floor() as i32 - corner[0], at[2].floor() as i32 - corner[1]];
        if cell.iter().all(|n| (0..10).contains(n)) && let Some(name) = crate::carnival::worn(host, *entity, EquipmentSlot::Head).and_then(|s| s.display_name_plain(host)) {
            there.insert(cell, plain(&name));
        }
    }
    for (x, row) in plan.iter().enumerate() {
        for (z, wanted) in row.iter().enumerate() {
            let cell = [x as i32, z as i32];
            let at = [corner[0] + cell[0], 74, corner[1] + cell[1]];
            let block = text_of(host, at).map(|s| crate::trees::block(&s).to_owned()).filter(|s| !s.ends_with("air") && !s.contains("barrier") && !s.contains("light"));
            let now = there.get(&cell).cloned().or(block);
            if wanted.is_empty() || wanted.starts_with('?') {
                // What is to come may have come.
                let mutation = wanted.strip_prefix('?').unwrap_or_default();
                if now.is_some() && !(green::fits(mutation, now.as_deref()) == Some(true) && !mutation.is_empty()) && !wanted.is_empty() {
                    g.cells.push((at, format!("✖ {mutation}"), 0xFF_5555));
                }
                continue;
            }
            match green::fits(wanted, now.as_deref()) {
                Some(true) => {}
                Some(false) => g.cells.push((at, format!("✖ {wanted}"), 0xFF_5555)),
                None => {
                    g.cells.push((at, wanted.clone(), 0xFF_FF55));
                    *g.plants.entry(wanted.clone()).or_default() += 1;
                }
            }
        }
    }
}

fn coma(n: f64) -> String {
    format!("{n:.1}").replace('.', ",")
}
/// Writes the blocks of text.
fn texts(host: &dyn ClientHost, g: &mut Garden, now: u64, unix: u64) {
    let game = Game(host);
    let say = |key: &str| game.say(key);
    let is = |key: &str| on(host, key);
    let own = g.area == HOME;
    let mut out: [Vec<String>; TEXTS] = Default::default();
    let mut ui = ui();
    let ui = &mut *ui;
    let farming = g.pace.farming(now);
    if let Some(crop) = g.crop {
        if g.tab.own.is_none() && g.known[crop].fortune == 0.0 {
            g.known[crop].fortune = g.tab.fortune;
        }
        let known = &g.known[crop];
        let money = farm::money(crop, known.fortune, known.speed, g.bountiful, &ui.prices);
        out[MAIN] = farm::farm_lines(&View { crop, known, farming, xp: g.wisdom.hourly(now), money }, &is, &say);
        let tool = &mut out[TOOL];
        if is("farm_fortune") && g.tab.fortune > 0.0 {
            let lost = farm::malus(g.tab.alive.unwrap_or(0), g.tab.chance.filter(|c| c.1).map_or(0, |c| c.0));
            let lost = if lost > 0.0 { format!(" §c(-{:.0}% Pests)", lost * 100.0) } else { String::new() };
            tool.push(format!("§eFortune§7: §6{}☘{lost}", long(known.fortune.max(g.tab.fortune).round())));
        }
        if is("farm_hoe") && let Some((level, xp)) = g.tool {
            tool.push(farm::hoe_line(level, xp, &say("hql.farm.hoe_up")));
        }
        if is("farm_walk") && let Some(speed) = ui.hud.speed {
            let (usual, good) = (CROPS[crop].speed, known.walks);
            let goal = if good > 0 { good } else { usual };
            tool.push(format!("§e{}§7: {}{speed:.0} §7/ {goal}{}", say("hql.farm.speed"), if speed.round() as u32 == goal { "§a" } else { "§c" }, if good > 0 { String::new() } else { format!(" §8({})", say("hql.farm.usual")) }));
        }
        if is("farm_mooshroom") && ui.pets.out.as_ref().is_some_and(|p| p.name.contains("Mooshroom")) && known.speed > 0.0 {
            tool.push(format!("§eMooshroom Cow§7: §c{} Mushrooms§7/h", brief(known.speed * CROPS[crop].base * 3600.0)));
        }
        out[BEST] = if own { farm::best_lines(&g.known) } else { Vec::new() };
    }
    if farm::farms(&g.held) && is("farm_angle") && let Some(turn) = host.camera() {
        let yaw = (f64::from(turn.yaw) + 180.0).rem_euclid(360.0) - 180.0;
        out[TOOL].push(format!("§eYaw§7: §f{} §ePitch§7: §f{}", coma(yaw), coma(f64::from(turn.pitch))));
    }
    if STILL.load(Relaxed) {
        out[TOOL].push(format!("§c§l{}", say("hql.farm.still")));
    }
    if let Some((left, takes)) = g.left {
        out[ROW] = vec![format!("§e{}§7: §b{left:.0}m{}", say("hql.farm.row"), if takes > 0.0 { format!(" §7(§b{takes:.0}s§7)") } else { String::new() })];
    }
    let open = host.screen_menu().is_some();
    let hauls = &g.hauls;
    let hauled = |hud: &hud::Hud, kind| hud.haul(hauls, kind, is("farm_total"), open, &ui.prices, &DATA, &say);
    let recent = |kind, within| hauls.since(kind, within, now) || crate::haul::paused(Some(kind));
    if recent(Kind::Crops, 600_000) {
        out[RARE] = hauled(&ui.hud, Kind::Crops);
    }
    if g.fever > now || recent(Kind::Fever, 60_000) {
        out[FEVER] = hauled(&ui.hud, Kind::Fever);
        if g.fever > now {
            let head = format!("§c§lCrop Fever §e{}s", (g.fever - now).div_ceil(1000));
            if out[FEVER].is_empty() { out[FEVER].push(head) } else { out[FEVER][0] = head }
        }
    }
    if recent(Kind::Pests, 600_000) {
        out[PROFIT] = hauled(&ui.hud, Kind::Pests);
    }
    if own {
        let lines = &mut out[LEVEL];
        if is("farm_level") && !g.tab.level.is_empty() {
            lines.push(format!("§2Garden {}", g.tab.level.replace(" (", "§7: §b").trim_end_matches(')').replace('.', ",")));
        }
        if is("farm_weight") && let Some(weight) = g.weight {
            lines.push(format!("§6Farming Weight§7: §e{}{}", coma(weight), g.rank.map(|r| format!(" §8(#{})", long(r as f64))).unwrap_or_default()));
        }
        if is("farm_filter") && let Some((_, gives)) = board::latest().rows.iter().find_map(|r| farm::filter(&plain(r))) {
            lines.push(format!("§aAtmospheric Filter§7: §f{gives}"));
        }
        if is("farm_armour") && let Some((name, needs)) = farm::armour(&DATA, &g.worn, &|id| g.has.get(id).copied().unwrap_or(0.0)) {
            lines.push(format!("§e{}§7: §f{name}", say("hql.farm.next")));
            lines.extend(needs.iter().map(|(what, has, n)| format!(" §f{what}§7: {}{}§7/{}", if has >= n { "§a" } else { "§c" }, long(*has), long(*n))));
        }
        out[PEST] = pests(g, now, unix, &is, &say);
        guests_lines(g, ui, &mut out, &say);
        out[JACOB] = jacob(host, g, unix, &say);
        if let Some(left) = g.stage.checked_sub(unix).filter(|_| g.stage > 0) {
            out[GREEN] = vec!["§a§lGreenhouse".into(), format!("§e{}§7: §b{}", say("hql.green.next"), time(left as f64))];
        } else if g.stage > 0 {
            out[GREEN] = vec!["§a§lGreenhouse".into(), format!("§a{}", say("hql.green.grown"))];
        }
        if g.house.is_some() && g.plan.is_some() {
            let wrong = g.cells.iter().filter(|c| c.2 == 0xFF_5555).count();
            out[GREEN].push(format!("§e{}§7: §f{} §7- §c{wrong} ✖", say("hql.green.plan"), g.plants.values().sum::<usize>()));
            out[GREEN].extend(g.plants.iter().take(6).map(|(name, n)| format!(" §7{n}x §f{name}")));
        }
        if g.leaf.on {
            out[GREEN].push(format!("§aPhantomleaf§7: §e{}", match g.leaf.places().len() { 0 => say("hql.green.walk"), 1 => say("hql.green.found"), n => format!("{n} ? {}", say("hql.green.walk")) }));
        }
        if let (Some(matter), Some(fuel)) = (g.tab.matter, g.tab.fuel) {
            let left = g.composter.lasts(matter, fuel);
            out[COMPOST] = vec!["§2§lComposter".into(), format!("§e{}§7: {}", say("hql.compost.left"), if left > 0.0 { format!("§b{}", time(left)) } else { format!("§c{}", say("hql.compost.empty")) })];
            if is("compost_cost") && let Some((cost, gain)) = g.composter.money(&|id| ui.prices.any(id).unwrap_or(0.0)) {
                out[COMPOST].push(format!("§e{}§7: §c-{} Coins§7/h", say("hql.compost.cost"), brief(cost)));
                out[COMPOST].push(format!("§eProfit§7: {}{} Coins§7/h", if gain >= cost { "§6" } else { "§c-" }, brief((gain - cost).abs())));
            }
            if let Some(stored) = &g.tab.stored {
                out[COMPOST].push(format!("§eCompost§7: §a{stored}"));
            }
        }
    }
    ui.hud.farm = out;
}
fn pests(g: &mut Garden, now: u64, unix: u64, is: &dyn Fn(&str) -> bool, say: &dyn Fn(&str) -> String) -> Vec<String> {
    let (tab, mut out) = (&g.tab, Vec::new());
    if is("pest_plots") && !g.infested.is_empty() {
        out.push(format!("§e{}§7: §c{}", say("hql.pest.plots"), g.infested.iter().map(|id| g.names.name(*id)).collect::<Vec<_>>().join("§7, §c")));
    }
    if is("pest_cool") && let Some(wait) = tab.cooldown {
        out.push(format!("§eCooldown§7: {}", match wait { Wait::Ready => format!("§a{}", say("hql.pest.now")), Wait::Full => "§cMax".into(), Wait::In(s) => format!("§b{}", time(s as f64)) }));
    }
    if is("pest_bonus") && let Some((n, lit)) = tab.chance {
        out.push(format!("§eBonus Pest Chance§7: {}{n} §8({})", if lit { "§a" } else { "§c" }, say(if lit { "hql.pest.on" } else { "hql.pest.off" })));
    }
    if is("pest_phillip") && let Some(bonus) = &tab.bonus {
        out.push(format!("§ePhillip§7: {}", bonus.as_ref().map_or_else(|| "§c✖".to_owned(), |(what, left)| format!("§6{what} §b{}", time(*left as f64)))));
    }
    if is("pest_spray") {
        out.extend(g.sprays.iter().filter(|s| s.1.1 > unix).take(6).map(|(id, (what, until))| format!("§eSpray {}§7: §f{what} §b{}", g.names.name(*id), time((until - unix) as f64))));
    }
    if is("pest_traps") && let Some(traps) = &tab.traps {
        let full = if tab.full.is_empty() { String::new() } else { format!(" §a{} {}", say("hql.pest.full"), tab.full.join(", ")) };
        let bare = if tab.bare.is_empty() { String::new() } else { format!(" §c{} {}", say("hql.pest.bare"), tab.bare.join(", ")) };
        out.push(format!("§ePest Traps§7: §f{traps}{full}{bare}"));
    }
    if is("pest_vinyl") {
        let sung = plots::sung(&g.vinyl);
        if !g.vinyl.is_empty() {
            out.push(format!("§eStereo Harmony§7: §d{}{}", g.vinyl, sung.map(|p| format!(" §7({})", p.name)).unwrap_or_default()));
        }
        let best = g.contest.as_ref().and_then(|c| plots::eats(c.crop)).filter(|p| sung.is_none_or(|s| s.name != p.name));
        out.extend(best.map(|p| format!("§c➜ {} §7({})", p.vinyl, p.name)));
    }
    g.kills.retain(|k| now.saturating_sub(*k) < 600_000);
    if is("pest_mantid") && g.mantid && !g.kills.is_empty() {
        let (n, first) = (g.kills.len().min(20), g.kills[g.kills.len().saturating_sub(20)]);
        out.push(format!("§eMantid§7: §a{n}§7/20 §b{}", time(((600_000 - now.saturating_sub(first)) / 1000) as f64)));
    }
    if !out.is_empty() {
        out.insert(0, format!("§c§lPests{}", tab.alive.map(|n| format!(" §7({n})")).unwrap_or_default()));
    }
    out
}
fn guests_lines(g: &Garden, ui: &crate::ui::Ui, out: &mut [Vec<String>; TEXTS], say: &dyn Fn(&str) -> String) {
    let Some(here) = &g.tab.guests else { return };
    out[GUESTS] = vec![format!("§b§l{} §7({}/5)", say("hql.guest.title"), here.len())];
    if let Some(wait) = g.tab.next {
        out[GUESTS].push(format!("§e{}§7: {}", say("hql.guest.next"), match wait { Wait::In(s) => format!("§b{}", time(s as f64)), _ => format!("§c{}", say("hql.guest.full")) }));
    }
    let list = shopping(g, &ui.prices);
    if !list.is_empty() {
        out[LIST] = vec![format!("§b§l{}", say("hql.guest.list"))];
        out[LIST].extend(list.iter().take(12).map(|(name, cost)| format!("{name} {cost}")));
    }
    out[SERVED] = g.stats.lines(say);
}
fn shopping(g: &Garden, prices: &Prices) -> Vec<(String, String)> {
    let has = |name: &str| crate::haul::id(&DATA, name).and_then(|id| g.has.get(&id).copied()).unwrap_or(0.0);
    guests::shopping(&g.offers, g.tab.guests.as_deref().unwrap_or_default(), &DATA, prices, &has)
}
fn jacob(host: &dyn ClientHost, g: &Garden, unix: u64, say: &dyn Fn(&str) -> String) -> Vec<String> {
    if let Some(c) = &g.contest {
        let mut out = vec![format!("§e§l{}§7: §b{}", CROPS[c.crop].name, time(c.left as f64))];
        if on(host, "jacob_medal") {
            let medal = c.medal.map(|m| format!(" {}{}", guests::MEDALS[m].1, guests::MEDALS[m].0)).unwrap_or_default();
            out.push(format!("§e{}§7: §6{}{medal}", say("hql.jacob.got"), long(c.count)));
            let known = &g.known[c.crop];
            if known.speed > 0.0 {
                let left = guests::score(c.crop, known.fortune, known.speed) * c.left as f64 / 1200.0;
                out.push(format!("§e{}§7: §6{}", say("hql.jacob.end"), brief(c.count + left)));
            }
        }
        return out;
    }
    let crops = |all: &[usize]| all.iter().map(|c| format!("{}{}{}", if g.tab.boosted == Some(*c) && g.tab.contest.is_some() { "§6☘ " } else { "" }, if on(host, farm::WANTED[*c]) { "§f" } else { "§8" }, CROPS[*c].name)).collect::<Vec<_>>().join("§7, ");
    if let Some((true, left)) = g.tab.contest {
        return vec![format!("§e§lJacob's Contest§7: §a{} §b{}", say("hql.jacob.now"), time(left as f64)), crops(&g.tab.grows)];
    }
    let next = g.contests.iter().find(|c| c.0 > unix);
    match (next, g.tab.contest) {
        (Some((at, all)), _) => vec![format!("§e§lJacob's Contest§7: §b{}", time((at - unix) as f64)), crops(all)],
        (None, Some((false, left))) => vec![format!("§e§lJacob's Contest§7: §b{}", time(left as f64)), crops(&g.tab.grows)],
        _ => Vec::new(),
    }
}

/// Hears a message of the chat; what is to become of it.
pub fn hear(host: &dyn ClientHost, flat: &str) -> Fate {
    if !lockable(host) || !HERE.load(Relaxed) {
        return Fate::Stays;
    }
    let line = plain(flat);
    let said = line.trim();
    let (now, game) = (host.millis(), Game(host));
    let mut g = garden();
    let g = &mut *g;
    if let Some(new) = g.thanks.hear(flat, now) {
        if let Some(name) = new && let Some(offer) = g.offers.remove(&name) {
            let cost = offer.cost(&DATA, &ui().prices);
            g.stats.served += 1;
            g.stats.coins += cost as i64;
            g.stats.brass += offer.brass;
            g.stats.xp += offer.xp;
        }
        return if on(host, "guest_short") { Fate::Goes } else { Fate::Stays };
    }
    if let Some(rare) = farm::rare(said) {
        match rare {
            Rare::Crop(name, n) => {
                g.hauls.add(Kind::Crops, &name, n, now);
                if name == "Burrowing Spores" {
                    alert(host, &mut g.told, false, "pop_spores", "", "", String::new());
                    alert(host, &mut g.told, true, "pop_spores", "", "Burrowing Spores", game.say("hql.farm.spores"));
                } else if on(host, "farm_rare_hide") {
                    return Fate::Goes;
                }
            }
            Rare::Fever(name, n) => {
                g.hauls.add(Kind::Fever, &name, n, now);
                if on(host, "farm_rare_hide") {
                    return Fate::Goes;
                }
            }
            Rare::Caught(seconds) => {
                g.fever = now + seconds * 1000;
                g.hauls.add(Kind::Fever, RUNS, 1, now);
            }
            Rare::Cured => g.fever = 0,
        }
        return Fate::Stays;
    }
    if let Some(name) = guests::arrives(said) {
        let tells = on(host, "pop_visitor") && on(host, "notifs_farming");
        if tells {
            ui().hud.announce("pop_visitor", name, game.say("hql.guest.came"), now);
        }
        return if tells { Fate::Goes } else { Fate::Stays };
    }
    match plots::said(said) {
        Some(Said::Came(n, at)) => {
            let ids: Vec<_> = at.iter().filter_map(|p| g.names.id(p)).collect();
            g.infested.extend(ids.iter().filter(|id| !g.infested.contains(id)).copied().collect::<Vec<_>>());
            if on(host, "pop_pest") && on(host, "notifs_farming") {
                ui().hud.announce("pop_pest", format!("{n} Pest{}", if n > 1 { "s" } else { "" }), format!("Plot {}", at.join(", ")), now);
                ring(host);
            }
        }
        Some(Said::None) => g.infested.clear(),
        Some(Said::Loot { item, n, .. }) => {
            g.hauls.add(Kind::Pests, RUNS, 1, now);
            g.hauls.add(Kind::Pests, &item, n, now);
            g.kills.push(now);
        }
        Some(Said::Rare(item, n)) => g.hauls.add(Kind::Pests, &item, n, now),
        Some(Said::Sprayed(plot, what)) => {
            if let Some(id) = g.names.id(&plot) {
                let lasts = plots::sprays(&g.held).unwrap_or(30 * 60_000) / 1000;
                g.sprays.insert(id, (what, hud::unix() + lasts));
            }
        }
        Some(Said::Washed) => g.sprays.clear(),
        None => {}
    }
    g.leaf.hear(said);
    let last = g.told.iter().find_map(|t| t.strip_prefix("contest ")?.parse().ok());
    if let Some(record) = g.jacob.hear(said, last) && on(host, "jacob_sum") {
        tell(&record);
    }
    Fate::Stays
}
/// Hears the action bar.
pub fn hear_bar(host: &dyn ClientHost, line: &str) {
    if HERE.load(Relaxed) && line.contains("Farming (") {
        garden().wisdom.hear(line, host.millis());
    }
}
/// `/hql greenhouse`, `/hql speed` and `/hql farm`; true when it was one of them.
pub fn order(host: &dyn ClientHost, command: &str) -> bool {
    let words: Vec<_> = command.trim().trim_start_matches('/').split_whitespace().collect();
    let ["hql", what @ ("greenhouse" | "speed" | "farm"), rest @ ..] = &words[..] else { return false };
    let game = Game(host);
    let say = |key: &str| tell(&format!("§7{}", game.say(key)));
    let mut g = garden();
    let g = &mut *g;
    let crop = g.crop;
    match (*what, rest) {
        ("greenhouse", ["clear" | "stop"]) => {
            (g.plan, g.house) = (None, None);
            g.cells.clear();
            say("hql.green.cleared");
        }
        ("greenhouse", ["turn"]) => g.plan = g.plan.as_ref().map(green::turned),
        ("greenhouse", ["flip"]) => g.plan = g.plan.as_ref().map(green::mirrored),
        ("greenhouse", rest) => {
            // Without a link, the one that was copied.
            let text = rest.first().map(|t| (*t).to_owned()).or_else(|| game.paste()).unwrap_or_default();
            match green::plan(&text) {
                Some(plan) => {
                    tell(&format!("§a{}", game.say("hql.green.laid")));
                    for (name, n) in green::takes(&plan) {
                        tell(&format!("§7{n}x §f{name}"));
                    }
                    g.plan = Some(plan);
                }
                None => say("hql.green.help"),
            }
        }
        ("speed", [n]) if n.parse::<u32>().is_ok() && crop.is_some() => {
            let (n, crop) = (n.parse().unwrap_or(0), crop.unwrap_or(0));
            g.known[crop].walks = n;
            tell(&format!("§e{}§7: §a{n}", CROPS[crop].name));
        }
        ("farm", ["start"]) if crop.is_some() && OWN.load(Relaxed) => {
            if let (Some(feet), Some(crop)) = (own_feet(host), crop) {
                g.known[crop].start = Some(crate::coords::block(feet));
                tell(&format!("§e{}§7: §a{}", CROPS[crop].name, game.say("hql.farm.start")));
            }
        }
        _ => say("hql.farm.help"),
    }
    true
}

/// The player presses the key that holds the view, or the one to the pests.
pub fn still(host: &mut dyn ClientHost) {
    if !HERE.load(Relaxed) {
        return;
    }
    let held = !STILL.fetch_xor(true, Relaxed);
    let line = Game(host).say(if held { "hql.farm.held" } else { "hql.farm.free" });
    let _ = host.show_action_bar(paint::styled(&line));
}
pub fn hunt(host: &mut dyn ClientHost) {
    let Some(feet) = own_feet(host).filter(|_| OWN.load(Relaxed)) else { return };
    let at = [feet[0], feet[2]];
    let g = garden();
    let others: Vec<_> = g.infested.iter().copied().filter(|id| plots::plot(at) != Some(*id)).collect();
    match plots::nearest(at, &others) {
        Some(id) => later().send.push(warp(&g.names, id)),
        None => {
            let line = Game(host).say("hql.pest.none");
            let _ = host.show_action_bar(paint::styled(&line));
        }
    }
}
fn warp(names: &Names, id: usize) -> String {
    format!("plottp {}", if id == 0 { "barn" } else { names.name(id) })
}
/// The mouse turns the player: held still, or slowed down.
pub fn turns(event: &mut mod_api::PlayerTurnEvent) {
    if STILL.load(Relaxed) {
        event.cancelled = true;
    } else if SLOW.load(Relaxed) {
        event.xo *= 0.35;
        event.yo *= 0.35;
    }
}
/// The attack key was pressed or is held: whether the crop ahead is not for the item in hand.
pub fn holds_back(host: &dyn ClientHost, press: bool) -> bool {
    if !OWN.load(Relaxed) {
        return false;
    }
    let id = held_id(host.local_held_stack(Hand::Main).as_ref());
    let sneaks = host.mapping_physical_down("key.sneak").ok().flatten() == Some(true);
    if id.contains("VACUUM") {
        if press && !sneaks {
            SUCKED.store(host.millis(), Relaxed);
        }
        return false;
    }
    let Some(CrosshairTarget::Block { pos, .. }) = host.crosshair_target() else { return false };
    let Some(state) = text_of(host, [pos.x, pos.y, pos.z]) else { return false };
    let Some(crop) = farm::grown(&state, night(host)) else { return false };
    let fits = match farm::tooled(&id, night(host)) {
        Some(own) => own == crop || [farm::SUNFLOWER, farm::MOONFLOWER].contains(&own) && [farm::SUNFLOWER, farm::MOONFLOWER].contains(&crop),
        None => farm::farms(&id) || ["SPRAYONATOR", "TRAP", "WAND", "ASPECT", "ROD"].iter().any(|t| id.contains(t)),
    };
    if fits || sneaks {
        return false;
    }
    let stops = on(host, "farm_wrong_stop");
    let mut g = garden();
    // A Greenhouse has all of them side by side.
    if plots::plot([f64::from(pos.x), f64::from(pos.z)]).is_some_and(|id| g.house == Some(id) || g.states.get(&id).is_some_and(|s| s.green)) {
        return false;
    }
    let now = host.millis();
    if (stops || on(host, "pop_wrong")) && now.saturating_sub(g.wrong) > 5000 {
        g.wrong = now;
        drop(g);
        if on(host, "pop_wrong") && on(host, "notifs_farming") {
            ui().hud.announce("pop_wrong", CROPS[crop].name.to_owned(), Game(host).say(if stops { "hql.farm.stopped" } else { "hql.farm.wrong" }), now);
        }
    }
    stops
}
/// The block at `at` changed: maybe a crop the player broke.
pub fn changed(host: &dyn ClientHost, at: Block, old: mod_api::BlockState, new: mod_api::BlockState) {
    if !HERE.load(Relaxed) || old == new {
        return;
    }
    let (Some(was), Some(is)) = (host.block_state_string(old), host.block_state_string(new)) else { return };
    let Some(crop) = farm::grown(&was, night(host)).filter(|_| farm::ripe(&was)) else { return };
    // One that is planted again at once is no longer ripe.
    if farm::grown(&is, false).is_some() && farm::ripe(&is) || host.mapping_physical_down("key.attack").ok().flatten() == Some(false) {
        return;
    }
    let Some(feet) = own_feet(host).filter(|f| far(at, *f) < 8.0) else { return };
    let Ok(mut g) = GARDEN.try_lock() else { return };
    let now = host.millis();
    if g.pace.broke(crop, [at[0], at[2]], now) {
        g.known[crop].last = Some(crate::coords::block(feet));
    }
}
/// A sound of the game: the drum of the Phantomleaf.
pub fn note(id: &str, pitch: f32, volume: f32) {
    if OWN.load(Relaxed) && id.ends_with("note_block.basedrum") && (0.605..0.625).contains(&pitch) {
        let mut drums = DRUMS.lock().unwrap_or_else(PoisonError::into_inner);
        if drums.len() < 20 {
            drums.push(volume);
        }
    }
}
/// Reads the body of a packet of particles: the way the vacuum shows, and the mushrooms that glow.
pub fn puffs(host: &dyn ClientHost, body: &[u8]) {
    let now = host.millis();
    let sucks = SUCKED.load(Relaxed) > 0 && now.saturating_sub(SUCKED.load(Relaxed)) < TRAIL;
    let glows = HERE.load(Relaxed) && !OWN.load(Relaxed) && on(host, "farm_glow");
    if !sucks && !glows {
        return;
    }
    let ids = *NUMBERS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(|| {
        ["angry_villager", "entity_effect"].map(|name| {
            let list = Identifier::parse("minecraft:particle_type").ok();
            list.zip(Identifier::parse(&format!("minecraft:{name}")).ok()).and_then(|(list, name)| host.registry_protocol_id(&list, &name)).unwrap_or(-1)
        })
    });
    if glows {
        let mut rest = body;
        let body = &mut rest;
        // Its colour comes before the place.
        if diana::varint(body) == Some(ids[1]) && diana::take::<6>(body).is_some() {
            let Some(at) = (|| Some([f64::from_be_bytes(diana::take(body)?), f64::from_be_bytes(diana::take(body)?), f64::from_be_bytes(diana::take(body)?)]))() else { return };
            let part = at.map(|n| (n.rem_euclid(1.0) * 10.0).round() as i32);
            if part == [5, 1, 5] && let Ok(mut g) = GARDEN.try_lock() {
                let at = at.map(|n| n.floor() as i32);
                g.glow.retain(|b| b.0 != at);
                g.glow.push((at, now + 1500));
            }
        }
        return;
    }
    let Some(puff) = diana::Puff::read(body, &[ids[0], -1, -1, -1, -1]).filter(|p| p.count == 1 && p.speed == 0.0) else { return };
    let (Ok(mut g), Some(feet)) = (GARDEN.try_lock(), own_feet(host)) else { return };
    let near = match g.trail.last() {
        Some(last) => diana::far(*last, puff.at) <= 3.0 && *last != puff.at,
        None => diana::far(feet, puff.at) < 5.0,
    };
    if !near || g.trail.len() > 200 {
        return;
    }
    g.trail.push(puff.at);
    if g.trail.len() >= 5 && let Some(end) = diana::rough(&g.trail) && on(host, "pest_guess") {
        g.guess = Some((end.map(|n| f64::from(n) + 0.5), now));
    }
}

/// Draws all of it in the world.
pub fn mark(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Ok(g) = GARDEN.try_lock() else { return };
    if !HERE.load(Relaxed) {
        return;
    }
    let (now, camera) = (host.millis(), event.view.camera);
    let look = host.camera().map(|t| etherwarp::look([t.yaw, t.pitch]));
    let mut lines = Vec::new();
    let sucks = g.held.contains("VACUUM") && on(host, "pest_lines");
    for (entity, rgb) in &g.seen {
        let Some([x, y, z]) = entity.position(host) else { continue };
        if on(host, "pest_marks") {
            lines.extend(edges([x - 0.5, y - 0.8, z - 0.5], [x + 0.5, y + 0.3, z + 0.5], *rgb, WorldDepth::Tested));
        }
        if sucks && let Some(look) = look {
            lines.push(tracer(camera, look, [x, y - 0.2, z], *rgb));
        }
    }
    for (at, _) in g.glow.iter().filter(|b| b.1 > now) {
        lines.extend(edges(at.map(f64::from), at.map(|n| f64::from(n) + 1.0), 0x55_FFFF, WorldDepth::Tested));
    }
    let feet = own_feet(host);
    if OWN.load(Relaxed) && on(host, "farm_borders") && let Some(id) = feet.and_then(|f| plots::plot([f[0], f[2]])) {
        let [x, z] = plots::corner(id);
        lines.extend(edges([x, 67.0, z], [x + plots::WIDE, 87.0, z + plots::WIDE], 0x55_FF55, WorldDepth::Tested));
    }
    if let Some((at, _)) = g.guess.filter(|s| now.saturating_sub(s.1) < GUESS) {
        lines.extend(edges(at.map(|n| n - 0.5), at.map(|n| n + 0.5), 0xFF_55FF, WorldDepth::Tested));
        lines.extend(look.map(|look| tracer(camera, look, at, 0xFF_55FF)));
    }
    let mut boxes = Vec::new();
    let mut box_of = |at: Block, rgb: u32, depth| {
        let (quads, edges) = etherwarp::marked(at, CUBE, rgb, 0x40, depth);
        boxes.extend(quads);
        lines.extend(edges);
    };
    g.cells.iter().for_each(|c| box_of(c.0, c.2, WorldDepth::Tested));
    if on(host, "green_leaf") && let [[x, z]] = g.leaf.places() {
        box_of([*x, 74, *z], 0x55_FF55, WorldDepth::Tested);
    }
    if OWN.load(Relaxed) && on(host, "farm_start") && let Some(crop) = g.crop && !g.pace.farming(now) {
        for (at, rgb) in [(g.known[crop].start, 0x55_FF55), (g.known[crop].last, 0xFF_FF55)] {
            if let Some(at) = at {
                box_of(at, rgb, WorldDepth::Tested);
            }
        }
    }
    let _ = event.draw.quads(&boxes);
    let _ = event.draw.lines(&lines);
}
/// Writes the names over the marks.
pub fn names(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let (Ok(g), Some(camera)) = (GARDEN.try_lock(), host.camera()) else { return };
    if !OWN.load(Relaxed) || !lockable(host) {
        return;
    }
    let (eye, screen, now): (Point, _, _) = (std::array::from_fn(|n| camera.position[n]), draw.size(), host.millis());
    let game = Game(host);
    let mut write = |label: &str, at: Point, rgb: u32| {
        if let Some([x, y]) = host.project(at).map(|at| paint::on_screen(at, screen)) {
            draw.text(label, [(x - draw.text_width(label) / 2.0).floor(), y.floor() - 4.0], 0xFF00_0000 | rgb, true);
        }
    };
    if on(host, "pest_plots") {
        let here = plots::plot([eye[0], eye[2]]);
        for id in g.infested.iter().filter(|id| Some(**id) != here) {
            let [x, z] = plots::centre(*id);
            write(&format!("Pests {}", g.names.name(*id)), [x, 80.0, z], 0xFF_5555);
        }
    }
    if let Some((at, _)) = g.guess.filter(|s| now.saturating_sub(s.1) < GUESS) {
        write(&format!("Pest ? {:.0}m", crate::souls::far(at, eye)), [at[0], at[1] + 1.2, at[2]], 0xFF_55FF);
    }
    for (at, name, rgb) in g.cells.iter().filter(|c| far(c.0, eye) < 7.0) {
        write(name, [f64::from(at[0]) + 0.5, 75.2, f64::from(at[2]) + 0.5], *rgb);
    }
    if on(host, "farm_start") && let Some(crop) = g.crop && !g.pace.farming(now) {
        for (at, key, rgb) in [(g.known[crop].start, "hql.farm.start", 0x55_FF55), (g.known[crop].last, "hql.farm.last", 0xFF_FF55)] {
            if let Some([x, y, z]) = at.map(|at| at.map(|n| f64::from(n) + 0.5)) {
                write(&format!("{} {:.0}m", game.say(key), crate::souls::far([x, y, z], eye)), [x, y + 1.0, z], rgb);
            }
        }
    }
}

/// What a press on something of ours does.
#[derive(Clone, Debug, PartialEq)]
enum Press {
    Go(usize),
    /// An icon to put on the plots clicked next; "" takes them away.
    Icon(String),
    Sign(Vec<(usize, String)>),
}
/// What was read of the open menu, and when.
#[derive(Default)]
struct Menu {
    looked: u64,
    title: String,
    tags: Vec<isles::Tag>,
    levels: Vec<(usize, String)>,
    frames: Vec<(usize, u32)>,
    panel: Option<(String, Vec<(String, String)>)>,
    /// The slots a click must not go to by mistake, the one that refuses, and whose offer it is.
    kept: Vec<usize>,
    refuses: Option<usize>,
    guest: String,
    icon: Option<String>,
    zones: Vec<(Rect, Press)>,
    stacks: HashMap<String, Option<ItemStack>>,
}
static MENU: LazyLock<Mutex<Menu>> = LazyLock::new(Mutex::default);
fn menu() -> MutexGuard<'static, Menu> {
    MENU.lock().unwrap_or_else(PoisonError::into_inner)
}
/// The number a level of a menu is.
pub fn numbered(title: &str, lines: &[String]) -> Option<String> {
    let name = plain(lines.first()?);
    if title == "Crop Upgrades" {
        return lines.iter().map(|l| plain(l)).find_map(|l| l.trim().strip_prefix("Current Tier: ").and_then(|t| t.split('/').next()).map(|t| t.trim().to_owned()));
    }
    let wanted = title == "Composter Upgrades" && green::UPGRADES.iter().any(|u| name.trim().starts_with(u)) || title == "Crop Milestones" && CROPS.iter().any(|c| name.trim().starts_with(c.name));
    let (_, level) = name.trim().rsplit_once(' ').filter(|_| wanted)?;
    level.parse::<u32>().ok().map(|n| n as usize).or_else(|| crate::essence::unroman(level)).map(|n| n.to_string())
}
/// The colours of the DNA Analyzer's columns, by their names.
fn strands(items: &[Option<Vec<String>>]) -> Option<[[u8; 4]; 9]> {
    let mut out = [[9; 4]; 9];
    for (column, rows) in out.iter_mut().enumerate() {
        for (row, cell) in rows.iter_mut().enumerate() {
            let name = items.get(9 + row * 9 + column)?.as_ref()?.first()?;
            *cell = ['c', 'e', '9', 'a'].iter().position(|c| name.contains(&format!("§{c}")))? as u8;
        }
    }
    Some(out)
}
/// Marks the slots of the open menu, whose panel is at `rect`.
pub fn slots(host: &dyn ClientHost, draw: &mut dyn DrawContext, title: &str, rect: Rect, ui: &crate::ui::Ui) {
    let mut m = menu();
    let m = &mut *m;
    m.zones.clear();
    let open = host.screen_menu().filter(|_| lockable(host));
    let (Some(open), Ok(mut g)) = (open, GARDEN.try_lock()) else { return };
    let (g, now, game) = (&mut *g, host.millis(), Game(host));
    if title != m.title {
        *m = Menu { title: title.to_owned(), stacks: std::mem::take(&mut m.stacks), ..Menu::default() };
    }
    // The player's own inventory has no title.
    if crate::own_menu(host).is_some() {
        if OWN.load(Relaxed) && on(host, "farm_map") {
            map(draw, m, g, &game, rect);
        }
        return;
    }
    let bazaar = title.starts_with("Bazaar") || title.contains('➜') || ["Order options", "How many do you want?", "Confirm Instant Buy"].contains(&title);
    if bazaar && on(host, "guest_bazaar") {
        let list = shopping(g, &ui.prices);
        if !list.is_empty() {
            crate::woods::draw_deals(draw, &list, &game.say("hql.guest.list"), rect);
        }
        return;
    }
    if now.saturating_sub(m.looked) >= OFTEN {
        m.looked = now.max(1);
        let stacks: Vec<_> = (0..54).map_while(|n| open.slot(host, n)).collect();
        let items: Vec<Option<Vec<String>>> = stacks.iter().map(|s| s.as_ref().map(|s| game.lines(s))).collect();
        look_in(host, m, g, title, &stacks, &items, ui);
    }
    let place = |n: usize| host.screen_slot(n).map(|[x, y]| [rect[0] + x, rect[1] + y]);
    for (n, rgb) in &m.frames {
        if let Some([x, y]) = place(*n) {
            for edge in [[x, y, 16.0, 1.0], [x, y + 15.0, 16.0, 1.0], [x, y + 1.0, 1.0, 14.0], [x + 15.0, y + 1.0, 1.0, 14.0]] {
                draw.fill(edge, 0xFF00_0000 | rgb);
            }
        }
    }
    if title == "Configure Plots" && on(host, "farm_plotmenu") {
        for (id, icon) in &g.icons {
            if let Some([x, y]) = place(plots::slot(*id)) && let Some(stack) = crate::buttons::stack(&mut m.stacks, &game, &DATA, icon) {
                draw.fill([x + 1.0, y + 1.0, 14.0, 14.0], 0xFF8B_8B8B);
                draw.gui_draw_item_with(stack, [x, y], None);
            }
        }
        palette(draw, m, &game, rect);
    }
    for (n, text) in &m.levels {
        if let Some([x, y]) = place(*n) {
            draw.text(text, [x + 17.0 - draw.text_width(text), y + 9.0], 0xFFFF_FFFF, true);
        }
    }
    crate::woods::draw_tags(draw, &m.tags, &place);
    if let Some((title, lines)) = &m.panel {
        crate::woods::draw_deals(draw, lines, title, rect);
    }
}
fn look_in(host: &dyn ClientHost, m: &mut Menu, g: &mut Garden, title: &str, stacks: &[Option<ItemStack>], items: &[Option<Vec<String>>], ui: &crate::ui::Ui) {
    let game = Game(host);
    let is = |key: &str| on(host, key);
    let own = OWN.load(Relaxed);
    (m.tags, m.levels, m.frames, m.kept, m.panel, m.refuses) = Default::default();
    let names: Vec<String> = items.iter().map(|i| i.as_ref().and_then(|l| l.first()).map(|n| plain(n).trim().to_owned()).unwrap_or_default()).collect();
    let each = || items.iter().enumerate().filter_map(|(n, l)| Some((n, l.as_ref()?)));
    if title == "Configure Plots" {
        for (n, lines) in each() {
            let Some(id) = plots::of_slot(n) else { continue };
            g.names.learn(n, &names[n]);
            let state = plots::state(lines);
            g.states.insert(id, state);
            if is("farm_plotmenu") && let Some(rgb) = state.rgb() {
                m.frames.push((n, rgb));
            }
        }
        return;
    }
    if is("farm_numbers") {
        m.levels = each().filter_map(|(n, l)| Some((n, numbered(title, l)?))).collect();
    }
    if title == "Composter Upgrades" {
        for (n, _) in each() {
            if let Some(which) = green::UPGRADES.iter().position(|u| names[n].starts_with(u)) {
                g.composter.levels[which] = names[n].rsplit(' ').next().and_then(|l| l.parse().ok().or_else(|| crate::essence::unroman(l).map(|n| n as u32))).unwrap_or(0);
            }
        }
    }
    if title.contains("Stereo Harmony") || title == "Farming Toolkit" {
        for (_, lines) in each() {
            plays(g, lines);
        }
    }
    if title == "DNA Analyzer" && is("green_dna") && let Some((a, b, left)) = strands(items).and_then(|s| green::dna(&s)) {
        m.tags = [a, b].map(|slot| isles::Tag { slot, text: left.to_string(), rgb: 0x55_FF55 }).into();
    }
    // The shops, and what an item brings for one of what it costs.
    let sold = |unit: &dyn Fn(&str) -> Option<f64>| {
        let all: Vec<_> = stacks.iter().zip(items).enumerate().filter_map(|(n, (s, l))| Some((n, l.clone()?, s.as_ref()?.count() as u32))).collect();
        isles::deal_lines(&isles::deals_by(&all, &DATA, &ui.prices, unit))
    };
    let offer = names.iter().position(|n| n == "Accept Offer").filter(|_| own);
    let (key, lines) = if title.starts_with("SkyMart") && is("farm_skymart") {
        ("hql.farm.brass", sold(&guests::brass))
    } else if title == "Anita" && offer.is_none() && is("anita_shop") {
        ("hql.jacob.medal", sold(&guests::medals))
    } else if title.contains("Pesthunter") && is("pest_shop") {
        ("hql.pest.each", sold(&guests::hunted))
    } else {
        ("", Vec::new())
    };
    if !lines.is_empty() {
        m.panel = Some((game.say(key), lines));
    }
    if title.contains("Your Contests") || title.contains("Farming Contest") {
        for (n, lines) in each() {
            let (medal, waits) = guests::medal(lines);
            if is("jacob_menu") && let Some(medal) = medal {
                m.frames.push((n, guests::MEDALS[medal].2));
            }
            if waits && is("anita_cape") && g.cape == Some(false) {
                m.kept.push(n);
                m.frames.push((n, 0xFF_5555));
            }
        }
    }
    let (Some(accept), Some(refuse)) = (offer, names.iter().position(|n| n == "Refuse Offer")) else { return };
    let Some(offer) = items[accept].as_ref().and_then(|l| guests::offer(l)) else { return };
    // The one the menu is of says how often it was served.
    let guest = each().find(|(_, l)| l.iter().any(|l| plain(l).contains("Offers Accepted"))).map(|(n, _)| names[n].clone());
    if let Some(guest) = guest {
        m.guest.clone_from(&guest);
        g.offers.insert(guest, offer.clone());
    }
    let dear = is("guest_block").then(|| crate::settings::PICKS[crate::settings::DEAR_AT].2[crate::settings::picked(host, crate::settings::DEAR_AT)]);
    m.refuses = Some(refuse);
    match guests::kept(&offer, &DATA, &ui.prices, is("guest_rare"), dear) {
        Some(Kept::Refusing) => m.kept.push(refuse),
        Some(Kept::Accepting) => m.kept.push(accept),
        None => {}
    }
    m.frames.extend(m.kept.iter().map(|n| (*n, 0xFF_5555)));
    if let Some(what) = offer.rare() && g.told.insert(format!("rare {}", m.guest)) && is("pop_rareguest") && is("notifs_farming") {
        // The window's lock is held here: told in the chat, where it stays.
        tell(&format!("§d§l{} §f{}§7: §d{what}", game.say("hql.guest.rare"), m.guest));
        ring(host);
    }
}
/// The map of the plots, beside the inventory.
fn map(draw: &mut dyn DrawContext, m: &mut Menu, g: &Garden, game: &Game<'_>, rect: Rect) {
    const CELL: f32 = 16.0;
    let wide = CELL * 5.0 + 4.0;
    let (left, top) = ((rect[0] - wide - 4.0).max(2.0), rect[1] + rect[3] - wide);
    if rect[0] < wide + 4.0 {
        return;
    }
    draw.fill([left, top, wide, wide], paint::ink(paint::EDGE));
    draw.fill([left + 1.0, top + 1.0, wide - 2.0, wide - 2.0], paint::ink(paint::FLOOR));
    for id in 0..PLOTS {
        let n = plots::slot(id);
        let (x, y) = (left + 2.0 + (n % 9 - 2) as f32 * CELL, top + 2.0 + (n / 9) as f32 * CELL);
        let infested = g.infested.contains(&id);
        let state = g.states.get(&id).copied().unwrap_or_default();
        let rgb = if infested { 0xC0_2020 } else if state.locked { 0x30_3030 } else if state.green { 0x2F_8F4F } else if id == 0 { 0x8A_5A2B } else { 0x3C_6E2E };
        draw.fill([x + 0.5, y + 0.5, CELL - 1.0, CELL - 1.0], 0xFF00_0000 | rgb);
        if let Some(stack) = g.icons.get(&id).and_then(|i| crate::buttons::stack(&mut m.stacks, game, &DATA, i)) {
            draw.gui_draw_item_with(stack, [x, y], None);
        } else {
            let name = if id == 0 { "B" } else { g.names.name(id) };
            let name: String = name.chars().take(3).collect();
            draw.text(&name, [x + (CELL - draw.text_width(&name)) / 2.0, y + 4.0], 0xFFFF_FFFF, true);
        }
        m.zones.push(([x, y, CELL, CELL], Press::Go(id)));
    }
}
/// The icons to choose from, beside the menu of the plots.
fn palette(draw: &mut dyn DrawContext, m: &mut Menu, game: &Game<'_>, rect: Rect) {
    let (left, top) = (rect[0] - 80.0, rect[1]);
    if left < 2.0 {
        return;
    }
    draw.fill([left, top, 76.0, 90.0], paint::ink(paint::EDGE));
    draw.fill([left + 1.0, top + 1.0, 74.0, 88.0], paint::ink(paint::FLOOR));
    draw.text(&game.say("hql.farm.icons"), [left + 4.0, top + 4.0], paint::ink(paint::ORANGE), true);
    for (n, icon) in ICONS.iter().enumerate() {
        let (x, y) = (left + 3.0 + (n % 4) as f32 * 18.0, top + 15.0 + (n / 4) as f32 * 18.0);
        let own = if *icon == "BARRIER" { "" } else { icon };
        if m.icon.as_deref() == Some(own) {
            draw.fill([x - 0.5, y - 0.5, 17.0, 17.0], paint::ink(paint::ORANGE));
        }
        if own.is_empty() {
            draw.text("§c✖", [x + 5.0, y + 4.0], 0xFFFF_5555, true);
        } else if let Some(stack) = crate::buttons::stack(&mut m.stacks, game, &DATA, icon) {
            draw.gui_draw_item_with(stack, [x, y], None);
        }
        m.zones.push(([x, y, 17.0, 17.0], Press::Icon(own.to_owned())));
    }
}
/// What a sign asks: the speed of the Rancher's Boots, or where the Squeaky Mousemat looks.
fn asks(lines: &[String; 4]) -> Option<bool> {
    if lines[2].starts_with("Set your") && lines[3].contains("speed cap") {
        return Some(true);
    }
    (lines[1].contains("Set Yaw") && lines[2].contains("Set Pitch")).then_some(false)
}
/// The crops' own values beside the sign that asks for them.
pub fn presets(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    if !on(host, "farm_presets") || !lockable(host) {
        return;
    }
    let Some(mod_api::EditorOverlayView::Sign { lines, .. }) = host.editor_overlay() else { return };
    let Some(speed) = asks(&lines) else { return };
    let known = garden().known;
    let mut m = menu();
    m.zones.clear();
    for (n, crop) in CROPS.iter().enumerate() {
        let rect = [6.0, 20.0 + n as f32 * 15.0, 130.0, 14.0];
        let (text, sign) = if speed {
            let n = if known[n].walks > 0 { known[n].walks } else { crop.speed };
            (n.to_string(), vec![(0, n.to_string())])
        } else {
            let [yaw, pitch] = crop.angle;
            (format!("{yaw} / {pitch}"), vec![(0, yaw.replace(',', ".")), (3, pitch.replace(',', "."))])
        };
        draw.fill(rect, paint::ink(paint::EDGE));
        draw.fill([rect[0] + 1.0, rect[1] + 1.0, rect[2] - 2.0, rect[3] - 2.0], paint::ink(paint::RAISED));
        draw.text(crop.name, [rect[0] + 4.0, rect[1] + 3.0], paint::WHITE, true);
        draw.text(&text, [rect[0] + rect[2] - 4.0 - draw.text_width(&text), rect[1] + 3.0], paint::ink(paint::ORANGE), true);
        m.zones.push((rect, Press::Sign(sign)));
    }
}
/// A press of the mouse: whether it was on something of ours.
pub fn press(host: &dyn ClientHost, mouse: [f32; 2]) -> bool {
    let mut m = menu();
    // What was drawn for a menu that is gone is no longer there.
    if m.zones.is_empty() || host.screen_menu().is_none() && host.editor_overlay().is_none() {
        return false;
    }
    let Some(what) = m.zones.iter().find(|z| paint::inside(z.0, mouse)).map(|z| z.1.clone()) else { return false };
    match what {
        Press::Go(id) => later().send.push(warp(&garden().names, id)),
        Press::Icon(icon) => m.icon = if m.icon.as_ref() == Some(&icon) { None } else { Some(icon) },
        Press::Sign(lines) => later().lines = lines,
    }
    true
}
/// A click on slot `n` of the menu: whether it is kept from the game.
pub fn blocks(host: &dyn ClientHost, n: usize) -> bool {
    let mut m = menu();
    if m.looked == 0 || host.screen_menu().is_none() {
        return false;
    }
    if m.title == "Configure Plots" && let (Some(icon), Some(id)) = (m.icon.clone(), plots::of_slot(n)) {
        let mut g = garden();
        if icon.is_empty() { g.icons.remove(&id) } else { g.icons.insert(id, icon) };
        return true;
    }
    if m.kept.contains(&n) && !host.modifiers().shift() {
        return true;
    }
    if m.refuses == Some(n) {
        let guest = std::mem::take(&mut m.guest);
        let mut g = garden();
        if g.offers.remove(&guest).is_some() {
            g.stats.refused += 1;
        }
        m.refuses = None;
    }
    false
}
/// What there is to add to an item's tooltip.
pub fn tip(host: &dyn ClientHost, prices: &Prices, stack: &ItemStack, lines: &[String]) -> Vec<String> {
    let Some(first) = lines.first() else { return Vec::new() };
    let (game, name) = (Game(host), plain(first));
    let say = |key: &str| game.say(key);
    let title = MENU.try_lock().map(|m| (m.title.clone(), m.kept.clone())).unwrap_or_default();
    let mut out = Vec::new();
    if title.0 == "Configure Plots" && on(host, "farm_plotprice") && plots::state(lines).locked {
        let cost: f64 = plots::costs(lines).iter().map(|(name, n)| crate::haul::price(&DATA, prices, name) * *n as f64).sum();
        if cost > 0.0 {
            out.extend([String::new(), format!("§e{}§7: §6{} Coins", say("hql.farm.price"), brief(cost))]);
        }
    }
    let kept = host.screen_menu().and_then(|menu| menu.hovered_slot(host)).is_some_and(|n| title.1.contains(&n));
    if on(host, "guest_offer") && let Some(offer) = guests::offer(lines) {
        out.extend(offer.tip(&DATA, prices, [&say("hql.guest.cost"), &say("hql.guest.each")]));
    }
    if kept {
        out.push(format!("§c{}", say("hql.guest.kept")));
    }
    if on(host, "jacob_menu") && lines.iter().any(|l| l.contains("(Top ")) && let Ok(g) = GARDEN.try_lock() {
        out.extend(guests::needs(lines, &|crop| g.known[crop].speed));
    }
    let tag = stack::tag(stack);
    let id = tag.and_then(|t| stack::text(t, "id")).unwrap_or_default();
    if on(host, "pest_baits") {
        out.extend(plots::bait_tip(&name, &say("hql.pest.draws")));
    }
    if on(host, "farm_tooltip") && let (Some(tag), Some(crop)) = (tag, farm::tooled(&id, false)) {
        let level = |what: &str| match stack::entry(tag, "enchantments") {
            Some(mod_api::Tag::Compound(all)) => stack::entry(all, what).and_then(stack::whole).unwrap_or(0),
            _ => 0,
        };
        let tier = GARDEN.try_lock().map(|g| g.known[crop].tier).unwrap_or(0);
        out.extend(farm::tool_tip(crop, lines, &level, tier, [&say("hql.farm.fortune"), &say("hql.farm.with")]));
    }
    out
}
