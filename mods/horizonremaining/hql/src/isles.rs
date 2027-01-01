//! Galatea and Torrhus Canyon: the frequency of the beacons, the puzzles of both temples, the
//! honeyhives and the pots of honeycomb, the Starlyn sisters, and the way to unlock it all.

use crate::data::{Data, brief, plain};
use crate::haul;
use crate::price::Prices;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub type Block = [i32; 3];
pub const GALATEA: &str = "Galatea";
pub const TORRHUS: &str = "Torrhus Canyon";

/// The beacons, each with the island it is on.
pub const BEACONS: [(&str, Block); 2] = [(GALATEA, [-688, 130, 65]), (TORRHUS, [-595, 125, 205])];

/// The menu of a beacon.
pub const TUNES: &str = "Tune Frequency";
/// The colours in the order a click goes through them.
const COLOURS: [&str; 13] = ["magenta", "light_blue", "yellow", "lime", "pink", "cyan", "purple", "blue", "brown", "green", "red", "white", "orange"];
/// The buttons of the colour, the speed and the pitch.
const BUTTONS: [usize; 3] = [46, 48, 50];
const PITCHES: [&str; 3] = ["Low", "Normal", "High"];
/// The pitch heard last: its place among `PITCHES`, from 1.
static BASS: AtomicUsize = AtomicUsize::new(0);
/// A note was played while the menu may be open.
pub fn note(pitch: f32) {
    if let Some(n) = [0.095_238, 0.793_65, 1.492_06].iter().position(|p: &f32| (p - pitch).abs() < 0.03) {
        BASS.store(n + 1, Relaxed);
    }
}
/// What to write on a slot: how many clicks, and whether it is right already.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub slot: usize,
    pub rgb: u32,
    pub text: String,
}
#[derive(Default)]
pub struct Tuner {
    /// Where the pane to follow was, and since when.
    last: Option<(usize, u64)>,
    speed: Option<i32>,
}
/// The speed of a pane that moved after so many ticks.
fn speed(ticks: u64) -> Option<i32> {
    match ticks {
        5..=19 => Some(5),
        20..=29 => Some(4),
        30..=39 => Some(3),
        40..=49 => Some(2),
        50..=70 => Some(1),
        _ => None,
    }
}
impl Tuner {
    pub fn close(&mut self) {
        *self = Self::default();
        BASS.store(0, Relaxed);
    }
    /// Reads the menu: the item's name and the description of each slot.
    pub fn read(&mut self, slots: &[Option<(String, Vec<String>)>], now: u64) -> Vec<Tag> {
        let pane = |from: usize| (from..from + 7).find_map(|n| {
            let id = &slots.get(n)?.as_ref()?.0;
            let colour = id.strip_prefix("minecraft:").unwrap_or(id).strip_suffix("_stained_glass_pane")?;
            Some((n - from, COLOURS.iter().position(|c| *c == colour)?))
        });
        let said = |slot: usize, label: &str| {
            let lines = &slots.get(slot)?.as_ref()?.1;
            lines.iter().find_map(|l| plain(l).trim().strip_prefix(label).map(|r| r.trim().to_owned()))
        };
        let (goal, own) = (pane(10), pane(28));
        if let Some((at, _)) = goal {
            match self.last {
                Some((old, since)) if old != at => {
                    // The game tells of it every 50 ms at best: the last look may be a tick late.
                    self.speed = speed((now.saturating_sub(since) + 25) / 50).or(self.speed);
                    self.last = Some((at, now));
                }
                None => self.last = Some((at, now)),
                _ => {}
            }
        }
        let tag = |slot: usize, by: Option<i32>| {
            let (rgb, text) = match by {
                None => (0xAA_AAAA, "?".to_owned()),
                Some(0) => (0x55_FF55, "OK".to_owned()),
                Some(n) => (if n > 0 { 0xFF_FF55 } else { 0xFF_AA00 }, format!("{n:+}")),
            };
            Tag { slot, rgb, text }
        };
        let colour = goal.zip(own).map(|(goal, own)| turns(own.1, goal.1, COLOURS.len()));
        let own_speed = said(BUTTONS[1], "Current speed:").and_then(|s| s.parse::<i32>().ok());
        let own_pitch = said(BUTTONS[2], "Current pitch:").and_then(|s| PITCHES.iter().position(|p| *p == s));
        let pitch = BASS.load(Relaxed).checked_sub(1).zip(own_pitch).map(|(goal, own)| goal as i32 - own as i32);
        if goal.is_none() && own_speed.is_none() {
            return Vec::new();
        }
        vec![tag(BUTTONS[0], colour), tag(BUTTONS[1], self.speed.zip(own_speed).map(|(goal, own)| goal - own)), tag(BUTTONS[2], pitch)]
    }
}
/// The shortest way round from one place to another, of `count`: forwards, or backwards below zero.
fn turns(from: usize, to: usize, count: usize) -> i32 {
    let count = count as i32;
    let by = (to as i32 - from as i32).rem_euclid(count);
    if by > count / 2 { by - count } else { by }
}

/// The Forest Temple: the arrows on the wall and those of the floor under them, `(wall, floor)`.
pub fn arrows() -> impl Iterator<Item = (Block, Block)> {
    (0..8).flat_map(|n| [([-633 - n, 66, 85], [-633 - n, 59, 76]), ([-633 - n, 65, 85], [-633 - n, 59, 75])])
}
const FACES: [&str; 4] = ["north", "east", "south", "west"];
/// The way a block faces, in its state.
pub fn faces(state: &str) -> Option<usize> {
    let rest = state.split("facing=").nth(1)?;
    FACES.iter().position(|f| rest.starts_with(f))
}
/// How many clicks the arrow of the floor takes: to the right, or to the left below zero.
pub fn clicks(wall: usize, floor: usize) -> i32 {
    // Seen from the wall, the floor lies on its side.
    let wanted = [3, 2, 1, 0][wall];
    turns(floor, wanted, 4)
}
/// The Desert Temple: a pane of the floor, the button of each colour, and what tells it is solved.
pub const GLASS: Block = [-612, 42, 227];
pub const SOLVED: Block = [-612, 47, 233];
pub const BUTTON: [(&str, Block); 12] = [
    ("brown", [-611, 49, 232]), ("red", [-612, 49, 232]), ("orange", [-613, 49, 232]), ("yellow", [-614, 48, 232]), ("lime", [-614, 47, 232]), ("green", [-614, 46, 232]),
    ("cyan", [-613, 45, 232]), ("light_blue", [-612, 45, 232]), ("blue", [-611, 45, 232]), ("purple", [-610, 46, 232]), ("magenta", [-610, 47, 232]), ("pink", [-610, 48, 232]),
];
/// Where each statue is, and where it goes.
pub const STATUES: [(Block, Block); 4] = [([-618, 46, 248], [-616, 46, 248]), ([-607, 46, 249], [-607, 46, 247]), ([-606, 46, 240], [-608, 46, 240]), ([-617, 46, 241], [-617, 46, 239])];
/// The buttons in the order to press them: the rarest colour of the floor first.
pub fn order(counts: &BTreeMap<String, usize>) -> Vec<(usize, Block)> {
    let mut all: Vec<_> = BUTTON.iter().filter_map(|(colour, at)| Some((*counts.get(*colour)?, *at))).collect();
    all.sort_by_key(|b| b.0);
    all.into_iter().enumerate().map(|(n, (_, at))| (n + 1, at)).collect()
}

/// The plants to show: the switch, the block, its colour, and the island they grow on.
pub const PLANTS: [(&str, &str, u32, &str); 4] = [
    ("gal_lumies", "sea_pickle", 0x7C_FC9A, GALATEA),
    ("gal_lilacs", "flowering_azalea", 0xFF_7AE0, GALATEA),
    ("gal_veilshrooms", "crimson_fungus", 0xFF_4A4A, TORRHUS),
    ("gal_hives", "bee_nest", 0xFF_C83D, TORRHUS),
];

/// How long a honeyhive takes to fill again, in seconds.
const REFILL: u64 = 3600;
/// "1h 5m 20s" in seconds.
pub fn lasts(text: &str) -> Option<u64> {
    let mut all = 0;
    for word in text.split_whitespace() {
        let (n, unit) = word.split_at_checked(word.len() - 1)?;
        all += n.parse::<u64>().ok()? * match unit {
            "d" => 86400,
            "h" => 3600,
            "m" => 60,
            "s" => 1,
            _ => return None,
        };
    }
    (all > 0).then_some(all)
}
/// A pot of honeycomb on a tree: its island, where it is, and when its critter comes.
#[derive(Clone, Debug, PartialEq)]
pub struct Pot {
    pub area: String,
    pub at: Block,
    pub ready: u64,
    told: bool,
}
/// The times of the honey, in seconds since 1970.
#[derive(Default)]
pub struct Honey {
    file: String,
    /// When the last honeyhive emptied is full again, and whether the player was told.
    pub refill: Option<u64>,
    pub pots: Vec<Pot>,
}
#[derive(Debug, PartialEq)]
pub enum Ready {
    Hives,
    Pot(String),
}
impl Honey {
    pub fn at(&mut self, file: String, read: impl FnOnce(&str) -> Option<String>) {
        if file == self.file {
            return;
        }
        let text = read(&file).unwrap_or_default();
        *self = Self { file, ..Self::default() };
        for line in text.lines() {
            let parts: Vec<_> = line.split('|').collect();
            let place = |x: &str, y: &str, z: &str| Some([x.parse().ok()?, y.parse().ok()?, z.parse().ok()?]);
            match parts[..] {
                ["hives", at] => self.refill = at.parse().ok(),
                ["pot", area, x, y, z, ready, told] => {
                    if let (Some(at), Ok(ready)) = (place(x, y, z), ready.parse()) {
                        self.pots.push(Pot { area: area.to_owned(), at, ready, told: told == "1" });
                    }
                }
                _ => {}
            }
        }
    }
    pub fn file(&self) -> &str {
        &self.file
    }
    pub fn text(&self) -> String {
        let hives = self.refill.map(|at| format!("hives|{at}"));
        let pots = self.pots.iter().map(|p| format!("pot|{}|{}|{}|{}|{}|{}", p.area, p.at[0], p.at[1], p.at[2], p.ready, u8::from(p.told)));
        hives.into_iter().chain(pots).collect::<Vec<_>>().join("\n")
    }
    /// The name over a pot: "Critter in: 45m 3s"; true when it is a new one, or its time changed much.
    pub fn pot(&mut self, name: &str, area: &str, at: Block, now: u64) -> bool {
        let Some(left) = plain(name).split_once("Critter in: ").and_then(|n| lasts(n.1.trim())) else { return false };
        let ready = now + left;
        let near = |p: &&mut Pot| p.area == area && (0..3).all(|n| (p.at[n] - at[n]).abs() <= 2);
        if let Some(pot) = self.pots.iter_mut().find(near) {
            let moved = pot.ready.abs_diff(ready) > 5;
            (pot.ready, pot.told) = (ready, pot.told && !moved);
            return moved;
        }
        self.pots.push(Pot { area: area.to_owned(), at, ready, told: false });
        true
    }
    /// Hears the chat; true when something changed. `near` is where the player is.
    pub fn hear(&mut self, said: &str, area: &str, near: Block, now: u64) -> bool {
        if said.starts_with("You stick your hand into the honeyhive") {
            self.refill = Some(now + REFILL);
        } else if said.starts_with("QUEEN BEE!") {
            // It is full again at once.
            self.refill = None;
        } else if said.starts_with("HONEY TREE!") {
            let away = |p: &Pot| (0..3).map(|n| i64::from(p.at[n] - near[n]).pow(2)).sum::<i64>();
            let Some(n) = (0..self.pots.len()).filter(|n| self.pots[*n].area == area && self.pots[*n].ready <= now + 30).min_by_key(|n| away(&self.pots[*n])) else { return false };
            self.pots.remove(n);
        } else {
            return false;
        }
        true
    }
    /// What just became ready.
    pub fn due(&mut self, now: u64) -> Vec<Ready> {
        let mut out = Vec::new();
        if self.refill.take_if(|at| *at <= now).is_some() {
            out.push(Ready::Hives);
        }
        for pot in self.pots.iter_mut().filter(|p| !p.told && p.ready <= now) {
            pot.told = true;
            out.push(Ready::Pot(pot.area.clone()));
        }
        // One nobody came for within a day is no more.
        self.pots.retain(|p| p.ready + 86400 > now);
        out
    }
    pub fn lines(&self, now: u64, say: &dyn Fn(&str) -> String) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(at) = self.refill.filter(|at| *at > now) {
            out.push(format!("§6Honeyhives§7: §e{}", crate::hud::clock(at - now)));
        }
        for (n, pot) in self.pots.iter().take(8).enumerate() {
            let left = if pot.ready > now { format!("§e{}", crate::hud::clock(pot.ready - now)) } else { format!("§a{}", say("hql.honey.ready")) };
            out.push(format!("§6Honeycomb {} §8({})§7: {left}", n + 1, pot.area));
        }
        out
    }
}

/// The shops of the Starlyn sisters, and the coupon each takes.
pub const SHOPS: [(&str, &str); 2] = [("Agatha's Shop", "AGATHA_COUPON"), ("Miria's Shop", "MIRIA_COUPON")];
/// What a coupon brings when spent on something: its name, the coins of one coupon, and how many it takes.
#[derive(Clone, Debug, PartialEq)]
pub struct Deal {
    pub name: String,
    pub each: f64,
    pub coupons: f64,
    pub profit: f64,
}
/// A line of a cost: "Agatha's Coupon x25", "25x Agatha's Coupon", "25 Agatha's Coupons" or "1,000 Coins".
fn cost(line: &str) -> Option<(String, f64)> {
    let line = plain(line);
    let line = line.trim();
    let number = |n: &str| n.trim_matches('x').replace(',', "").parse::<f64>().ok();
    if let Some((name, n)) = line.rsplit_once(" x").and_then(|(name, n)| Some((name, number(n)?))) {
        return Some((haul::bare(name), n));
    }
    if let Some((n, name)) = line.split_once(' ').and_then(|(n, name)| Some((number(n)?, name))) {
        return Some((haul::bare(name), n));
    }
    let name = haul::bare(line);
    (!name.is_empty()).then_some((name, 1.0))
}
/// Reads the open shop: what each item brings for a coupon, the best first.
pub fn deals(items: &[(usize, Vec<String>, u32)], data: &Data, prices: &Prices) -> Vec<Deal> {
    deals_by(items, data, prices, &|what| what.contains("Coupon").then_some(1.0))
}
/// The same for what unit counts: how many of it one of a cost's lines is worth.
pub fn deals_by(items: &[(usize, Vec<String>, u32)], data: &Data, prices: &Prices, unit: &dyn Fn(&str) -> Option<f64>) -> Vec<Deal> {
    let mut out = Vec::new();
    for (slot, lines, count) in items {
        if !(9..45).contains(slot) || matches!(slot % 9, 0 | 8) {
            continue;
        }
        let Some(name) = lines.first() else { continue };
        let costs = lines.iter().skip_while(|l| !["Cost", "Costs", "Cost:"].contains(&plain(l).trim())).skip(1).take_while(|l| !plain(l).trim().is_empty()).filter_map(|l| cost(l));
        let (mut coupons, mut paid) = (0.0, 0.0);
        for (what, n) in costs {
            if let Some(each) = unit(&what) {
                coupons += n * each;
            } else if what.starts_with("Coin") {
                paid += n;
            } else {
                paid += haul::price(data, prices, &what) * n;
            }
        }
        let worth = haul::price(data, prices, name) * f64::from((*count).max(1));
        if coupons > 0.0 && worth > 0.0 {
            out.push(Deal { name: name.clone(), each: (worth - paid) / coupons, coupons, profit: worth - paid });
        }
    }
    out.sort_by(|a, b| b.each.total_cmp(&a.each));
    out
}
/// The panel's lines: the item, and what a coupon of it brings.
pub fn deal_lines(deals: &[Deal]) -> Vec<(String, String)> {
    deals.iter().take(16).map(|d| (d.name.clone(), format!("{}{} Coins", if d.each < 0.0 { "§c-" } else { "§6" }, brief(d.each.abs())))).collect()
}

/// What becomes of a message of Agatha's contests: `None` when it is none of them, else what is
/// left of it, or nothing.
pub fn contest(line: &str) -> Option<Option<String>> {
    let said = line.trim();
    let word = |rest: &str, n: usize| rest.split_whitespace().nth(n).unwrap_or("").trim_matches(['!', '.', ',']).to_owned();
    if let Some(rest) = said.strip_prefix("[NPC] Agatha: ") {
        if let Some(rest) = rest.strip_prefix("You reached the ") {
            return Some(Some(format!("§eAgatha§7: §a{} Bracket", word(rest, 0))));
        }
        if let Some(rest) = rest.strip_prefix("You earned a total of ") {
            let best = if rest.contains("PERSONAL BEST") { " §d§lPERSONAL BEST" } else { "" };
            return Some(Some(format!("§eAgatha§7: §b{} points{best}", word(rest, 0))));
        }
        let goes = ["Your previous Personal Best was", "Come see me at", "Keep it up!"].iter().any(|s| rest.starts_with(s));
        return goes.then_some(None);
    }
    if let Some(rest) = said.strip_prefix("PERSONAL BEST: You increased your ") {
        let (what, more) = rest.split_once(" Collection by ")?;
        let by = more.rsplit_once("That's ").map(|m| word(m.1, 0)).unwrap_or_default();
        return Some(Some(format!("§d§lPERSONAL BEST §6{what}§7: §a{} §7(+{by})", word(more, 0))));
    }
    if said.starts_with("Your total ") && said.contains("Sweep is now increased by") {
        return Some(Some(format!("§2∮ Sweep §a+{}", word(said.rsplit_once(" by ")?.1, 0))));
    }
    if let Some(rest) = said.strip_prefix("PERSONAL BEST! You've surpassed your previous record of ") {
        return Some(Some(format!("§d§lPERSONAL BEST§7: §a{}+ {}", word(rest, 0), word(rest, 1))));
    }
    (said == "Keep it up!").then_some(None)
}

/// The quests that open the islands of the forest: whom to see and where, on which island.
pub const QUESTS: [(&str, &str, &str, Block); 5] = [
    ("Foraging Tutorial", "Lumber Jack", "Hub", [-124, 74, -30]),
    ("Into the Woods", "Charlie", "The Park", [-276, 80, -17]),
    ("A Helping Hand", "Kelly", "The Park", [-351, 94, 32]),
    ("The Campfire Cult", "Ryan", "The Park", [-363, 102, -90]),
    ("The Rebuild", "Melody", "The Park", [-412, 109, 70]),
];
/// How a message ends, whom it sends the player to, and where.
const STEPS: [(&str, &str, Block); 11] = [
    ("look for her in the Spruce Woods?", "Kelly", [-312, 81, -9]),
    ("Cult Meeting there RIGHT NOW!", "Campfire", [-361, 90, -15]),
    ("You completed each Trial of Fire! Congratulations!", "Ryan", [-397, 98, -38]),
    ("give my Harp a try!", "Melody's Harp", [-436, 110, -14]),
    ("come back later.", "Molbert", [-435, 110, -13]),
    ("Talk to Molbert", "Molbert", [-467, 120, -42]),
    ("deploy them.", "Traps", [-466, 119, -54]),
    ("Placed trap (1/3)", "Traps", [-449, 120, -64]),
    ("Placed trap (2/3)", "Traps", [-440, 122, -91]),
    ("Placed trap (3/3)", "Molbert", [-467, 120, -43]),
    ("we can still be friends.", "Molbert", [-485, 116, -41]),
];
/// Where a message, or the name over someone, sends the player: whom to see, the island and the place.
pub fn quest(said: &str) -> Option<(&'static str, &'static str, Block)> {
    let said = said.trim();
    let needs = |name: &str| said == format!("You must complete the {name} Quest to use this!") || said == format!("Requires {name} Quest");
    if let Some(quest) = QUESTS.iter().find(|q| needs(q.0)) {
        return Some((quest.1, quest.2, quest.3));
    }
    STEPS.iter().find(|s| said.ends_with(s.0)).map(|s| (s.1, "The Park", s.2))
}
