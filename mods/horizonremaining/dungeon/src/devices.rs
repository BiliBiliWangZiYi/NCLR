//! The devices of the third phase (Simon Says, the arrows, the bow), after NoammAddons' solvers.

use crate::cfg::{Cat, Feature, argb, choice, color, feature, head, is, line, num, on, pick, slide, toggle, words};
use crate::clear::MODES;
use crate::hud::{Element, element};
use crate::mapdraw::share;
use crate::mark::{Marks, Style};
use crate::pen::{HEIGHT, Pen};
use crate::puzzles::frames;
use crate::rooms::{Block, Blocks, Point, is_air};
use crate::text::cut;
use crate::world::{Ground, Target, Task, What, World, block_of, far};
use mod_api::ClientHost;
use std::collections::HashMap;

pub const FEATURES: &[Feature] = &[
    feature(
        Cat::Floor7,
        "simon",
        "Simon Says",
        ["Shows which buttons of the Simon Says to press, in order.", "Montre les boutons du Simon Says à presser, dans l'ordre."],
        &[
            head("HUD"),
            toggle("simon.hud", "Progress Display", true),
            line("simon.format", "Progress Format", "&7SS: {stage}/&a{maxStage}").on("simon.hud"),
            head("Options"),
            toggle("simon.skip", "SS Skip Compatibility", true).tip("Takes it that you skip the first button.", "Suppose que vous sautez le premier bouton."),
            toggle("simon.block", "Block Wrong Clicks", false).tip("Refuses the clicks on another button. Sneak to click anyway.", "Refuse les clics sur un autre bouton. Accroupissez-vous pour cliquer quand même."),
            color("simon.first", "First Color", 0xFF00_FF00, true),
            color("simon.second", "Second Color", 0xFFFF_FF00, true),
            color("simon.third", "Other Color", 0xFFFF_0000, true),
            toggle("simon.outline", "Outline", true),
            toggle("simon.numbers", "Button Numbers", true),
            color("simon.number_color", "Number Color", 0xFFFF_FFFF, false).on("simon.numbers"),
            head("Alerts"),
            toggle("simon.alerts", "Alerts Enabled", true),
            toggle("simon.tell", "SS Break Alert", false).tip("Tells the party when the device is reset.", "Prévient l'équipe quand l'appareil est remis à zéro.").on("simon.alerts"),
            toggle("simon.again", "Send Restart Chat", false).tip("Tells the party when it starts again.", "Prévient l'équipe quand il redémarre.").on("simon.alerts"),
            toggle("simon.ring", "Alert Sound", true).on("simon.alerts"),
            toggle("simon.title", "Show Title", true).on("simon.alerts"),
        ],
    ),
    feature(
        Cat::Floor7,
        "arrows",
        "Arrow Align",
        ["How many clicks each arrow of the third device needs.", "Combien de clics demande chaque flèche du troisième appareil."],
        &[
            pick("arrows.style", "Color Style", 0, &["Dynamic", "Custom"]).tip("Dynamic: coloured by the clicks left.", "Dynamic : coloré selon les clics restants."),
            color("arrows.color", "Text Color", 0xFFFF_FFFF, false).among("arrows.style", &[1]),
            toggle("arrows.block", "Block Wrong Clicks", false).tip("Refuses the clicks on an arrow that is right. Sneak to click anyway.", "Refuse les clics sur une flèche déjà bonne. Accroupissez-vous pour cliquer quand même."),
            toggle("arrows.invert", "Invert Sneak", false).on("arrows.block"),
        ],
    ),
    feature(
        Cat::Floor7,
        "bow",
        "I4 Helper",
        ["The blocks to shoot at the fourth device, and those done.", "Les blocs à viser au quatrième appareil, et ceux déjà faits."],
        &[
            pick("bow.mode", "Mode", 2, MODES),
            slide("bow.width", "Line Width", 2.5, 1.0, 10.0, 0.1, "").among("bow.mode", &[0, 2]),
            toggle("bow.next", "Show Prediction", true).tip("Marks the block likely to come next.", "Marque le bloc qui viendra sans doute ensuite."),
            pick("bow.place", "Highlight Position", 0, &["Blocks", "Panes"]),
            head("Colors"),
            color("bow.target", "Target Color", 0x7F00_FF00, true),
            color("bow.done", "Complete Color", 0xFFFF_0000, true),
            color("bow.next_color", "Prediction Color", 0xFFFF_FF00, true).on("bow.next"),
        ],
    ),
];
pub const HUDS: &[Element] = &[element("simon", "Simon Says Progress", [480.0, 330.0], || on("simon") && is("simon.hud"), simon_hud)];
fn simon_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let stage = if w.phase == 3 && w.all.devices.simon.stage > 0 { w.all.devices.simon.stage } else { sample.then_some(3)? };
    let shown = format!("{}{stage}§7", share(stage as f64, MOST as f64, false));
    let text = words("simon.format").replace("{stage}", &shown).replace("{maxStage}", &MOST.to_string());
    pen.text(&text, [0.0; 2], 0xFFFF_FFFF);
    Some([pen.width(&text), HEIGHT])
}

/// How many buttons the last round asks.
const MOST: usize = 5;
const START: Block = [110, 121, 91];
const CHECK: Block = [110, 120, 93];
fn lamp([x, y, z]: Block) -> bool {
    x == 111 && (120..=123).contains(&y) && (92..=95).contains(&z)
}
#[derive(Default)]
struct Simon {
    /// The buttons left to press, with their numbers.
    left: Vec<(Block, usize)>,
    skipped: bool,
    long: usize,
    stage: usize,
    clicked: Option<u64>,
    began: Option<u64>,
    quiet: u32,
    runs: bool,
    broke: bool,
}
impl Simon {
    fn clear(&mut self) {
        *self = Self { began: self.began, quiet: self.quiet, runs: self.runs, broke: self.broke, ..Self::default() };
    }
    fn lit(&mut self, at: Block, skips: bool) {
        if skips && self.left.len() == 2 && !self.skipped {
            self.left.remove(0);
            self.left.iter_mut().enumerate().for_each(|(n, b)| b.1 = n + 1);
        }
        let button = [at[0] - 1, at[1], at[2]];
        if self.left.iter().all(|b| b.0 != button) {
            self.left.push((button, self.left.len() + 1));
        }
        self.long = self.left.len().min(MOST);
    }
    fn press(&mut self, at: Block, beat: u64) {
        if at == START {
            self.clear();
        } else if let Some(first) = self.left.first() {
            self.clicked = Some(beat);
            if at == first.0 {
                self.left.remove(0);
            } else if self.left.len() == 3 && at == self.left[1].0 {
                self.left.drain(..2);
            }
        }
    }
}

const CORNER: Block = [-2, 120, 75];
/// How each arrow is to be turned, from the bottom up then along: 9 where none is.
const ALIGNED: [[u8; 25]; 9] = [
    [7, 7, 9, 9, 9, 1, 9, 9, 9, 9, 1, 3, 3, 3, 3, 9, 9, 9, 9, 1, 9, 9, 9, 7, 1],
    [9, 9, 7, 7, 5, 9, 7, 1, 9, 5, 9, 9, 9, 9, 9, 9, 7, 5, 9, 1, 9, 9, 7, 7, 1],
    [7, 7, 9, 9, 9, 1, 9, 9, 9, 9, 1, 3, 9, 7, 5, 9, 9, 9, 9, 5, 9, 9, 9, 3, 3],
    [5, 3, 3, 3, 9, 5, 9, 9, 9, 9, 7, 7, 9, 9, 9, 1, 9, 9, 9, 9, 1, 3, 3, 3, 9],
    [5, 3, 3, 3, 3, 5, 9, 9, 9, 1, 7, 7, 9, 9, 1, 9, 9, 9, 9, 1, 9, 7, 7, 7, 1],
    [7, 7, 7, 7, 9, 1, 9, 9, 9, 9, 1, 3, 3, 3, 3, 9, 9, 9, 9, 1, 9, 7, 7, 7, 1],
    [9, 9, 9, 9, 9, 1, 9, 1, 9, 1, 1, 9, 1, 9, 1, 1, 9, 1, 9, 1, 9, 9, 9, 9, 9],
    [9, 9, 9, 9, 9, 1, 3, 3, 3, 3, 9, 9, 9, 9, 1, 7, 7, 7, 7, 1, 9, 9, 9, 9, 9],
    [9, 9, 9, 9, 9, 9, 1, 9, 1, 9, 7, 1, 7, 1, 3, 1, 9, 1, 9, 1, 9, 9, 9, 9, 9],
];
/// The clicks each arrow needs, 0 when it is right; nothing when the frames are of no known sign.
fn clicks(turns: &[u8; 25]) -> Option<[u8; 25]> {
    let sign = ALIGNED.iter().find(|sign| sign.iter().zip(turns).all(|(a, b)| (*a == 9) == (*b == 9)))?;
    Some(std::array::from_fn(|n| if turns[n] == 9 { 0 } else { (8 - turns[n] + sign[n]) % 8 }))
}
fn index([x, y, z]: Block) -> Option<usize> {
    let (up, along) = (y - CORNER[1], z - CORNER[2]);
    (x == CORNER[0] && (0..5).contains(&up) && (0..5).contains(&along)).then_some((up + along * 5) as usize)
}
#[derive(Default)]
struct Arrows {
    /// The number of the frame of each place.
    ids: HashMap<u32, usize>,
    turns: [u8; 25],
    /// When each was clicked: the server takes a while to say so.
    clicked: [u64; 25],
    left: Option<[u8; 25]>,
}

const SHOT: [Block; 9] = [[68, 130, 50], [66, 130, 50], [64, 130, 50], [68, 128, 50], [66, 128, 50], [64, 128, 50], [68, 126, 50], [66, 126, 50], [64, 126, 50]];
#[derive(Default)]
struct Bow {
    done: Vec<Block>,
    target: Option<(Block, Point)>,
    next: Option<(Block, Point)>,
    /// How often each was thought to come next.
    tried: HashMap<Block, u32>,
    told: bool,
}
impl Bow {
    /// Where to aim for a block: between it and one that isn't done yet.
    fn aim(&self, at: Block, coin: bool) -> Point {
        let n = SHOT.iter().position(|b| *b == at).unwrap_or(0);
        let (col, row) = (n % 3, n / 3);
        let done = |n: usize| self.done.contains(&SHOT[n]);
        let (left, right) = (col < 2 && done(n + 1), col > 0 && done(n - 1));
        let x = match col {
            0 => 67.5,
            2 => 65.5,
            _ if right != left => if right { 65.5 } else { 67.5 },
            _ => if coin { 65.5 } else { 67.5 },
        };
        [x, 131.0 - 2.0 * row as f64, 50.0]
    }
    fn guess(&mut self, blocks: &dyn Blocks, last: Block, not: &[Block], seed: u64) -> Option<Block> {
        let mut all: Vec<Block> = SHOT.iter().filter(|b| !self.done.contains(b) && **b != last && !not.contains(b) && blocks.name(**b) == Some("blue_terracotta")).copied().collect();
        if all.iter().any(|b| self.tried.get(b).is_none_or(|n| *n < 2)) {
            all.retain(|b| self.tried.get(b).is_none_or(|n| *n < 2));
        }
        // Two side by side are hit with one arrow.
        let paired: Vec<Block> = all.iter().filter(|b| [-2, 2].iter().any(|x| all.contains(&[b[0] + x, b[1], b[2]]))).copied().collect();
        let from = if paired.is_empty() { all } else { paired };
        let chosen = *from.get(seed as usize % from.len().max(1))?;
        *self.tried.entry(chosen).or_default() += 1;
        Some(chosen)
    }
}
fn at_the_bow([x, y, z]: Point) -> bool {
    (y - 127.0).abs() < 0.5 && (62.0..=65.0).contains(&x) && (34.0..=37.0).contains(&z)
}

#[derive(Default)]
pub struct Devices {
    simon: Simon,
    arrows: Arrows,
    bow: Bow,
    /// How the frames of the fight are turned, as their packets say.
    turns: HashMap<u32, u8>,
}

pub fn read(w: &mut World, _: &dyn ClientHost, name: &str, body: &[u8]) {
    if name == "set_entity_data" && w.seventh() && let Some((id, turn)) = crate::seventh::turned(body) {
        w.all.devices.turns.insert(id, turn);
    }
}
pub fn hear(w: &mut World, host: &dyn ClientHost, what: &What) {
    if *what == What::Left {
        w.all.devices = Devices::default();
        return;
    }
    if !w.seventh() || w.phase != 3 {
        if matches!(what, What::Phase(_)) {
            let turns = std::mem::take(&mut w.all.devices.turns);
            w.all.devices = Devices { turns, ..Devices::default() };
        }
        return;
    }
    let beat = w.beat;
    match what {
        What::Section(1) => {
            w.all.devices.simon = Simon { began: Some(beat), ..Simon::default() };
        }
        What::Beat if w.all.devices.simon.began.is_some() && on("simon") => {
            if let Some(ground) = Ground::of(host) {
                watch_simon(w, &ground);
            }
        }
        What::Block { at, new, .. } if lamp(*at) && *new == "sea_lantern" => w.all.devices.simon.lit(*at, is("simon.skip")),
        What::Block { at: CHECK, new, .. } => {
            let simon = &mut w.all.devices.simon;
            if is_air(new) {
                simon.long = 0;
            } else if *new == "stone_button" {
                simon.stage = simon.stage.max(simon.long);
                simon.skipped = true;
            }
        }
        What::Use { at, name } | What::Punch { at, name } if *name == "stone_button" || *at == START => w.all.devices.simon.press(*at, beat),
        What::Task { section: 1, task: Task::Device, who } if on("simon") => {
            let there = w.near.iter().find(|n| n.kind == "player" && n.name == *who).is_some_and(|n| far(n.at, [110.5, 121.5, 93.5]) <= 5.0) || *who == w.own && far(w.feet, [110.5, 121.5, 93.5]) <= 5.0;
            if there && let Some(began) = w.all.devices.simon.began {
                w.all.devices.simon = Simon::default();
                w.out.tell(format!("&bSimon Says Took §e{}s&b to complete!", cut((beat - began) as f64 / 20.0, 2)));
            }
        }
        What::Task { task: Task::Device, who, .. } if w.place == 4 && *who == w.own => shot_all(w),
        What::Block { at, old, new } if w.place == 4 && SHOT.contains(at) => {
            if let Some(ground) = Ground::of(host) {
                shoot(&mut w.all.devices.bow, &ground, *at, old, new, beat);
            }
        }
        What::Hit(id) => {
            let now = w.now;
            let arrows = &mut w.all.devices.arrows;
            if let Some(n) = arrows.ids.get(id).copied().filter(|n| arrows.turns[*n] != 9) {
                arrows.clicked[n] = now;
                arrows.turns[n] = (arrows.turns[n] + 1) % 8;
                arrows.left = clicks(&arrows.turns);
            }
        }
        What::Tick => {
            if on("arrows") {
                follow_arrows(w);
            }
            if w.place == 4 && on("bow") {
                if !at_the_bow(w.feet) {
                    let told = w.all.devices.bow.told;
                    w.all.devices.bow = Bow { told, ..Bow::default() };
                } else if !w.all.devices.bow.told && w.stands().any(|s| s.name.ends_with("Active") && far(s.at, w.feet) < 6.0) {
                    shot_all(w);
                }
            }
        }
        _ => {}
    }
}
fn watch_simon(w: &mut World, blocks: &dyn Blocks) {
    let grid = |x: i32| (120..=123).flat_map(move |y| (92..=95).map(move |z| [x, y, z]));
    let alerts = is("simon.alerts");
    let simon = &mut w.all.devices.simon;
    simon.quiet = simon.quiet.saturating_sub(1);
    if grid(111).any(|at| blocks.name(at).is_some_and(|n| n != "obsidian")) {
        simon.quiet = 12;
        simon.runs = true;
        if std::mem::take(&mut simon.broke) && alerts {
            if is("simon.again") {
                w.out.party("SS Started Again!");
            }
            if is("simon.title") {
                w.out.title("§a§l§nSS Started!", "", 2.0);
            }
        }
    } else if simon.quiet == 0 && simon.runs && grid(110).all(|at| blocks.name(at).is_some_and(is_air)) {
        simon.runs = false;
        simon.broke = true;
        simon.clear();
        if alerts {
            if is("simon.ring") {
                w.out.sound("minecraft:block.anvil.land", 5.0, 0.0);
            }
            if is("simon.title") {
                w.out.title("§c§l§nSS BROKE!", "", 2.0);
            }
            if is("simon.tell") {
                w.out.party("SS Broke!");
            }
        }
    }
}
fn follow_arrows(w: &mut World) {
    if far(w.feet, CORNER.map(f64::from)) > 14.2 {
        w.all.devices.arrows = Arrows::default();
        return;
    }
    let known = frames();
    let devices = &mut w.all.devices;
    let arrows = &mut devices.arrows;
    let mut turns = [9; 25];
    arrows.ids.clear();
    for frame in w.near.iter().filter(|n| n.kind == "item_frame") {
        let Some(n) = index(block_of(frame.at)) else { continue };
        if !known.iter().any(|k| k.id == frame.id && k.arrow) {
            continue;
        }
        arrows.ids.insert(frame.id, n);
        turns[n] = if w.now < arrows.clicked[n] + 1000 && arrows.turns[n] != 9 { arrows.turns[n] } else { devices.turns.get(&frame.id).copied().unwrap_or(0) };
    }
    if arrows.turns != turns || arrows.left.is_none() {
        arrows.turns = turns;
        arrows.left = clicks(&turns).filter(|_| !arrows.ids.is_empty());
    }
}
fn shoot(bow: &mut Bow, blocks: &dyn Blocks, at: Block, old: &str, new: &str, seed: u64) {
    if old == "emerald_block" && new == "blue_terracotta" {
        if !bow.done.contains(&at) {
            bow.done.push(at);
        }
    } else if new != "emerald_block" {
        return;
    }
    let coin = seed % 2 == 0;
    let aim = bow.aim(at, coin);
    bow.target = Some((at, aim));
    let mut not = Vec::new();
    bow.next = None;
    for n in 0..4 {
        let Some(next) = bow.guess(blocks, at, &not, seed / 2 + n) else { break };
        let there = bow.aim(next, coin);
        bow.next = Some((next, there));
        if there != aim {
            break;
        }
        not.push(next);
    }
}
fn shot_all(w: &mut World) {
    if !on("bow") || std::mem::replace(&mut w.all.devices.bow.told, true) {
        return;
    }
    let left = SHOT.len() - w.all.devices.bow.done.len();
    w.out.title("&aCompleted Device!", &if left < 9 { format!("&ePredicted: {left}/9") } else { String::new() }, 2.0);
}

/// Whether a click is refused.
pub fn stops(w: &World, host: &dyn ClientHost, target: &Target) -> bool {
    if !w.seventh() || w.phase != 3 {
        return false;
    }
    let sneaks = || host.local_player().is_some_and(|p| p.entity().is_crouching(host).unwrap_or(false));
    match target {
        Target::Block { at, name, .. } if *name == "stone_button" && *at != START && on("simon") => {
            let simon = &w.all.devices.simon;
            let Some(first) = simon.left.first() else { return false };
            simon.clicked == Some(w.beat) || *at != first.0 && is("simon.block") && !sneaks()
        }
        Target::Entity(id) if on("arrows") && is("arrows.block") => {
            let arrows = &w.all.devices.arrows;
            let right = arrows.ids.get(id).zip(arrows.left).is_some_and(|(n, left)| left[*n] == 0);
            right && sneaks() == is("arrows.invert")
        }
        _ => false,
    }
}
pub fn mark(w: &World, host: &dyn ClientHost, marks: &mut Marks) {
    if !w.seventh() || w.phase != 3 {
        return;
    }
    let devices = &w.all.devices;
    if on("simon") && !devices.simon.left.is_empty() {
        let ground = Ground::of(host);
        let style = if is("simon.outline") { Style::BOTH } else { Style::FACES };
        for (n, (at, _)) in devices.simon.left.iter().enumerate() {
            let pressed = ground.as_ref().is_some_and(|g| g.name(*at) == Some("stone_button") && g.property(*at, "powered").as_deref() == Some("true"));
            let [x, y, z] = at.map(f64::from);
            let deep = if pressed { 0.0625 } else { 0.125 };
            marks.bounds([x + 1.0 - deep, y + 0.375, z + 0.3125], [x + 1.0, y + 0.625, z + 0.6875], argb(["simon.first", "simon.second", "simon.third"][n.min(2)]), style);
            if is("simon.numbers") {
                marks.text_in(&devices.simon.left[n].1.to_string(), [x + 0.8, y + 0.6, z + 0.5], argb("simon.number_color"), 1.0);
            }
        }
    }
    if on("arrows") && let Some(left) = &devices.arrows.left {
        for (n, clicks) in left.iter().enumerate().filter(|c| *c.1 > 0) {
            let tint = match clicks {
                _ if choice("arrows.style") == 1 => argb("arrows.color"),
                1..=2 => 0xFF00_FF00,
                3..=4 => 0xFFFF_C800,
                _ => 0xFFFF_0000,
            };
            let [x, y, z] = CORNER.map(f64::from);
            marks.text_in(&clicks.to_string(), [x + 0.5, y + (n % 5) as f64 + 0.6, z + (n / 5) as f64 + 0.5], tint, 1.0);
        }
    }
    if on("bow") && w.place == 4 && let Some((target, aim)) = devices.bow.target {
        let shown = |at: Block, aim: Point| if choice("bow.place") == 0 { at } else { block_of([aim[0], aim[1] - 1.0, aim[2]]) };
        let style = Style { mode: choice("bow.mode"), width: num("bow.width") as f32 };
        let mut boxed = |at: Block, tint: u32| {
            let low = at.map(f64::from);
            marks.bounds(low, low.map(|n| n + 1.0), tint, style);
        };
        boxed(shown(target, aim), argb("bow.target"));
        devices.bow.done.iter().for_each(|at| boxed(*at, argb("bow.done")));
        if is("bow.next") && let Some((next, aim)) = devices.bow.next.filter(|n| n.0 != target) {
            boxed(shown(next, aim), argb("bow.next_color"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simon_is_followed() {
        let mut simon = Simon::default();
        simon.lit([111, 120, 92], true);
        simon.lit([111, 121, 93], true);
        // The third says the first was skipped.
        simon.lit([111, 122, 94], true);
        assert_eq!(simon.left, [([110, 121, 93], 1), ([110, 122, 94], 2)]);
        simon.press([110, 122, 94], 5);
        assert_eq!((simon.left.len(), simon.clicked), (2, Some(5)));
        simon.press([110, 121, 93], 6);
        assert_eq!(simon.left, [([110, 122, 94], 2)]);
    }
    #[test]
    fn arrows_count_their_clicks() {
        let mut turns = ALIGNED[7];
        assert_eq!(clicks(&turns), Some([0; 25]));
        turns[5] = 3;
        assert_eq!(clicks(&turns).unwrap()[5], 6);
        turns[0] = 1;
        assert_eq!(clicks(&turns), None);
        assert_eq!((index([-2, 121, 76]), index([-2, 125, 76]), index([-1, 121, 76])), (Some(6), None, None));
        // Two signs with the same places would be mistaken for each other.
        for (n, a) in ALIGNED.iter().enumerate() {
            assert!(ALIGNED[n + 1..].iter().all(|b| a.iter().zip(b).any(|(a, b)| (*a == 9) != (*b == 9))));
        }
    }
    #[test]
    fn the_bow_aims_between_two() {
        struct Blue;
        impl Blocks for Blue {
            fn name(&self, _: Block) -> Option<&'static str> {
                Some("blue_terracotta")
            }
            fn loaded(&self, _: i32, _: i32) -> bool {
                true
            }
        }
        let mut bow = Bow::default();
        shoot(&mut bow, &Blue, SHOT[0], "blue_terracotta", "emerald_block", 3);
        assert_eq!(bow.target, Some((SHOT[0], [67.5, 131.0, 50.0])));
        shoot(&mut bow, &Blue, SHOT[0], "emerald_block", "blue_terracotta", 3);
        assert_eq!(bow.done, [SHOT[0]]);
        assert_eq!(bow.aim(SHOT[1], true)[0], 65.5);
        assert!(bow.next.is_some_and(|n| n.0 != SHOT[0]));
    }
}
