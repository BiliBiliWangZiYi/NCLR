//! Who stands in the rooms: starred mobs, the party, the mobs of the blood room, and the bosses of
//! floors 4 and 5. After NoammAddons' features of the same names; mobs are only marked in sight.
use crate::compat::ClientCompat as _;

use crate::cfg::{Cat, Feature, argb, color, feature, head, is, num, on, pick, slide, toggle};
use crate::clear::{SOUNDS, ring};
use crate::hud::{Element, element};
use crate::json::Json;
use crate::mapdraw::share;
use crate::mark::{Marks, Style};
use crate::pen::{HEIGHT, Pen, faded};
use crate::rooms::{Block, Kind, Point, State};
use crate::run::Class;
use crate::text::{cut, plain, short};
use crate::wire::{self, Body};
use crate::world::{Near, What, World, block_of, far, sees};
use mod_api::{ClientHost, ParticleKey};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

pub const FEATURES: &[Feature] = &[
    feature(
        Cat::Dungeon,
        "stars",
        "Star Mob Highlight",
        ["Outlines the starred mobs in sight.", "Entoure les mobs étoilés en vue."],
        &[
            toggle("stars.early", "Spawn Detection", true).tip(
                "Highlights mobs the moment they spawn on a known starred spot. One without a star stays highlighted until its name loads.",
                "Marque les mobs dès qu'ils apparaissent à un endroit connu. Un mob sans étoile reste marqué jusqu'à ce que son nom se charge.",
            ),
            toggle("stars.bats", "Highlight Bats", true),
            head("General Colors"),
            color("stars.color", "Star Mob Color", 0xFFFF_FF00, false),
            color("stars.fel", "Fel Color", 0xFFFF_AFAF, false),
            color("stars.bat", "Bat Color", 0xFF00_FF00, false).on("stars.bats"),
        ],
    ),
    feature(
        Cat::Dungeon,
        "mates",
        "Teammate Highlight",
        ["Outlines your party in the colour of their class.", "Entoure votre équipe de la couleur de sa classe."],
        &[toggle("mates.glow", "Highlight Teammates", true), toggle("mates.name", "Show Teammate Name", true)],
    ),
    feature(
        Cat::Dungeon,
        "camp",
        "Blood Camp",
        ["Shows where and when the mobs of the blood room spawn.", "Montre où et quand apparaissent les mobs de la salle du sang."],
        &[
            head("Blood Camp Helper"),
            toggle("camp.help", "Blood Camp Helper", true),
            slide("camp.places", "Decimal Places", 1.0, 0.0, 2.0, 1.0, "").on("camp.help"),
            color("camp.timer", "Timer Color", 0xFFFF_FFFF, false).on("camp.help"),
            color("camp.box", "Box Color", 0xFFFF_00FF, false).on("camp.help"),
            color("camp.line", "Line Color", 0xFF00_FFFF, false).on("camp.help"),
            head("Alerts"),
            toggle("camp.move", "Move Timer", true).tip("Counts down to when the first blood mobs can be killed.", "Compte à rebours avant de pouvoir tuer les premiers mobs du sang."),
            toggle("camp.title", "Kill Title", true).tip("A title when the blood mobs are ready to be killed. Not always exact.", "Un titre quand les mobs du sang peuvent être tués. Pas toujours exact."),
            toggle("camp.mage", "Mage Only", false).tip("Only shows the timer and the title when you play Mage.", "Ne montre le minuteur et le titre que si vous jouez Mage."),
        ],
    ),
    feature(
        Cat::Dungeon,
        "breaker",
        "Breaker Helper",
        ["Another sound for the blocks your Dungeon Breaker breaks.", "Un autre son pour les blocs que casse votre Dungeon Breaker."],
        &[
            pick("breaker.sound", "Sound", 5, &SOUNDS),
            slide("breaker.volume", "Volume", 1.0, 0.0, 2.0, 0.1, ""),
            slide("breaker.pitch", "Pitch", 1.0, 0.0, 2.0, 0.1, ""),
        ],
    ),
    feature(
        Cat::Dungeon,
        "livid",
        "Livid Solver",
        ["Marks the right Livid of floor 5.", "Marque le vrai Livid de l'étage 5."],
        &[
            toggle("livid.health", "Show HP", true),
            toggle("livid.line", "Tracer", true),
            toggle("livid.hide", "Hide Wrong", true),
            toggle("livid.timer", "Invulnerability Timer", true),
            toggle("livid.title", "Ice Spray Title", true).on("livid.timer"),
            toggle("livid.ring", "Ice Spray Sound", true).on("livid.timer"),
            head("Colors"),
            color("livid.color", "Highlight Color", 0xFF63_B0D9, false),
            color("livid.line_color", "Tracer Color", 0xFF63_B0D9, false).on("livid.line"),
        ],
    ),
    feature(
        Cat::Dungeon,
        "bear",
        "F4 Features",
        ["When the Spirit Bear spawns, and what matters of Thorn's fight.", "Quand le Spirit Bear apparaît, et ce qui compte dans le combat de Thorn."],
        &[
            toggle("bear.thorn", "Highlight Thorn", true),
            toggle("bear.bow", "Highlight Spirit Bow", true),
            toggle("bear.bear", "Highlight Spirit Bear", true),
            toggle("bear.hud", "Spirit Bear HUD", true).tip("The mobs left before the Spirit Bear, then the time before it spawns.", "Les mobs restants avant le Spirit Bear, puis le temps avant qu'il apparaisse."),
            head("Colors"),
            color("bear.thorn_color", "Thorn Color", 0xFFFF_0000, false),
            color("bear.bear_color", "Bear Color", 0xFFFF_00FF, false),
            color("bear.bow_color", "Bow Color", 0xFF00_FFFF, false),
        ],
    ),
    feature(
        Cat::Dungeon,
        "beam",
        "Mage Beam",
        ["Draws the beam of mages as a clean line.", "Dessine le rayon des mages en une ligne nette."],
        &[
            color("beam.color", "Primary Color", 0xFFFF_FFFF, false),
            slide("beam.width", "Line Width", 2.0, 1.0, 6.0, 1.0, "px"),
            slide("beam.time", "Duration", 40.0, 5.0, 100.0, 1.0, " ticks"),
            toggle("beam.none", "Cancel Mage Beam", false).tip("Shows neither the particles nor the line.", "Ne montre ni les particules, ni la ligne."),
            toggle("beam.fade", "Fade", true),
            toggle("beam.sheep", "Hide Sheep", true),
            toggle("beam.rainbow", "Rainbow", true),
        ],
    ),
];
pub const HUDS: &[Element] = &[
    element("camp", "BloodCamp-MoveTimer", [480.0, 300.0], || on("camp") && is("camp.move"), move_hud).centred(),
    element("livid", "Livid Invulnerability Timer", [480.0, 320.0], || on("livid") && is("livid.timer"), livid_hud).centred(),
    element("bear", "Spirit Bear", [480.0, 340.0], || on("bear") && is("bear.hud"), bear_hud).centred(),
];

/// The mobs that spawn together, so many at once.
struct Pack {
    count: u32,
    spots: Vec<Block>,
}
static SPAWNS: LazyLock<HashMap<String, Vec<Pack>>> = LazyLock::new(|| {
    let text = include_str!("../assets/dungeon/data/mob_spawns.jsonc");
    let text: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
    let Some(Json::Map(rooms)) = Json::parse(&text) else { return HashMap::new() };
    let spot = |said: &Json| {
        let mut n = said.text()?.split(',').map(|n| n.trim().parse::<i32>().ok());
        Some([n.next()??, n.next()??, n.next()??])
    };
    let pack = |json: &Json| Pack { count: json.get("count").and_then(Json::number).unwrap_or(1.0) as u32, spots: json.get("spots").map(Json::items).unwrap_or_default().iter().filter_map(spot).collect() };
    rooms.into_iter().map(|(name, packs)| (name, packs.items().iter().map(pack).collect())).collect()
});
struct Own {
    count: usize,
    spots: Vec<Block>,
    mobs: HashSet<u32>,
}

/// A mob of the blood room on its way.
#[derive(Debug)]
struct Blood {
    from: Point,
    since: u64,
    first: bool,
    now: Point,
    to: Option<Point>,
}
impl Blood {
    fn left(&self, beat: u64) -> i64 {
        i64::from(38 + if self.first { 40 } else { 0 }) - (beat as i64 - self.since as i64)
    }
}
struct Beam {
    points: Vec<Point>,
    since: u64,
    last: u64,
}
#[derive(Default)]
pub struct Foes {
    stars: HashSet<u32>,
    /// Marked for where they spawned, their name not seen yet.
    early: HashSet<u32>,
    plain: HashSet<u32>,
    /// Name tags already looked at, and mobs already placed.
    read: HashSet<u32>,
    placed: HashSet<u32>,
    bats: HashMap<u32, bool>,
    packs: HashMap<usize, Vec<Own>>,
    /// Where everything that came was last, for the blood room.
    track: HashMap<u32, Point>,
    watcher: Option<u32>,
    heads: HashSet<u32>,
    blood: HashMap<u32, Blood>,
    later: bool,
    kill: Option<u64>,
    livid: Option<Near>,
    livid_until: Option<u64>,
    bows: HashMap<u32, bool>,
    bear: Option<u64>,
    lamps: i32,
    beams: Vec<Beam>,
}

const FAKE: [&str; 10] = ["Duncan", "Balcony", "Wizard", "Pit", "Waterfall", "Atlas", "Chambers", "Layers", "Perch", "Golden Oasis"];
const HUMANS: [&str; 4] = ["Shadow Assassin", "Lost Adventurer", "Diamond Guy", "King Midas"];
const THINGS: [&str; 12] = ["armor_stand", "experience_orb", "bat", "arrow", "spectral_arrow", "wither", "wither_skull", "falling_block", "item_frame", "small_fireball", "fireball", "snowball"];
const WATCHERS: [&str; 9] = [
    "5662b6fb4b8b586dc4cdf803b0444d9b41d245cdf668dab38fa6c064afe8e461", "2739d7f4e66a7db2ea6cd414e4c4ba41df7a92455c9fc42caab014665c367ad5", "bf6e1e7ed36586c2d98057002bc1adc981e2889f7bd7b5b3852bc55cc7802204",
    "4cec40008e1c31c1984f4d650abb3410f2037119fd624afc953563b73515a077", "b37dd18b5983a767e556dc64424af4b9abdb75d4c9e8b097818afbc431bf0e09", "f5f0d78fe38d1d7f75f08cdcf2a1855d6da0337e114a3c63e3bf3c618bc732b0",
    "51967db5e3199916252021903cf4e9952ef7cec220faaca1ba79bafe5938bd80", "9fd61e8055f6ee97ab5b6196a8d7ec98078ac37e00376157b6b520eaaa2f93af", "e5c1dc47a04ce57001a8b726f018cdef40b7ea9d7bd6d835ca495a0ef169f893",
];
const BLOODY: [&str; 23] = [
    "5a79860aca799407c0faa10b1bbcf42998fad4ebcf31d7a214180826b4ac94e1", "4774871190c878c9a2c4496c1e10257c6c4ea13807d72c15d7ac6ab3a7a9a8dc", "f4624a9a8c69ca204504abb043d47456cd9b09749a36357462303f276a229d4",
    "c919e5b8d56f062a21d224de14af771e2f55d09b59e7b099d09daa57540b79cf", "a89f6303af85877610912dc04b8b1e89724752f0a7eea05ab6547e228179c06f", "67237eddaebdbbdaacfa912885560ccdc65da93b4c3d513532868ec23bb5b448",
    "ff184c19e725623d32828a0a4e741e86f135ac63dbc828ff3c8468338f3683b", "5cccd53f5191c29a9dc8f0170fbdc4e59e66476aae33de27b468f1de1b7cf3b2", "b5ba76e02cab72fa7d8ac54ceec849976ab0b00a01068d68c266766bf70c3997",
    "aa23c8cde2943c84249de8351bc3540be5f8afaaba8b2cb032fc5acad78a269b", "9171f35b8f508142bd8c65417d0f324153ab9147739ee4d10dea733cc80eaa20", "7d12b2ade413a6cd7cca3c95e961ba9f0ae7165fa41fc7b5d5f094a01240c609",
    "96c3e31cfc66733275c42fcfb5d9a44342d643b55cd14c9c77d273a2352", "8421ba5b8e3573ef97beb5b40e15d15b20f30631c4c5330c3deda3047df0e92", "ad22772f769045fdc5be819ad68b01a97ac04c60886d2ca7afee39b282f7a383",
    "ad67f97d7f821729beb34a82c3f13592b40439fe5248e72576fde7aa180bf77", "fb3973a752b24a2f3abb003427f6dbe6ca3a61db0a1bcf351c6eab27ec27e50", "12716ecbf5b8da00b05f316ec6af61e8bd02805b21eb8e440151468dc656549c",
    "3260325171a7ba8460830c0eea515c757a665e5b16a14207ba1a3182752bee87", "62d8fd3aa5617b1dac0aae9c81f6dd70ad93a59942f460d27e4d55a5cb8918e8", "56fc854bb84cf4b7697297973e02b79bc10698460b51a639c60e5e417734e11",
    "7de7bbbdf22bfe17980d4e20687e386f11d59ee1db6f8b4762391b79a5ac532d", "c1007c5b7114abec734206d4fc613da4f3a0e99f71ff949cedadc99079135a0b",
];
/// How long the Watcher takes to let the first mobs move, by floor.
const MOVES: [u64; 8] = [480, 580, 500, 500, 500, 470, 470, 420];
const LIVIDS: [(&str, &str); 9] = [
    ("green_wool", "Frog Livid"), ("purple_wool", "Purple Livid"), ("gray_wool", "Doctor Livid"), ("blue_wool", "Scream Livid"), ("lime_wool", "Smile Livid"), ("red_wool", "Hockey Livid"), ("magenta_wool", "Crossed Livid"),
    ("yellow_wool", "Arcade Livid"), ("white_wool", "Vendetta Livid"),
];
const LIVID_TICKS: u64 = 340;
const LAST_LAMP: Block = [7, 77, 34];
const LAMPS: [[i32; 2]; 25] = [
    [-3, 33], [-9, 31], [-16, 26], [-20, 20], [-23, 13], [-24, 6], [-24, 0], [-22, -7], [-18, -13], [-12, -19], [-5, -22], [1, -24], [8, -24], [14, -23], [21, -19], [27, -14], [31, -8], [33, -1], [34, 5], [33, 12], [31, 19], [27, 25], [20, 30],
    [14, 33], [7, 34],
];
const MASTER_LAMPS: [[i32; 2]; 30] = [
    [-2, 33], [-7, 32], [-13, 28], [-17, 24], [-21, 18], [-23, 13], [-24, 7], [-24, 2], [-23, -4], [-21, -9], [-17, -14], [-12, -19], [-6, -22], [-1, -23], [5, -24], [10, -24], [16, -22], [21, -19], [27, -15], [30, -10], [32, -5], [34, 1],
    [34, 7], [33, 12], [31, 18], [28, 23], [23, 28], [18, 31], [12, 33], [7, 34],
];
fn lamps(master: bool) -> &'static [[i32; 2]] {
    if master { &MASTER_LAMPS } else { &LAMPS }
}

fn alerted(w: &World) -> bool {
    !is("camp.mage") || w.run.class() == Class::Mage
}
fn move_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let left = match w.all.foes.kill.filter(|at| w.clearing() && *at > w.beat && alerted(w)) {
        Some(at) => at - w.beat,
        None => sample.then_some(420)?,
    };
    Some(pen.centred(&[format!("§c{}", cut(left as f64 / 20.0, 2))]))
}
fn livid_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let left = match w.all.foes.livid_until.filter(|at| *at > w.beat) {
        Some(at) => at - w.beat,
        None => sample.then_some(LIVID_TICKS / 2)?,
    };
    Some(pen.centred(&[format!("§5Livid Invulnerability: {}{}", share((LIVID_TICKS - left) as f64, LIVID_TICKS as f64, false), cut(left as f64 / 20.0, 1))]))
}
fn bear_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let text = if w.dungeon && w.boss && w.floor == 4 && !w.run.ended {
        match w.all.foes.bear.filter(|at| *at > w.beat) {
            Some(at) => cut((at - w.beat) as f64 / 20.0, 2),
            None => format!("{}/{}", w.all.foes.lamps, lamps(w.master).len()),
        }
    } else {
        sample.then(|| cut(4.25, 2))?
    };
    pen.middle(&text, [0.0; 2], 0xFFFF_00FF, 1.0);
    Some([pen.width(&text), HEIGHT])
}

pub fn hear(w: &mut World, host: &dyn ClientHost, what: &What) {
    match what {
        What::Left => {
            w.all.foes = Foes::default();
            MAGES.store(false, Relaxed);
        }
        What::Tick => {
            MAGES.store(w.dungeon && on("beam"), Relaxed);
            BREAKS.store(w.dungeon && on("breaker") && w.held == "DUNGEONBREAKER", Relaxed);
            if BROKEN.swap(0, Relaxed) > 0 {
                ring(&mut w.out, ["breaker.sound", "breaker.volume", "breaker.pitch"]);
            }
            if !w.dungeon {
                return;
            }
            if on("mates") && is("mates.name") {
        let ids: Vec<u32> = w.run.others().filter_map(|m| m.entity).map(|e| e.id()).collect();
        w.nameless.extend(ids);
    }
    if on("mates") && is("mates.glow") {
                let found: Vec<_> = w.run.team.iter().filter_map(|m| Some((m.entity?.id(), m.class.argb()))).collect();
                found.into_iter().for_each(|(id, argb)| w.shine(id, argb));
            }
            if on("stars") && !w.boss {
                stars(w, host);
            }
            if w.boss && w.floor == 5 && on("livid") {
                livid(w, host);
            }
            if w.boss && w.floor == 4 && on("bear") {
                thorn(w, host);
            }
            if on("beam") {
                beams(w);
                sheep(w);
            }
        }
        What::Beat => {
            let foes = &mut w.all.foes;
            if foes.kill == Some(w.beat) {
                foes.kill = None;
                if on("camp") && is("camp.title") && alerted(w) {
                    w.out.title("&c&lKill Mobs", "", 2.0);
                }
            }
            if w.all.foes.livid_until == Some(w.beat) {
                w.all.foes.livid_until = None;
                if on("livid") && is("livid.timer") {
                    if is("livid.title") {
                        w.out.title("&bIce Spray Livid!", "", 2.0);
                    }
                    if is("livid.ring") {
                        w.out.sound("minecraft:block.note_block.pling", 0.25, 1.0);
                    }
                }
            }
        }
        What::BloodOpen => w.all.foes.kill = Some(w.beat + MOVES[usize::from(w.floor).min(7)]),
        What::Said(_, said) if w.dungeon => match said.as_str() {
            "[BOSS] The Watcher: Let's see how you can handle this." => w.all.foes.later = true,
            "[BOSS] Livid: Welcome, you've arrived right on time. I am Livid, the Master of Shadows." => w.all.foes.livid_until = Some(w.beat + LIVID_TICKS),
            _ => {}
        },
        What::Block { at, old, new } if w.boss && w.floor == 4 && at[1] == 77 && lamps(w.master).contains(&[at[0], at[2]]) => {
            let foes = &mut w.all.foes;
            let lit = match (*old, *new) {
                ("coal_block", "sea_lantern") => true,
                ("sea_lantern", "coal_block") => false,
                _ => return,
            };
            foes.lamps = (foes.lamps + if lit { 1 } else { -1 }).clamp(0, lamps(w.master).len() as i32);
            if *at == LAST_LAMP {
                foes.bear = lit.then_some(w.beat + 68);
            }
        }
        _ => {}
    }
}
fn stars(w: &mut World, host: &dyn ClientHost) {
    let mut foes = std::mem::take(&mut w.all.foes);
    // The rooms whose turn is known have their spawns placed.
    if is("stars.early") {
        for (n, room) in w.grid.rooms.iter().enumerate() {
            if room.corner.is_some() && !foes.packs.contains_key(&n) {
                let packs = SPAWNS.get(&room.data.name).map(Vec::as_slice).unwrap_or_default();
                let own = |p: &Pack| Own { count: p.count as usize, spots: p.spots.iter().filter_map(|at| room.real(*at)).collect(), mobs: HashSet::new() };
                foes.packs.insert(n, packs.iter().map(own).collect());
            }
        }
    }
    for near in &w.near {
        match near.kind {
            "armor_stand" if near.name.ends_with('❤') && !foes.read.contains(&near.id) => {
                foes.read.insert(near.id);
                // The heads a Withermancer throws take the two numbers before its name.
                let id = near.id.wrapping_sub(if plain(&near.name).to_uppercase().contains("WITHERMANCER") { 3 } else { 1 });
                let mob = w.near.iter().find(|n| n.id == id && n.kind != "armor_stand");
                if !near.name.contains('✯') {
                    if mob.is_some() {
                        foes.plain.insert(id);
                        foes.early.remove(&id);
                    }
                } else if mob.is_some() && !foes.stars.contains(&id) {
                    foes.early.remove(&id);
                    foes.stars.insert(id);
                } else {
                    let [x, y, z] = near.at;
                    let under = |n: &&Near| (n.at[0] - x).abs() < 0.8 && (n.at[2] - z).abs() < 0.8 && n.at[1] < y + 0.9 && n.at[1] > y - 3.0;
                    let fits = |n: &&Near| !THINGS.contains(&n.kind) && !foes.stars.contains(&n.id) && (n.kind != "player" || w.run.mate(&n.name).is_none() && n.name != w.own);
                    let found = w.near.iter().filter(under).find(fits).map(|n| n.id);
                    foes.stars.extend(found);
                }
            }
            "player" if HUMANS.contains(&near.name.as_str()) && !foes.stars.contains(&near.id) => {
                let room = w.grid.at(near.at).map(|n| w.grid.rooms[n].data.name.as_str());
                if room.is_some_and(|r| !FAKE.contains(&r) && !(r == "Stairs" && near.at[1] > 80.0)) {
                    foes.stars.insert(near.id);
                }
            }
            "bat" if is("stars.bats") => {
                let marked = *foes.bats.entry(near.id).or_insert_with(|| host.client_living_snapshot(near.entity).and_then(|s| s.max_health).is_some_and(|h| [100.0, 200.0, 400.0, 800.0].contains(&h)));
                if marked {
                    w.glow.push((near.id, argb("stars.bat")));
                }
            }
            kind if is("stars.early") && !THINGS.contains(&kind) && !foes.placed.contains(&near.id) => {
                foes.placed.insert(near.id);
                let human = kind == "player" && (w.run.mate(&near.name).is_some() || near.name == w.own || near.name == "Decoy ");
                let Some(room) = w.grid.at(near.at).filter(|_| !human && !foes.plain.contains(&near.id)) else { continue };
                if matches!(w.grid.state(&w.grid.rooms[room]), State::Green | State::Cleared) || w.grid.rooms[room].data.kind == Kind::Blood {
                    continue;
                }
                let at = block_of(near.at);
                let away = |b: &Block| (0..3).map(|n| (b[n] - at[n]).pow(2)).sum::<i32>();
                let packs = foes.packs.get_mut(&room).map(Vec::as_mut_slice).unwrap_or_default();
                let closest = packs.iter_mut().filter_map(|p| Some((p.spots.iter().map(away).min()?, p))).min_by_key(|p| p.0);
                if let Some((away, pack)) = closest && away <= 2 && pack.mobs.len() < pack.count && host.client_living_snapshot(near.entity).is_some() {
                    pack.mobs.insert(near.id);
                    foes.early.insert(near.id);
                }
            }
            _ => {}
        }
        if foes.stars.contains(&near.id) || foes.early.contains(&near.id) {
            w.glow.push((near.id, argb(if near.kind == "enderman" { "stars.fel" } else { "stars.color" })));
        }
    }
    w.all.foes = foes;
}
fn livid(w: &mut World, host: &dyn ClientHost) {
    use crate::rooms::Blocks;
    let wool = crate::world::Ground::of(host).and_then(|g| g.name([5, 108, 40]));
    if let Some((_, name)) = wool.and_then(|wool| LIVIDS.iter().find(|l| l.0 == wool)) {
        w.all.foes.livid = w.near.iter().find(|n| n.kind == "player" && n.name == *name).cloned();
    }
    let Some(own) = w.all.foes.livid.as_ref().map(|l| l.id) else { return };
    w.shine(own, argb("livid.color"));
    if is("livid.hide") {
        let others: Vec<u32> = w.near.iter().filter(|n| n.id != own && match n.kind { "player" => n.name.ends_with("Livid"), "armor_stand" => ["Livid", "BOSS"].iter().any(|b| n.name.contains(b)), _ => false }).map(|n| n.id).collect();
        w.hidden.extend(others);
    }
}
fn thorn(w: &mut World, host: &dyn ClientHost) {
    let mut bows = std::mem::take(&mut w.all.foes.bows);
    for near in &w.near {
        let tint = match near.kind {
            "ghast" if is("bear.thorn") => "bear.thorn_color",
            "player" if is("bear.bear") && near.name.to_lowercase().starts_with("spirit bear") => "bear.bear_color",
            "armor_stand" if is("bear.bow") => {
                let held = || host.client_living_snapshot(near.entity).and_then(|s| s.equipment).and_then(|e| e.into_iter().next().flatten());
                if !*bows.entry(near.id).or_insert_with(|| held().is_some_and(|s| crate::item::plain_id(host, &s) == "bow")) {
                    continue;
                }
                "bear.bow_color"
            }
            _ => continue,
        };
        w.glow.push((near.id, argb(tint)));
    }
    w.all.foes.bows = bows;
}

pub fn read(w: &mut World, _: &dyn ClientHost, name: &str, body: &[u8]) {
    if w.boss || !on("camp") || !is("camp.help") || w.run.cleared.is_some() {
        return;
    }
    let foes = &mut w.all.foes;
    match name {
        "add_entity" => {
            if let Some((id, _, at)) = wire::comes(body) {
                foes.track.insert(id, at);
            }
        }
        "remove_entities" => {
            for id in wire::goes(body) {
                foes.track.remove(&id);
                foes.heads.remove(&id);
                foes.blood.remove(&id);
                if foes.watcher == Some(id) {
                    foes.watcher = None;
                }
            }
        }
        "set_equipment" if body.len() > 100 => {
            let (Some(id), Some(skin)) = (Body(body).id(), wire::skin(body)) else { return };
            if WATCHERS.contains(&skin.as_str()) {
                foes.watcher.get_or_insert(id);
            } else if BLOODY.contains(&skin.as_str()) {
                foes.heads.insert(id);
            }
        }
        "entity_position_sync" => {
            let mut body = Body(body);
            if let (Some(id), Some(at)) = (body.id(), body.point()) {
                foes.track.insert(id, at);
            }
        }
        "move_entity_pos" | "move_entity_pos_rot" => {
            let mut body = Body(body);
            let (Some(id), Some([a, b, c, d, e, f])) = (body.id(), body.take::<6>()) else { return };
            let by = [[a, b], [c, d], [e, f]].map(|n| f64::from(i16::from_be_bytes(n)) / 4096.0);
            let Some(at) = foes.track.get_mut(&id) else { return };
            let old = *at;
            *at = std::array::from_fn(|n| old[n] + by[n]);
            let now = *at;
            if by[0] == 0.0 && by[2] == 0.0 || !foes.heads.contains(&id) || !foes.watcher.and_then(|w| foes.track.get(&w)).is_some_and(|w| far(*w, now) <= 20.0) {
                return;
            }
            let mob = foes.blood.entry(id).or_insert(Blood { from: old, since: w.beat, first: !foes.later, now, to: None });
            mob.now = now;
            // It goes straight on, so far.
            let way: Point = std::array::from_fn(|n| now[n] - mob.from[n]);
            let long = far(way, [0.0; 3]);
            if long > 0.0 {
                let goes = if mob.first { 16.1 } else { 11.9 };
                mob.to = Some(std::array::from_fn(|n| mob.from[n] + way[n] / long * goes));
            }
        }
        _ => {}
    }
}

/// Whether the particles of fireworks are a mage's; whether a breaker is held, and what it broke.
static MAGES: AtomicBool = AtomicBool::new(false);
static BREAKS: AtomicBool = AtomicBool::new(false);
static BROKEN: AtomicU64 = AtomicU64::new(0);
static PUFFS: Mutex<Vec<Point>> = Mutex::new(Vec::new());
pub static FIREWORK: OnceLock<ParticleKey> = OnceLock::new();
/// A particle comes: whether it is not to be drawn.
pub fn puffs(kind: ParticleKey, at: Point) -> bool {
    if !MAGES.load(Relaxed) || FIREWORK.get() != Some(&kind) {
        return false;
    }
    let mut puffs = PUFFS.lock().unwrap_or_else(PoisonError::into_inner);
    if puffs.len() < 1024 {
        puffs.push(at);
    }
    true
}
/// A sound of the game's: whether ours takes its place.
pub fn breaks(sound: &str) -> bool {
    let breaks = BREAKS.load(Relaxed) && sound.trim_start_matches("minecraft:").starts_with("block.") && sound.ends_with(".break");
    if breaks {
        BROKEN.fetch_add(1, Relaxed);
    }
    breaks
}
fn beams(w: &mut World) {
    let time = num("beam.time") as u64;
    let beams = &mut w.all.foes.beams;
    beams.retain(|b| w.beat < b.since + time);
    let none = is("beam.none");
    for at in std::mem::take(&mut *PUFFS.lock().unwrap_or_else(PoisonError::into_inner)) {
        // Hypixel sends the same beam twice.
        if none || beams.iter().any(|b| b.points.contains(&at)) {
            continue;
        }
        if let Some(last) = beams.last_mut().filter(|b| w.beat.saturating_sub(b.last) <= 1 && goes_on(&b.points, at)) {
            last.points.push(at);
            last.last = w.beat;
        } else if beams.len() < 64 {
            beams.push(Beam { points: vec![at], since: w.beat, last: w.beat });
        }
    }
}
fn goes_on(points: &[Point], at: Point) -> bool {
    let [first, .., last] = points else { return true };
    let way = |a: Point, b: Point| -> Point {
        let long = far(a, b).max(1e-9);
        std::array::from_fn(|n| (b[n] - a[n]) / long)
    };
    let (a, b) = (way(*first, *last), way(*last, at));
    far(*last, at) < 0.5 && (0..3).map(|n| a[n] * b[n]).sum::<f64>().abs() > 0.99
}

/// `argb` with its colours the other way round.
fn inverse(argb: u32) -> u32 {
    argb ^ 0xFF_FFFF
}
pub fn mark(w: &World, host: &dyn ClientHost, marks: &mut Marks) {
    if !w.dungeon {
        return;
    }
    let foes = &w.all.foes;
    if on("mates") && is("mates.name") {
        for mate in w.run.others() {
            let Some([x, y, z]) = mate.entity.and_then(|e| e.position_at(host, marks.partial)) else { continue };
            let away = far([x, y, z], w.feet);
            let at = [x, y + 1.8 + 0.7 + away * 0.015, z];
            marks.text(&format!("{}[{}] {}", mate.class.code(), &mate.class.name()[..1], mate.name), at, (away * 0.12).max(1.0) as f32);
        }
    }
    if on("camp") && is("camp.help") && !w.boss {
        let late = |left: i64| f64::from(w.ping) > (left as f64 + 0.8) * 50.0;
        for blood in foes.blood.values() {
            let Some([x, y, z]) = blood.to else { continue };
            let left = blood.left(w.beat);
            let tint = argb("camp.box");
            marks.bounds([x - 0.5, y + 1.5, z - 0.5], [x + 0.5, y + 2.5, z + 0.5], if late(left) { inverse(tint) } else { tint }, Style::LINES);
            let [a, b, c] = blood.now;
            marks.line([a, b + 2.0, c], [x, y + 2.0, z], argb("camp.line"), 2.0);
            let places = num("camp.places") as usize;
            let seconds = left as f64 / 20.0;
            let text = if places == 0 { format!("{}", seconds.ceil()) } else { cut(seconds, places) };
            marks.text_in(&text, [x, y + 2.0, z], argb("camp.timer"), 2.0);
        }
    }
    if on("livid") && w.boss && w.floor == 5 && let Some(near) = &foes.livid && let Some([x, y, z]) = near.entity.position_at(host, marks.partial) {
        let health = host.client_living_snapshot(near.entity);
        let left = health.as_ref().and_then(|h| h.health).unwrap_or(0.0);
        if left > 0.0 && sees(host, w.eye, [x, y + 1.5, z]) {
            if is("livid.line") {
                marks.tracer([x, y + 0.9, z], argb("livid.line_color"), 2.0);
            }
            if is("livid.health") {
                let all = health.and_then(|h| h.max_health).unwrap_or(left);
                marks.text(&format!("{}{}", share(f64::from(left), f64::from(all), false), short(f64::from(left))), [x, y + 1.08, z], 1.5);
            }
        }
    }
    if on("beam") {
        let time = num("beam.time") * 50.0;
        for beam in foes.beams.iter().filter(|b| b.points.len() >= 6) {
            let part = (w.beat.saturating_sub(beam.since) as f64 * 50.0 / time).clamp(0.0, 1.0);
            let alpha = if is("beam.fade") { (1.0 - part) as f32 * 255.0 } else { 255.0 };
            let (from, to, width) = (beam.points[0], beam.points[beam.points.len() - 1], num("beam.width") as f32);
            if is("beam.rainbow") {
                const PARTS: usize = 24;
                let at = |n: usize| -> Point { std::array::from_fn(|a| from[a] + (to[a] - from[a]) * n as f64 / PARTS as f64) };
                for n in 0..PARTS {
                    let hue = (n as f32 / PARTS as f32 + (w.now % 2000) as f32 / 2000.0).fract();
                    marks.line(at(n), at(n + 1), faded(crate::pen::from_hsb([hue, 1.0, 1.0]), alpha), width);
                }
            } else {
                marks.line(from, to, faded(argb("beam.color"), alpha), width);
            }
        }
    }
}
/// The sheep a mage's beam comes from.
fn sheep(w: &mut World) {
    if on("beam") && is("beam.sheep") {
        let feet = w.feet;
        let sheep: Vec<u32> = w.near.iter().filter(|n| n.kind == "sheep" && far(n.at, feet) < 6.0).map(|n| n.id).collect();
        w.hidden.extend(sheep);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawns_name_rooms_that_exist() {
        assert!(SPAWNS.len() > 60, "{}", SPAWNS.len());
        for (name, packs) in &*SPAWNS {
            assert!(crate::rooms::by_name(name).is_some(), "no room {name}");
            assert!(packs.iter().any(|p| p.count > 0 && !p.spots.is_empty()), "{name}");
        }
    }
    #[test]
    fn a_blood_mob_is_led_to_where_it_spawns() {
        let mut w = World::default();
        (w.dungeon, w.floor) = (true, 7);
        let _alone = crate::tests::alone();
        w.all.foes.track.extend([(1, [0.0, 70.0, 0.0]), (2, [1.0, 70.0, 0.0])]);
        w.all.foes.watcher = Some(1);
        w.all.foes.heads.insert(2);
        let host = crate::tests::Fake::default();
        for _ in 0..3 {
            // Half a block east.
            read(&mut w, &host, "move_entity_pos", &[2, 8, 0, 0, 0, 0, 0, 1]);
        }
        let mob = &w.all.foes.blood[&2];
        let to = mob.to.unwrap();
        assert!((to[0] - 17.1).abs() < 0.001 && to[1] == 70.0, "{to:?}");
        assert_eq!((mob.now[0], mob.left(10)), (2.5, 68));
        read(&mut w, &host, "remove_entities", &[1, 2]);
        assert!(w.all.foes.blood.is_empty());
    }
    #[test]
    fn beams_are_of_one_line() {
        let line: Vec<Point> = (0..8).map(|n| [f64::from(n) * 0.3, 1.0, 0.0]).collect();
        assert!(goes_on(&line, [2.4, 1.0, 0.0]) && !goes_on(&line, [2.1, 1.3, 0.0]) && !goes_on(&line, [9.0, 1.0, 0.0]));
    }
}
