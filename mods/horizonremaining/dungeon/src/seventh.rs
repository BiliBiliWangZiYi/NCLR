//! The fight of the seventh floor: its titles and timers, its crystals, gates, relics and leaps,
//! and the terracottas of the sixth. After NoammAddons' features of the same names.
use crate::compat::ClientCompat as _;

use crate::cfg::{Cat, Feature, argb, choice, color, feature, head, is, line, num, on, pick, slide, toggle, words};
use crate::clear::{MODES, SOUNDS, ring};
use crate::hud::{Element, element};
use crate::mapdraw::share;
use crate::mark::{Marks, Style};
use crate::pen::{HEIGHT, Pen};
use crate::rooms::{Block, Blocks, Point};
use crate::run::Class;
use crate::text::{amp, between, cut, number, party, plain};
use crate::wire::Body;
use crate::world::{Ground, Task, What, World, far, middle, within};
use crate::{item, wire};
use mod_api::{ClientHost, ItemStack};
use std::collections::{HashMap, HashSet};

pub const FEATURES: &[Feature] = &[
    feature(
        Cat::Floor7,
        "titles",
        "F7 Titles",
        ["Titles of its own for the fight of floor 7.", "Ses propres titres pour le combat de l'étage 7."],
        &[
            head("Boss"),
            toggle("titles.crystal", "Crystal Titles", true),
            toggle("titles.wither", "Wither Titles", true),
            toggle("titles.lightning", "Lightning Timer", true),
            head("Terminals"),
            toggle("titles.terms", "Terminal Titles", true).tip("Rewrites what the game says of terminals, devices, levers and gates in phase 3.", "Réécrit ce que le jeu dit des terminaux, appareils, leviers et portails en phase 3."),
            slide("titles.time", "Duration", 2.5, 0.5, 6.0, 0.5, "s").on("titles.terms"),
            line("titles.format", "Format", "{name} {type} &f({progress}&f)")
                .tip("{name}, {class}, {type} and {progress} become the player, their class, what they did and how far the phase is.", "{name}, {class}, {type} et {progress} deviennent le joueur, sa classe, ce qu'il a fait et l'avancée de la phase.")
                .on("titles.terms"),
            toggle("titles.done", "Phase Done", true).tip("Says Phase Done in place of the last progress.", "Écrit Phase Done à la place de la dernière avancée.").on("titles.terms"),
            toggle("titles.gate", "Gate Titles", true).on("titles.terms"),
        ],
    ),
    feature(
        Cat::Floor7,
        "ticks",
        "Tick Timers",
        ["Timers of the server's ticks for the fight of floor 7.", "Des minuteurs en ticks du serveur pour le combat de l'étage 7."],
        &[
            head("Settings"),
            toggle("ticks.prefix", "Prefix", true),
            toggle("ticks.suffix", "Suffix", true),
            pick("ticks.format", "Timer Format", 0, &["Seconds", "Ticks"]),
            head("F7"),
            toggle("ticks.maxor", "Maxor Start", true),
            toggle("ticks.goldor", "Goldor Start Timer", true),
            toggle("ticks.death", "Goldor Death Ticks", true),
            toggle("ticks.pad", "Storm Pad Timer", true),
            toggle("ticks.py", "Storm PY Timer", true),
        ],
    ),
    feature(Cat::Dungeon, "terracotta", "Terracotta Timer", ["The time before each terracotta comes back on floor 6.", "Le temps avant que chaque terracotta revienne à l'étage 6."], &[]),
    feature(
        Cat::Dungeon,
        "gyrospot",
        "Gyro Block",
        ["Marks the blocks to gyro as Berserk and as Archer during the terracottas of floor 6. Choose them once: aim at one in the boss room and type /de gyro.", "Marque les blocs à gyro en Berserk et en Archer pendant les terracottas de l'étage 6. Choisissez-les une fois : visez-en un dans la salle du boss et tapez /de gyro."],
        &[
            toggle("gyrospot.class", "Only My Class", true).tip("Off, the blocks of both classes show whatever yours is.", "Désactivé, les blocs des deux classes s'affichent quelle que soit la vôtre."),
            toggle("gyrospot.berserk", "Berserk", true),
            color("gyrospot.color", "Berserk Color", 0x80FF_5500, true).on("gyrospot.berserk"),
            toggle("gyrospot.archer", "Archer", true),
            color("gyrospot.archer_color", "Archer Color", 0x80FF_0055, true).on("gyrospot.archer"),
        ],
    ),
    feature(
        Cat::Floor7,
        "crystals",
        "Maxor's Crystals",
        ["Help with the energy crystals of Maxor.", "De l'aide avec les cristaux d'énergie de Maxor."],
        &[
            toggle("crystals.spawn", "Spawn Timer", true).tip("The time before the crystals come back.", "Le temps avant que les cristaux reviennent."),
            toggle("crystals.place", "Place Timer", true).tip("Says how long you took to place the crystal you picked up.", "Dit combien de temps vous avez mis à poser le cristal ramassé."),
            toggle("crystals.alert", "Place Alert", true).tip("Shows while a crystal waits in your hotbar.", "S'affiche tant qu'un cristal attend dans votre barre."),
        ],
    ),
    feature(
        Cat::Floor7,
        "relics",
        "M7 Relics",
        ["Where the relics go, and how fast they get there.", "Où vont les reliques, et en combien de temps."],
        &[
            toggle("relics.box", "Box Relics", true).tip("Marks the cauldron your relic goes to.", "Marque le chaudron où va votre relique."),
            toggle("relics.spawn", "Relic Spawn Timer", true),
            toggle("relics.place", "Relic Place Timer", true).tip("Says how long each relic took to be placed.", "Dit en combien de temps chaque relique a été posée."),
        ],
    ),
    feature(
        Cat::Floor7,
        "wither",
        "Wither Highlight",
        ["Outlines the wither being fought, when in sight.", "Entoure le wither combattu, quand il est en vue."],
        &[color("wither.maxor", "Maxor", 0xFF58_04A4, false), color("wither.storm", "Storm", 0xFF00_D0FF, false), color("wither.goldor", "Goldor", 0xFFFF_FFFF, false), color("wither.necron", "Necron", 0xFFFF_0000, false)],
    ),
    feature(
        Cat::Dungeon,
        "ragnarock",
        "Ragnarock",
        ["Alerts of the Ragnarock.", "Des alertes pour la Ragnarock."],
        &[toggle("ragnarock.cancel", "Alert Cancelled", true), toggle("ragnarock.gain", "Strength Gained", true).tip("Says how much strength it gave you.", "Dit combien de force elle vous a donné.")],
    ),
    feature(
        Cat::Floor7,
        "leaps",
        "Leap Counter",
        ["How many players leaped to where you wait.", "Combien de joueurs se sont téléportés là où vous attendez."],
        &[
            toggle("leaps.alert", "Alert Complete", true),
            line("leaps.text", "Complete Text", "&aEveryone Leaped!").on("leaps.alert"),
            pick("leaps.sound", "Complete Sound", 0, &SOUNDS).on("leaps.alert"),
            slide("leaps.volume", "Volume", 1.0, 0.0, 2.0, 0.1, "").on("leaps.alert"),
            slide("leaps.pitch", "Pitch", 1.0, 0.0, 2.0, 0.1, "").on("leaps.alert"),
        ],
    ),
    feature(
        Cat::Floor7,
        "gate",
        "Gate Highlight",
        ["Marks the gate of your section until it is destroyed.", "Marque le portail de votre section jusqu'à sa destruction."],
        &[
            pick("gate.mode", "Mode", 2, MODES),
            color("gate.fill", "Fill Color", 0x3263_B0D9, true).among("gate.mode", &[1, 2]),
            color("gate.line", "Outline Color", 0xFF63_B0D9, false).among("gate.mode", &[0, 2]),
            slide("gate.width", "Line Width", 2.5, 1.0, 10.0, 0.1, "").among("gate.mode", &[0, 2]),
        ],
    ),
    feature(Cat::Dungeon, "poison", "Arrow Poison", ["The arrow poisons you have left.", "Les poisons de flèches qu'il vous reste."], &[]),
    feature(
        Cat::Floor7,
        "melody",
        "Melody Alert",
        ["Tells the party you have the Melody terminal, and how far you are.", "Prévient l'équipe que vous avez le terminal Melody, et de votre avancée."],
        &[line("melody.text", "Melody Message", "I ❤ Melody"), pick("melody.mode", "Progress Mode", 0, &["1/3", "33%"])],
    ),
    feature(
        Cat::Floor7,
        "melodies",
        "Melody Display",
        ["How far someone else's Melody is.", "L'avancée du Melody de quelqu'un d'autre."],
        &[
            line("melodies.format", "Format", "{name} has {progress} melody").tip("{name}, {class} and {progress} become the player, their class and their progress.", "{name}, {class} et {progress} deviennent le joueur, sa classe et son avancée."),
            slide("melodies.time", "Alert Duration", 2.5, 0.0, 5.0, 0.1, "s"),
            toggle("melodies.ring", "Play Sound", true),
            pick("melodies.sound", "Sound", 0, &SOUNDS).on("melodies.ring"),
            slide("melodies.volume", "Volume", 1.0, 0.0, 2.0, 0.1, "").on("melodies.ring"),
            slide("melodies.pitch", "Pitch", 1.0, 0.0, 2.0, 0.1, "").on("melodies.ring"),
        ],
    ),
    feature(
        Cat::Floor7,
        "terms",
        "Terminal Highlight",
        ["Marks the terminals left in your section.", "Marque les terminaux restants de votre section."],
        &[
            pick("terms.mode", "Mode", 1, MODES),
            color("terms.fill", "Fill Color", 0x8063_B0D9, true).among("terms.mode", &[1, 2]),
            color("terms.line", "Outline Color", 0xFF63_B0D9, false).among("terms.mode", &[0, 2]),
            slide("terms.width", "Line Width", 2.5, 1.0, 10.0, 0.1, "").among("terms.mode", &[0, 2]),
            toggle("terms.flash", "Flash On Click", true),
            color("terms.flash_color", "Flash Color", 0xFFFF_0000, false).on("terms.flash"),
        ],
    ),
];
pub const HUDS: &[Element] = &[
    element("crystal_title", "Crystal Titles", [480.0, 275.0], || on("titles") && is("titles.crystal"), |pen, w, s| title(pen, w, 0, s.then_some("§3Crystal§r(§c1§r/§b2§r)"))).centred().sized(1.5),
    element("wither_title", "Wither Titles", [480.0, 275.0], || on("titles") && is("titles.wither"), |pen, w, s| title(pen, w, 1, s.then_some("§dMaxor Stunned!"))).centred().sized(1.5),
    element("lightning", "Lightning Timer", [480.0, 205.0], || on("titles") && is("titles.lightning"), lightning_hud).centred().sized(2.0),
    element("term_title", "Terminal Titles", [480.0, 243.0], || on("titles") && is("titles.terms"), |pen, w, s| title(pen, w, 2, s.then(|| told(w, "Steve", Task::Terminal, 6, 7)).as_deref())).centred().sized(1.5),
    element("ticks", "Tick Timers", [480.0, 300.0], || on("ticks"), ticks_hud).centred(),
    element("crystal_spawn", "Crystal Spawn Timer", [480.0, 280.0], || on("crystals") && is("crystals.spawn"), |pen, w, s| {
        let left = timer(w, w.all.seventh.crystal).or(s.then_some(34))?;
        centre(pen, &format!("§b{}", cut(left as f64 / 20.0, 2)))
    })
    .centred()
    .sized(2.5),
    element("crystal_alert", "Crystal Place Alert", [480.0, 108.0], || on("crystals") && is("crystals.alert"), |pen, w, s| {
        if s || w.phase == 1 && w.all.seventh.last == "Energy Crystal" { centre(pen, "§e§l⚠ §bCrystal §e§l⚠") } else { None }
    })
    .centred()
    .sized(3.0),
    element("relic_spawn", "Relic Spawn Timer", [480.0, 300.0], || on("relics") && is("relics.spawn"), |pen, w, s| {
        let left = timer(w, w.all.seventh.relic).or(s.then_some(25))?;
        let text = cut(left as f64 / 20.0, 2);
        pen.middle(&text, [0.0; 2], w.run.class().argb(), 1.0);
        Some([pen.width(&text), HEIGHT])
    })
    .centred(),
    element("leaps", "Leap Counter", [480.0, 320.0], || on("leaps"), leaps_hud).centred(),
    element("poison", "Arrow Poison", [10.0, 300.0], || on("poison"), poison_hud),
    element("melodies", "Melody Display", [480.0, 180.0], || on("melodies"), |pen, w, s| {
        let text = match &w.all.seventh.melody_said {
            Some((text, until)) if w.phase == 3 && *until > w.now => text.clone(),
            _ => s.then(|| sung("Steve", Class::Archer, 1))?,
        };
        centre(pen, &text)
    })
    .centred(),
];
fn centre(pen: &mut Pen, text: &str) -> Option<[f32; 2]> {
    Some(pen.centred(&[text.to_owned()]))
}
fn timer(w: &World, until: Option<u64>) -> Option<u64> {
    until.and_then(|at| at.checked_sub(w.beat)).filter(|left| *left > 0)
}
fn title(pen: &mut Pen, w: &World, n: usize, sample: Option<&str>) -> Option<[f32; 2]> {
    let (text, until) = &w.all.seventh.titles[n];
    if *until > w.now && !text.is_empty() { centre(pen, text) } else { centre(pen, sample?) }
}
fn lightning_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    if let Some(left) = timer(w, w.all.seventh.lightning) {
        return centre(pen, &format!("§c§l{}", cut(left as f64 / 20.0, 1)));
    }
    title(pen, w, 3, sample.then_some("§c§l5,4"))
}

/// The timers of the fight, by when each ends.
#[derive(Default)]
struct Ticks {
    start: Option<u64>,
    goldor_start: Option<u64>,
    goldor: Option<u64>,
    py: Option<u64>,
    py_done: bool,
    pad: Option<u64>,
}
fn ticks_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let t = &w.all.seventh.ticks;
    let round = |from: Option<u64>, each: u64| from.filter(|_| w.boss).map(|from| each - (w.beat - from) % each);
    let first = [
        (timer(w, t.start), 83, "§aStart:"),
        (timer(w, t.goldor_start), 64, "§aStart:"),
        (round(t.goldor, 60), 60, "§7Goldor:"),
        (timer(w, t.py), 75, "§5PY:"),
        (round(t.pad, 20), 20, "§bPad:"),
    ];
    let (left, all, name) = first.into_iter().find_map(|(left, all, name)| Some((left?, all, name))).or(sample.then_some((63, 83, "§aStart:")))?;
    let ticks = choice("ticks.format") == 1;
    let shown = if ticks { left.to_string() } else { cut(left as f64 / 20.0, 2) };
    let prefix = if is("ticks.prefix") { format!("{name} ") } else { String::new() };
    let suffix = if !is("ticks.suffix") { "" } else if ticks { "t" } else { "s" };
    centre(pen, &format!("{prefix}{}{shown}{suffix}", share(left as f64, f64::from(all), false)))
}

/// A place to wait for the others at: its box, how many come, and where they are once they did.
struct Spot {
    low: Point,
    high: Point,
    most: usize,
    done: fn(&World, Point) -> bool,
}
const SPOTS: [Spot; 7] = [
    Spot { low: [106.0, 119.0, 92.0], high: [109.0, 121.0, 96.0], most: 3, done: |_, at| crate::world::part_of(at) == 1 },
    Spot { low: [57.0, 108.0, 130.0], high: [59.0, 110.0, 132.0], most: 4, done: |_, at| crate::world::part_of(at) == 2 },
    Spot { low: [57.0, 132.0, 138.0], high: [62.0, 133.0, 140.0], most: 4, done: |_, at| crate::world::part_of(at) == 2 },
    Spot { low: [1.0, 108.0, 101.0], high: [3.0, 110.0, 107.0], most: 3, done: |_, at| crate::world::part_of(at) == 3 },
    Spot { low: [51.0, 114.0, 49.0], high: [58.0, 117.0, 54.0], most: 4, done: |_, at| crate::world::part_of(at) == 4 },
    Spot { low: [51.0, 114.0, 55.0], high: [58.0, 117.0, 60.0], most: 4, done: |_, at| within(at, [42.0, 106.0, 54.0], [68.0, 155.0, 119.0]) },
    Spot { low: [16.5, 3.0, 38.5], high: [102.5, 10.0, 134.5], most: 4, done: |_, at| at[1] <= 45.0 },
];
fn leaps_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let (came, most) = match w.all.seventh.spot {
        Some(n) => (w.all.seventh.came[n].len(), SPOTS[n].most.min(w.run.others().count())),
        None => (0, 0),
    };
    let (came, most) = if most > 0 { (came, most) } else { sample.then_some((2, 4))? };
    centre(pen, &format!("{}{came}§9/{most} Players Leaped", if most <= came + 1 { "§9" } else { "§4" }))
}
const POISONS: [(&str, &str); 2] = [("TWILIGHT_ARROW_POISON", "§d"), ("TOXIC_ARROW_POISON", "§a")];
fn poison_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let (mut wide, mut down) = (0.0f32, 0.0);
    for (n, (id, code)) in POISONS.iter().enumerate() {
        let had = &w.all.seventh.poisons[n];
        if had.0 == 0 && !sample {
            continue;
        }
        if let Some(stack) = &had.1 {
            pen.item(stack, [0.0, down], 16.0);
        }
        let name = if id.starts_with("TW") { "Twilight" } else { "Toxic" };
        let text = format!("{code}{name}: §f{}", if sample { 64 } else { had.0 });
        pen.text(&text, [17.0, down + 4.5], 0xFFFF_FFFF);
        wide = wide.max(18.0 + pen.width(&text));
        down += 16.0;
    }
    (down > 0.0).then_some([wide, down])
}

/// The relics: their colour, where they go, and their name's code.
struct Relic {
    name: &'static str,
    code: &'static str,
    argb: u32,
    cauldron: Block,
}
const RELICS: [Relic; 5] = [
    Relic { name: "Red", code: "§c", argb: 0x28FF_0000, cauldron: [51, 7, 42] },
    Relic { name: "Orange", code: "§6", argb: 0x28FF_7200, cauldron: [57, 7, 42] },
    Relic { name: "Green", code: "§a", argb: 0x2800_FF00, cauldron: [49, 7, 44] },
    Relic { name: "Blue", code: "§b", argb: 0x2800_8AFF, cauldron: [59, 7, 44] },
    Relic { name: "Purple", code: "§5", argb: 0x2881_006F, cauldron: [54, 7, 41] },
];
fn relic(name: &str) -> Option<&'static Relic> {
    let name = name.strip_prefix("Corrupted ")?.strip_suffix(" Relic")?;
    RELICS.iter().find(|r| r.name.eq_ignore_ascii_case(name))
}
struct Taken {
    relic: &'static Relic,
    who: String,
    at: u64,
    wait: f64,
    placed: Option<(u64, f64, bool)>,
}

/// The gate of each section, and a block of it.
const GATES: [(Block, [Point; 2]); 3] = [
    ([103, 134, 123], [[95.0, 114.0, 122.0], [106.0, 134.0, 124.0]]),
    ([17, 134, 135], [[18.0, 114.0, 127.0], [19.0, 134.0, 138.0]]),
    ([5, 134, 49], [[14.0, 114.0, 51.0], [1.0, 134.0, 49.0]]),
];
/// Where the terminals of each section stand.
const TERMINALS: [&[Point]; 4] = [
    &[[110.0, 113.0, 73.0], [110.0, 119.0, 79.0], [90.0, 112.0, 92.0], [90.0, 122.0, 101.0]],
    &[[68.0, 109.0, 122.0], [59.0, 119.0, 123.0], [47.0, 109.0, 122.0], [39.0, 108.0, 142.0], [40.0, 124.0, 123.0]],
    &[[-2.0, 109.0, 112.0], [-2.0, 119.0, 93.0], [18.0, 123.0, 93.0], [-2.0, 109.0, 77.0]],
    &[[41.0, 109.0, 30.0], [44.0, 121.0, 30.0], [67.0, 109.0, 30.0], [72.0, 114.0, 47.0]],
];

#[derive(Default)]
pub struct Seventh {
    /// Crystals, withers, terminals, lightning: what is said, and until when.
    titles: [(String, u64); 4],
    lightning: Option<u64>,
    /// Who of Maxor, Goldor and Necron is dead.
    dead: [bool; 3],
    core: bool,
    necron: bool,
    ticks: Ticks,
    crystal: Option<u64>,
    picked: Option<u64>,
    /// The name of what is in the last slot of the hotbar.
    last: String,
    pots: Vec<(Block, u64)>,
    pots_end: Option<u64>,
    /// The terracottas are over.
    giants: bool,
    relic: Option<u64>,
    taken: Vec<Taken>,
    fought: usize,
    spot: Option<usize>,
    came: [HashSet<String>; 7],
    left: [Option<u64>; 7],
    poisons: [(u32, Option<ItemStack>); 2],
    melody: Option<usize>,
    melody_said: Option<(String, u64)>,
    struck: HashMap<u32, u64>,
}

/// What a player did, as the format of the titles has it.
fn told(w: &World, who: &str, task: Task, done: u32, all: u32) -> String {
    if is("titles.done") && done == all {
        return "§a§lPhase Done!".into();
    }
    let what = match task {
        Task::Terminal => "§5Terminal",
        Task::Device => "§bDevice",
        Task::Lever => "§cLever",
    };
    let class = w.run.mate(who).map_or(Class::Empty, |m| m.class);
    let named = if class == Class::Empty { "Unknown" } else { class.name() };
    words("titles.format")
        .replace("{name}", &format!("{}{who}§r", class.code()))
        .replace("{class}", &format!("{}{named}§r", class.code()))
        .replace("{type}", what)
        .replace("{progress}", &format!("{}{done}§8/§a{all}", share(f64::from(done), f64::from(all), false)))
}
fn sung(who: &str, class: Class, done: usize) -> String {
    let named = if class == Class::Empty { "Unknown" } else { class.name() };
    words("melodies.format").replace("{name}", &format!("{}{who}§r", class.code())).replace("{class}", &format!("{}{named}§r", class.code())).replace("{progress}", &format!("{done}/3"))
}
/// How far a message of the party says a Melody is.
fn melody(said: &str) -> Option<usize> {
    if said.ends_with(')') {
        return None;
    }
    let has = |n: usize| [format!("{n}/4"), format!("{}%", n * 25), format!("{n}/3"), format!("{}%", (n as f64 * 33.33).ceil()), format!("{}%", n * 33)].iter().any(|t| said.contains(t.as_str()));
    (0..=3).rev().find(|n| has(*n))
}

fn show(w: &mut World, n: usize, text: impl Into<String>, seconds: f64) {
    w.all.seventh.titles[n] = (text.into(), w.now + (seconds * 1000.0) as u64);
}
fn wither(w: &mut World, text: &str) {
    if on("titles") && is("titles.wither") {
        show(w, 1, text, 2.0);
        w.out.sound("minecraft:block.note_block.pling", 0.25, 1.0);
    }
}

pub fn hear(w: &mut World, host: &dyn ClientHost, what: &What) {
    match what {
        What::Left => {
            w.all.seventh = Seventh::default();
            return;
        }
        What::Tick if w.ticks % 10 == 0 && on("poison") => {
            let all = host.local_inventory().unwrap_or_default();
            for (n, (id, _)) in POISONS.iter().enumerate() {
                let had: Vec<&ItemStack> = all.iter().flatten().filter(|s| item::id(s) == *id).collect();
                w.all.seventh.poisons[n] = (had.iter().map(|s| s.count() as u32).sum(), had.first().map(|s| (*s).clone()));
            }
        }
        What::Said(_, said) if on("ragnarock") && is("ragnarock.cancel") && matches!(said.as_str(), "Ragnarock was cancelled due to being hit!" | "Ragnarock was cancelled due to taking damage!") => {
            w.out.title("", "&cRagnarock Cancelled", 2.0);
            w.out.sound("minecraft:block.note_block.pling", 0.25, 1.0);
        }
        What::Sound { name, pitch, .. } if name.contains("mob.wolf_howl") && (pitch - 1.492_063_5).abs() < 0.001 && w.held == "RAGNAROCK_AXE" && on("ragnarock") && is("ragnarock.gain") => {
            let held = host.local_held_stack(mod_api::Hand::Main);
            let base = held.and_then(|s| item::lines(host, &s).iter().find_map(|l| number(plain(l).strip_prefix("Strength: +")?)));
            if let Some(base) = base {
                w.out.tell(format!("&fGained strength: &c{}", (base * 1.5).round()));
            }
        }
        _ => {}
    }
    if sixth(w) && matches!(what, What::Said(_, said) if said == "[BOSS] Sadan: ENOUGH!") {
        w.all.seventh.giants = true;
    }
    if sixth(w) && on("terracotta") {
        hear_sixth(w, what);
    }
    if w.seventh() {
        hear_seventh(w, host, what);
    }
}
/// In the fight of the sixth floor.
fn sixth(w: &World) -> bool {
    w.dungeon && w.boss && w.floor == 6
}
/// Whose gyros are marked: their class, what their blocks are kept under, and their options.
struct Gyro {
    class: Class,
    key: &'static str,
    on: &'static str,
    color: &'static str,
}
const GYROS: [Gyro; 2] = [
    Gyro { class: Class::Berserk, key: "gyro.6 ", on: "gyrospot.berserk", color: "gyrospot.color" },
    Gyro { class: Class::Archer, key: "gyro.6a ", on: "gyrospot.archer", color: "gyrospot.archer_color" },
];
/// The blocks chosen to gyro, in the order they were.
fn gyros(w: &World, of: &Gyro) -> Vec<Block> {
    let mut all: Vec<(f64, Block)> = w
        .records
        .all
        .iter()
        .filter_map(|(key, n)| Some((*n, key.strip_prefix(of.key)?.split(' ').filter_map(|n| n.parse().ok()).collect::<Vec<i32>>().try_into().ok()?)))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().map(|a| a.1).collect()
}
/// `/de gyro`: the block aimed at becomes one to gyro, or no longer is; of the player's class, or of the one named.
pub fn command(w: &mut World, host: &dyn ClientHost, class: &str) {
    if !on("gyrospot") {
        return w.out.tell("&cEnable Gyro Block first.");
    }
    if !sixth(w) {
        return w.out.tell("&cOnly in the boss room of floor 6.");
    }
    let class = match class {
        "" => w.run.class(),
        "bers" => Class::Berserk,
        "arch" => Class::Archer,
        named => Class::named(named),
    };
    let Some(of) = GYROS.iter().find(|g| g.class == class) else {
        return w.out.tell("&cSay for which class: /de gyro berserk or /de gyro archer.");
    };
    match crate::tools::aimed(w, host) {
        Some(at) => choose(w, of, at),
        None => w.out.tell("&cAim at the top block of the floor, 25 blocks away at most."),
    }
}
fn choose(w: &mut World, of: &Gyro, at: Block) {
    let [x, y, z] = at;
    let key = format!("{}{x} {y} {z}", of.key);
    let said = if w.records.all.remove(&key).is_some() {
        "&cremoved"
    } else {
        let last = w.records.all.iter().filter(|r| r.0.starts_with(of.key)).map(|r| *r.1).fold(0.0, f64::max);
        w.records.all.insert(key, last + 1.0);
        "&aadded"
    };
    w.records.dirty = true;
    w.out.tell(format!("&f{} gyro block {x} {y} {z} {said}", of.class.name()));
}
/// Those to show now, with whose they are.
fn to_gyro(w: &World) -> Vec<(&'static Gyro, Vec<Block>)> {
    if !sixth(w) || !on("gyrospot") || w.all.seventh.giants {
        return Vec::new();
    }
    let own = w.run.class();
    GYROS.iter().filter(|g| is(g.on) && (!is("gyrospot.class") || g.class == own)).map(|g| (g, gyros(w, g))).filter(|g| !g.1.is_empty()).collect()
}
fn hear_sixth(w: &mut World, what: &What) {
    let beat = w.beat;
    let master = w.master;
    let seventh = &mut w.all.seventh;
    match what {
        What::Block { at, new, .. } if (new.starts_with("potted_") || *new == "flower_pot") && seventh.pots.iter().all(|p| p.0 != *at) => seventh.pots.push((*at, beat + if master { 240 } else { 300 })),
        What::Said(_, said) if said == "[BOSS] Sadan: ENOUGH!" => seventh.pots_end = Some(beat + 10),
        What::Beat => {
            seventh.pots.retain(|p| p.1 > beat);
            if seventh.pots_end.is_some_and(|at| beat >= at) {
                seventh.pots_end = None;
                seventh.pots.clear();
            }
        }
        _ => {}
    }
}
fn hear_seventh(w: &mut World, host: &dyn ClientHost, what: &What) {
    let beat = w.beat;
    match what {
        What::Tick => follow(w, host),
        What::Beat => {
            if w.all.seventh.lightning.is_some_and(|at| beat >= at) {
                w.all.seventh.lightning = None;
                show(w, 3, "§aStorm's Lightning Ended!", 2.0);
                w.out.sound("minecraft:block.note_block.pling", 0.25, 1.0);
            }
        }
        What::Said(_, said) => hear_said(w, said),
        What::NecronDied if w.master => w.all.seventh.relic = Some(beat + 61),
        What::Hit(id) => {
            let now = w.now;
            w.all.seventh.struck.insert(*id, now);
        }
        What::BossBar { name, progress } => {
            if let Some(n) = ["Maxor", "Storm", "Goldor", "Necron"].iter().position(|b| name.to_lowercase().contains(&b.to_lowercase())) {
                w.all.seventh.fought = n;
            }
            if *progress <= 0.0 {
                let long = w.run.boss.is_some_and(|b| beat - b.tick > 120);
                let s = &w.all.seventh;
                let (n, text) = match name {
                    n if n.contains("Maxor") && !s.dead[0] && long => (0, "§dMaxor Dead!"),
                    n if n.contains("Goldor") && !s.dead[1] && s.core => (1, "§7Goldor Dead!"),
                    n if n.contains("Necron") && !s.dead[2] && s.necron => (2, "§cNecron Dead!!"),
                    _ => return,
                };
                w.all.seventh.dead[n] = true;
                wither(w, text);
            }
        }
        _ => {}
    }
}
fn hear_said(w: &mut World, said: &str) {
    let beat = w.beat;
    let wants = |id: &str| on("ticks") && is(id);
    let ticks = &mut w.all.seventh.ticks;
    match said {
        "[BOSS] Maxor: WELL! WELL! WELL! LOOK WHO'S HERE!" if wants("ticks.maxor") => ticks.start = Some(beat + 83),
        "[BOSS] Storm: ENERGY HEED MY CALL!" | "[BOSS] Storm: THUNDER LET ME BE YOUR CATALYST!" if !ticks.py_done && wants("ticks.py") => (ticks.py, ticks.py_done) = (Some(beat + 62), true),
        "[BOSS] Storm: Pathetic Maxor, just like expected." if wants("ticks.pad") => ticks.pad = Some(beat),
        "[BOSS] Goldor: Who dares trespass into my domain?" if wants("ticks.death") => ticks.goldor = Some(beat),
        "[BOSS] Storm: I should have known that I stood no chance." => {
            (ticks.pad, ticks.py, ticks.py_done) = (None, None, false);
            ticks.goldor_start = wants("ticks.goldor").then_some(beat + 64);
            wither(w, "§bStorm Dead!");
        }
        "[BOSS] Maxor: YOU TRICKED ME!" | "[BOSS] Maxor: THAT BEAM! IT HURTS! IT HURTS!!" => {
            w.all.seventh.crystal = Some(beat + 34);
            wither(w, "§dMaxor Stunned!");
        }
        "[BOSS] Storm: Oof" | "[BOSS] Storm: Ouch, that hurt!" => wither(w, "§bStorm Crushed!"),
        "[BOSS] Necron: ARGH!" => w.all.seventh.necron = true,
        "The Core entrance is opening!" => {
            ticks.goldor = None;
            w.all.seventh.core = true;
        }
        _ => {}
    }
    if let Some(who) = said.split_once(" picked up an Energy Crystal!").map(|s| s.0) && who == w.own {
        w.all.seventh.picked = Some(w.now);
    }
    if w.master && on("relics") && is("relics.place") && let Some((who, rest)) = said.split_once(" picked the ") && let Some(relic) = relic(rest.trim_end_matches('!')) {
        let wait = (beat as f64 - w.all.seventh.relic.unwrap_or(beat) as f64) / 20.0;
        w.all.seventh.taken.push(Taken { relic, who: who.to_owned(), at: beat, wait, placed: None });
    }
    if w.phase == 3 && on("melodies") && let Some((who, text)) = party(said) && who != w.own && let Some(done) = melody(text) {
        let class = w.run.mate(who).map_or(Class::Empty, |m| m.class);
        w.all.seventh.melody_said = Some((sung(who, class, done), w.now + (num("melodies.time") * 1000.0) as u64));
        if is("melodies.ring") {
            ring(&mut w.out, ["melodies.sound", "melodies.volume", "melodies.pitch"]);
        }
    }
}
fn follow(w: &mut World, host: &dyn ClientHost) {
    if w.phase == 1 || w.phase == 5 {
        let last = host.local_inventory().and_then(|all| all.into_iter().nth(8)).flatten();
        w.all.seventh.last = last.map(|s| plain(&item::name(host, &s))).unwrap_or_default();
    }
    if on("wither") && w.phase != 5 {
        let tint = argb(["wither.maxor", "wither.storm", "wither.goldor", "wither.necron"][w.all.seventh.fought]);
        let shown = |n: &&crate::world::Near| n.kind == "wither" && !n.entity.is_invisible(host).unwrap_or(false);
        let found: Vec<u32> = w.near.iter().filter(shown).map(|n| n.id).collect();
        found.into_iter().for_each(|id| w.shine(id, tint));
    }
    if on("crystals") && is("crystals.place") && let Some(picked) = w.all.seventh.picked {
        let near = w.near.iter().find(|n| n.kind == "end_crystal" && n.at[1].floor() == 224.0 && (n.at[0] - w.feet[0]).hypot(n.at[2] - w.feet[2]) < 5.0);
        if near.is_some() && w.phase == 1 {
            w.all.seventh.picked = None;
            let time = (w.now - picked) as f64 / 1000.0;
            let best = w.record("crystal", time);
            w.out.tell(format!("&aCrystal placed in &e{}s&a.{}", cut(time, 3), if best { " &d&l(PB)" } else { "" }));
        }
    }
    follow_relics(w, host);
    follow_leaps(w);
    follow_melody(w, host);
}
fn follow_relics(w: &mut World, host: &dyn ClientHost) {
    if w.phase != 5 || w.all.seventh.taken.is_empty() {
        return;
    }
    let mut taken = std::mem::take(&mut w.all.seventh.taken);
    for one in taken.iter_mut().filter(|t| t.placed.is_none()) {
        let [x, _, z] = one.relic.cauldron.map(|n| f64::from(n) + 1.0);
        let there = w.stands().filter(|s| (s.at[0] - x).hypot(s.at[2] - z) < 1.5);
        let holds = |s: &crate::world::Near| host.client_living_snapshot(s.entity).and_then(|s| s.equipment).is_some_and(|all| all.iter().flatten().any(|i| item::name(host, i).contains("Relic")));
        if there.into_iter().any(holds) {
            one.placed = Some((w.beat, (w.beat - one.at) as f64 / 20.0, false));
        }
    }
    let own = w.own.clone();
    for one in taken.iter_mut().filter(|t| t.who == own) {
        if let Some((at, time, _)) = one.placed.filter(|p| p.0 == w.beat) {
            one.placed = Some((at, time, w.record(&format!("relic_{}", one.relic.name), time)));
        }
    }
    if taken.len() == 5 && taken.iter().all(|t| t.placed.is_some()) {
        taken.sort_by_key(|t| t.placed.map(|p| p.0));
        for one in taken.drain(..) {
            let (_, time, best) = one.placed.unwrap_or_default();
            w.out.tell(format!("{}{} §aRelic placed in §e{}s§a. §7(pickup {}s){}", one.relic.code, one.relic.name, cut(time, 2), cut(one.wait, 2), if best { " §d§lPB!" } else { "" }));
        }
    }
    w.all.seventh.taken = taken;
}
fn follow_leaps(w: &mut World) {
    if !on("leaps") {
        return;
    }
    let (now, feet) = (w.now, w.feet);
    let over = |w: &World, n: usize| w.all.seventh.left[n].is_some_and(|at| now >= at);
    w.all.seventh.spot = (0..SPOTS.len()).find(|n| within(feet, SPOTS[*n].low, SPOTS[*n].high) && !over(w, *n));
    let Some(n) = w.all.seventh.spot else { return };
    let others: Vec<(String, u32)> = w.run.others().filter_map(|m| Some((m.name.clone(), m.entity?.id()))).collect();
    let most = SPOTS[n].most.min(w.run.others().count());
    for (name, id) in others {
        let Some(at) = w.near.iter().find(|e| e.id == id).map(|e| e.at) else { continue };
        if (SPOTS[n].done)(w, at) && w.all.seventh.came[n].insert(name) && w.all.seventh.came[n].len() == most {
            w.all.seventh.left[n] = Some(now + 1000);
            if is("leaps.alert") {
                w.out.title(&words("leaps.text"), "", 2.0);
                ring(&mut w.out, ["leaps.sound", "leaps.volume", "leaps.pitch"]);
            }
        }
    }
}
fn follow_melody(w: &mut World, host: &dyn ClientHost) {
    if w.phase != 3 || !on("melody") || w.menu != "Click the button on time!" {
        w.all.seventh.melody = None;
        return;
    }
    let text = words("melody.text");
    if text.is_empty() {
        return;
    }
    let said = match w.all.seventh.melody {
        None => {
            w.out.party(&text);
            0
        }
        Some(said) => said,
    };
    let lime = |n: usize| crate::world::slot(host, n).is_some_and(|s| item::plain_id(host, &s) == "lime_terracotta");
    let done = [25, 34].iter().rposition(|n| lime(*n)).map_or(0, |n| n + 1);
    if done > said {
        w.out.party(&if choice("melody.mode") == 0 { format!("{text} {done}/3") } else { format!("{text} {}%", done * 33) });
    }
    w.all.seventh.melody = Some(done.max(said));
}

/// The titles the game shows, some of which are shown our way instead.
pub fn read(w: &mut World, _: &dyn ClientHost, name: &str, body: &[u8]) {
    if !w.seventh() || !on("titles") || !matches!(name, "set_subtitle_text" | "set_title_text") {
        return;
    }
    let Some(said) = Body(body).chat().map(|t| plain(&t)) else { return };
    let said = said.trim();
    if name == "set_title_text" {
        if is("titles.lightning") && let Ok(n) = said.parse::<u64>() {
            w.out.hush = true;
            if w.all.seventh.lightning.is_none() && (n == 4 || n == 6) {
                w.all.seventh.lightning = Some(w.beat + n * 27);
                w.all.seventh.titles[3].1 = 0;
            }
        }
        return;
    }
    if is("titles.crystal") {
        if said == "The Energy Laser is charging up!" {
            w.out.hush = true;
        } else if let Some((done, all)) = said.strip_suffix(" Energy Crystals are now active!").and_then(|n| n.split_once('/')) {
            w.out.hush = true;
            show(w, 0, format!("§3Crystal§r({}{done}§r/§b{all}§r)", if done == all { "§b" } else { "§c" }), 2.0);
        }
    }
    if is("titles.wither") && let Some(who) = between(said, "⚠ ", " is enraged! ⚠") {
        let code = match who { "Storm" => "§b", "Maxor" => "§5", _ => "" };
        w.out.hush = true;
        wither(w, &format!("{code}{said}"));
    }
    if is("titles.terms") && w.phase == 3 {
        let text = match said {
            "The gate has been destroyed!" if is("titles.gate") => amp("&cGate Destroyed!"),
            "The gate will open in 5 seconds!" if is("titles.gate") => amp("&c&lGATE!"),
            _ => match crate::world::task(said) {
                Some((who, task, done, all)) => told(w, who, task, done, all),
                None => return,
            },
        };
        w.out.hush = true;
        show(w, 2, text, num("titles.time"));
    }
}
pub fn mark(w: &World, host: &dyn ClientHost, marks: &mut Marks) {
    let s = &w.all.seventh;
    for (at, until) in &s.pots {
        marks.text(&cut(until.saturating_sub(w.beat) as f64 / 20.0, 1), middle(*at), 1.35);
    }
    let gyros = to_gyro(w);
    for (row, (of, all)) in gyros.iter().enumerate() {
        for (n, at) in all.iter().enumerate() {
            let low = at.map(f64::from);
            marks.bounds(low, low.map(|n| n + 1.0), argb(of.color), Style::BOTH);
            let mut text = format!("{}§lGYRO", of.class.code());
            if gyros.len() > 1 {
                text += &format!(" {}", of.class.name());
            }
            if all.len() > 1 {
                text += &format!(" {}", n + 1);
            }
            // Both classes may share a block.
            marks.text(&text, [low[0] + 0.5, low[1] + 1.6 + 0.5 * row as f64, low[2] + 0.5], 1.35);
        }
    }
    if !w.seventh() {
        return;
    }
    if w.phase == 5 && on("relics") && is("relics.box") && let Some(relic) = relic(&s.last) {
        let low = relic.cauldron.map(f64::from);
        marks.bounds(low, low.map(|n| n + 1.0), relic.argb, Style::BOTH);
        marks.tracer(middle(relic.cauldron), relic.argb | 0xFF00_0000, 2.0);
    }
    if w.phase != 3 {
        return;
    }
    let boxed = |marks: &mut Marks, a: Point, b: Point, [mode, fill, line, width]: [&str; 4], mix: &dyn Fn(u32) -> u32| {
        let (mode, width) = (choice(mode), num(width) as f32);
        if mode != 0 {
            marks.bounds(a, b, mix(argb(fill)), Style::FACES);
        }
        if mode != 1 {
            marks.bounds(a, b, mix(argb(line)), Style::LINES.wide(width));
        }
    };
    if on("gate")
        && let Some((at, [a, b])) = usize::from(w.place).checked_sub(1).and_then(|n| GATES.get(n))
        && Ground::of(host).and_then(|g| g.name(*at)).is_some_and(|n| matches!(n, "cracked_stone_bricks" | "infested_stone_bricks"))
    {
        boxed(marks, *a, *b, ["gate.mode", "gate.fill", "gate.line", "gate.width"], &|c| c);
    }
    if on("terms") && let Some(spots) = usize::from(w.place).checked_sub(1).and_then(|n| TERMINALS.get(n)) {
        for stand in w.stands().filter(|n| n.name.contains("Inactive Terminal") && spots.iter().any(|at| far(*at, n.at) <= 1.5)) {
            let flash = s.struck.get(&stand.id).filter(|_| is("terms.flash")).map_or(0.0, |at| 1.0 - (w.now.saturating_sub(*at + 250) as f32 / 200.0).clamp(0.0, 1.0));
            let mix = |c: u32| c & 0xFF00_0000 | crate::pen::mix(c, argb("terms.flash_color"), flash) & 0xFF_FFFF;
            let [x, y, z] = stand.at;
            boxed(marks, [x - 0.25, y, z - 0.25], [x + 0.25, y + 1.975, z + 0.25], ["terms.mode", "terms.fill", "terms.line", "terms.width"], &mix);
        }
    }
}
/// An entity's rotation in its frame, when its data ends with it.
pub fn turned(body: &[u8]) -> Option<(u32, u8)> {
    match body {
        [.., 10, 1, turn @ 0..=7, 255] => Some((wire::Body(body).id()?, *turn)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_class_sees_where_to_gyro_until_the_giants() {
        let _alone = crate::tests::alone();
        let mut w = World::default();
        let [berserk, archer] = &GYROS;
        choose(&mut w, berserk, [9, 68, -4]);
        choose(&mut w, berserk, [-2, 68, 60]);
        choose(&mut w, berserk, [0, 68, 0]);
        choose(&mut w, berserk, [0, 68, 0]);
        choose(&mut w, archer, [9, 68, -4]);
        w.records = crate::world::Records::read(&w.records.write());
        assert_eq!(gyros(&w, berserk), [[9, 68, -4], [-2, 68, 60]], "in the order they were chosen");
        assert_eq!(gyros(&w, archer), [[9, 68, -4]]);
        (w.dungeon, w.boss, w.floor) = (true, true, 6);
        w.run.team = vec![crate::run::Mate::default()];
        let shown = |w: &World| to_gyro(w).iter().map(|g| (g.0.class, g.1.len())).collect::<Vec<_>>();
        for (class, told) in [(Class::Mage, vec![]), (Class::Archer, vec![(Class::Archer, 1)]), (Class::Berserk, vec![(Class::Berserk, 2)])] {
            (w.run.team[0].own, w.run.team[0].class) = (true, class);
            assert_eq!(shown(&w), told);
        }
        w.floor = 7;
        assert!(shown(&w).is_empty());
        w.floor = 6;
        let host = crate::tests::Fake::default();
        hear(&mut w, &host, &What::Said(String::new(), "[BOSS] Sadan: ENOUGH!".into()));
        assert!(shown(&w).is_empty());
        hear(&mut w, &host, &What::Left);
        assert_eq!(shown(&w), [(Class::Berserk, 2)], "back for the next run");
    }
    #[test]
    fn melodies_are_read_as_people_write_them() {
        assert_eq!(melody("I ❤ Melody 2/3"), Some(2));
        assert_eq!(melody("melody 66%"), Some(2));
        assert_eq!(melody("melody 75%"), Some(3));
        assert_eq!(melody("Melody (1/7)"), None);
        assert_eq!(melody("hello"), None);
    }
    #[test]
    fn terminals_are_told_as_asked() {
        let _alone = crate::tests::alone();
        let w = World::default();
        assert_eq!(plain(&told(&w, "Steve", Task::Terminal, 6, 7)), "Steve Terminal (6/7)");
        assert_eq!(crate::world::task("Steve completed a device! (3/7)"), Some(("Steve", Task::Device, 3, 7)));
        assert_eq!(crate::world::task("[MVP+] Steve: activated a lever! (3/7)"), None);
    }
    #[test]
    fn frames_say_how_they_are_turned() {
        assert_eq!(turned(&[5, 10, 1, 3, 255]), Some((5, 3)));
        assert_eq!(turned(&[5, 10, 1, 9, 255]), None);
    }
    #[test]
    fn a_section_ends_once_its_gate_does_too() {
        let mut w = World::default();
        (w.dungeon, w.boss, w.floor) = (true, true, 7);
        let host = crate::tests::Fake::default();
        w.hear(&host, "[BOSS] Goldor: Who dares trespass into my domain?");
        for n in 1..=7 {
            w.hear(&host, &format!("Steve activated a terminal! ({n}/7)"));
        }
        assert_eq!(w.section, 1);
        w.hear(&host, "The gate has been destroyed!");
        assert_eq!(w.section, 2);
    }
}
