//! The trees: how far the one being cut is, how many logs an axe will cut from it, what the chat
//! tells of the Sweep, and the gifts of the trees.

use crate::cracks;
use crate::data::{long, plain};
use crate::haul::{bar, bare};
use std::collections::{BTreeSet, VecDeque};

type Block = [i32; 3];
type Point = [f64; 3];

/// "FIG TREE 42%": the tree and how much of it is cut.
pub fn progress(name: &str) -> Option<(String, u32)> {
    let name = plain(name);
    let at = name.find(" TREE")?;
    let kind = name[..at].split_whitespace().next_back()?;
    let kind = kind.trim_matches(|c: char| !c.is_ascii_alphabetic());
    let part = name[at..].split('%').next()?.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    let (first, rest) = kind.split_at_checked(1)?;
    Some((format!("{first}{} Tree", rest.to_lowercase()), part))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wood {
    Fig,
    Mangrove,
    Helix,
    /// Those of the Hub and of the Park.
    Plain,
}
/// The Sweep from which one more log of the tree is cut.
const FIG: [u32; 20] = [7, 9, 11, 16, 21, 26, 34, 42, 50, 62, 74, 86, 102, 118, 134, 154, 174, 194, 214, 234];
const MANGROVE: [u32; 20] = [50, 55, 60, 75, 90, 105, 130, 155, 180, 230, 280, 330, 405, 480, 555, 655, 755, 855, 955, 1055];
const HELIX: [u32; 20] = [150, 160, 170, 200, 230, 260, 320, 380, 440, 540, 640, 740, 890, 1040, 1190, 1390, 1590, 1790, 1990, 2190];
/// The tree the block `name` belongs to, in `area`.
pub fn wood(name: &str, area: &str) -> Option<Wood> {
    let log = |kind: &str| name.strip_prefix(kind).is_some_and(|end| matches!(end, "_log" | "_wood"));
    match area {
        "Galatea" if log("stripped_spruce") => Some(Wood::Fig),
        "Galatea" if log("mangrove") => Some(Wood::Mangrove),
        "Torrhus Canyon" if log("stripped_birch") || log("stripped_mangrove") => Some(Wood::Helix),
        "Hub" if log("oak") => Some(Wood::Plain),
        "The Park" if name.ends_with("_log") || name.ends_with("_wood") => Some(Wood::Plain),
        _ => None,
    }
}
/// How many logs one hit cuts.
pub fn logs(wood: Wood, sweep: f64) -> usize {
    let steps = match wood {
        Wood::Fig => &FIG,
        Wood::Mangrove => &MANGROVE,
        Wood::Helix => &HELIX,
        Wood::Plain => return (1.0 + sweep.max(0.0)).min(36.0) as usize,
    };
    steps.iter().filter(|n| f64::from(**n) <= sweep).count()
}
/// The logs cut with the one at `at`: the nearest that touch it, by a corner or more.
pub fn cut(at: Block, most: usize, same: &dyn Fn(Block) -> bool) -> Vec<Block> {
    let (mut out, mut seen, mut next) = (Vec::new(), BTreeSet::from([at]), VecDeque::from([at]));
    while let Some(at) = next.pop_front() {
        if out.len() >= most {
            break;
        }
        out.push(at);
        let around = (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [at[0] + x, at[1] + y, at[2] + z])));
        for near in around {
            if seen.insert(near) && same(near) {
                next.push_back(near);
            }
        }
    }
    out
}
/// How far an axe flies.
const FLIES: f64 = 50.0;
/// The block an axe thrown from `eye` hits.
pub fn throw(eye: Point, look: Point, pitch: f32, solid: &dyn Fn(Block) -> bool) -> Option<Block> {
    let a = (f64::from(pitch) / 90.0).abs().min(1.0);
    let falls = (1.0 - a) * (2.65 + 2.51827 * a - 2.43475 * a * a + 1.22748 * a * a * a) / 1000.0;
    let mut last = None;
    for step in 0..=(FLIES / 0.25) as u32 {
        let away = f64::from(step) * 0.25;
        let at: Point = std::array::from_fn(|n| eye[n] + look[n] * away - if n == 1 { falls * away * away } else { 0.0 });
        let block = at.map(|n| n.floor() as i32);
        if last != Some(block) {
            if solid(block) {
                return Some(block);
            }
            last = Some(block);
        }
    }
    None
}
/// The Sweep the player list tells: "Sweep: ∮312.5".
pub fn sweep(line: &str) -> Option<f64> {
    let rest = line.trim().strip_prefix("Sweep:")?;
    rest.trim().trim_matches(|c: char| !c.is_ascii_digit()).replace(',', "").parse().ok()
}

/// What the chat tells of the last hit on a tree.
#[derive(Default)]
pub struct Details {
    pub sweep: String,
    pub tree: String,
    pub tough: String,
    pub logs: String,
    /// What made it less, and by how much.
    pub less: Vec<(String, String)>,
    pub at: u64,
    open: bool,
}
/// What is to become of a message that was read.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// It is none of these.
    Other,
    /// It is a part of one, that goes.
    Some,
    /// The last part: all of it in one line.
    Last(String),
}
impl Details {
    pub fn hear(&mut self, flat: &str, now: u64) -> Part {
        let line = plain(flat);
        let said = line.trim();
        if let Some(rest) = said.strip_prefix("Sweep Details:") {
            let sweep = rest.trim().trim_end_matches("Sweep").trim().trim_matches(|c: char| !c.is_ascii_digit());
            *self = Self { sweep: sweep.to_owned(), at: now, open: true, ..Self::default() };
            return Part::Some;
        }
        if !self.open || now.saturating_sub(self.at) > 1500 {
            self.open = false;
            return Part::Other;
        }
        let logs = |rest: &str| rest.split(" Logs").next().and_then(|r| r.split_whitespace().next_back()).map(str::to_owned);
        if let Some((tree, rest)) = said.split_once(" Toughness: ") {
            (self.tree, self.tough) = (tree.to_owned(), rest.split_whitespace().next().unwrap_or("").to_owned());
            self.logs = logs(rest).unwrap_or_default();
        } else if let Some((why, rest)) = said.split_once(": ").filter(|s| s.1.contains("% Sweep ")) {
            self.less.push((why.to_owned(), rest.split_whitespace().next().unwrap_or("").to_owned()));
            self.logs = logs(rest).unwrap_or_default();
        } else {
            return Part::Other;
        }
        // Green, the count is the last one.
        if !self.logs.is_empty() && flat.contains(&format!("§a{}", self.logs)) {
            self.open = false;
            return Part::Last(self.line());
        }
        Part::Some
    }
    fn whys(&self) -> String {
        self.less.iter().map(|(why, by)| format!("§c{why} {by}")).collect::<Vec<_>>().join("§7, ")
    }
    fn line(&self) -> String {
        let less = if self.less.is_empty() { String::new() } else { format!(" §7({}§7)", self.whys()) };
        format!("§2∮ Sweep §a{}§7 - §6{}§7: §a{} Logs{less}", self.sweep, self.tree, self.logs)
    }
    /// The block over the world, for a while after a hit.
    pub fn lines(&self, now: u64) -> Vec<String> {
        if self.logs.is_empty() || now.saturating_sub(self.at) > 10_000 {
            return Vec::new();
        }
        let mut out = vec![format!("§2§l∮ Sweep §a{}", self.sweep), format!("§6{} §7({}) : §a{} Logs", self.tree, self.tough, self.logs)];
        out.extend(self.less.iter().map(|(why, by)| format!("§c{why} {by}")));
        out
    }
}

/// A tree that fell whole: what to write large, and under it.
pub fn timber(said: &str) -> Option<(String, String)> {
    let (title, rest) = said.trim().split_once('!')?;
    let known = matches!(title, "TIMBER" | "PETALFALL" | "WOODPECKER");
    (known || rest.contains("You felled the entire")).then(|| (format!("{title}!"), rest.trim().to_owned()))
}

/// The gift of a tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gift {
    pub tree: String,
    pub part: String,
    pub rewards: u32,
    /// The rare ones, as the chat has them.
    pub bonus: Vec<String>,
    pub items: Vec<(String, i64)>,
    at: u64,
    more: bool,
}
impl Gift {
    pub fn line(&self, say: &dyn Fn(&str) -> String) -> String {
        let bonus: String = self.bonus.iter().map(|b| format!(" §7+ {b}")).collect();
        format!("§2§l{} §a{}§7: {}", self.tree, self.part, say("hql.gift.rewards").replace("{}", &format!("§a{}§7", self.rewards))) + &bonus
    }
}
#[derive(Default)]
pub struct Gifts {
    /// A bar that may be the first line of one, and when it came.
    bar: Option<(String, u64)>,
    open: Option<Gift>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    Other,
    Some,
    Whole(Gift),
    /// The bar that was kept has to be given back, before the message that came.
    Back(String),
}
/// A reward: "Forest Essence x4", or "Signal Enhancer (0.4%)".
pub fn reward(line: &str) -> Option<(String, i64)> {
    let line = plain(line);
    let line = line.trim();
    let (name, chance) = match line.rsplit_once(" (") {
        Some((name, end)) if end.ends_with("%)") => (name.trim(), true),
        _ => (line, false),
    };
    if name.contains("Experience") {
        return None;
    }
    let (name, n) = match name.rsplit_once(" x") {
        Some((name, n)) => (name, n.replace(',', "").parse().ok()?),
        None if chance => (name, 1),
        None => return None,
    };
    Some((bare(name), n)).filter(|r| !r.0.is_empty() && r.1 > 0)
}
impl Gifts {
    /// Hears a message; `over` is what it shows under the pointer.
    pub fn hear(&mut self, flat: &str, over: &[String], now: u64) -> Told {
        let line = plain(flat);
        let said = line.trim();
        self.open.take_if(|gift| now.saturating_sub(gift.at) > 3000);
        if bar(said) {
            if let Some(gift) = self.open.take() {
                return Told::Whole(gift);
            }
            if !flat.trim_start().starts_with("§2§l▬") {
                return Told::Other;
            }
            return match self.bar.replace((flat.to_owned(), now)) {
                Some((old, _)) => Told::Back(old),
                None => Told::Some,
            };
        }
        if let Some((bar, _)) = self.bar.take() {
            if said != "TREE GIFT" {
                return Told::Back(bar);
            }
            self.open = Some(Gift { at: now, ..Gift::default() });
            return Told::Some;
        }
        let Some(gift) = &mut self.open else { return Told::Other };
        if let Some(rest) = said.strip_prefix("You helped cut ") {
            let (part, tree) = rest.split_once(" of the ").unwrap_or((rest, ""));
            (gift.part, gift.tree) = (part.to_owned(), tree.trim_end_matches('.').to_owned());
        } else if let Some(n) = said.strip_prefix('+').and_then(|r| r.split_once(" reward")).and_then(|r| r.0.replace(',', "").parse().ok()) {
            gift.rewards = n;
            gift.items.extend(over.iter().flat_map(|o| o.lines()).filter_map(reward));
        } else if said == "BONUS GIFT" {
            gift.more = true;
        } else if !said.is_empty() && (gift.more || said.ends_with("fell from the Tree!")) {
            gift.bonus.push(flat.trim().to_owned());
            gift.items.extend(reward(flat));
        }
        Told::Some
    }
    /// A bar nothing came after.
    pub fn late(&mut self, now: u64) -> Option<String> {
        self.bar.take_if(|b| now.saturating_sub(b.1) > 300).map(|b| b.0)
    }
}

/// The block that tells how far the tree is; `others`: who else cuts it.
pub fn progress_lines(tree: &str, part: u32, others: &str, short: bool) -> Vec<String> {
    let colour = match part {
        0..=39 => 'c',
        40..=79 => 'e',
        _ => 'a',
    };
    let mut out = vec![format!("§6{tree} §{colour}{}%", long(f64::from(part)))];
    if !short {
        let full = (part.min(100) / 5) as usize;
        out.push(format!("§a{}§8{}", "|".repeat(full), "|".repeat(20 - full)));
        if !others.is_empty() {
            out.push(format!("§7{others}"));
        }
    }
    out
}
/// Whether an axe can be thrown, by its description.
pub fn throws(id: &str, lines: &[String]) -> bool {
    id == "HELIX_CHOPPER" || lines.iter().skip(1).any(|l| plain(l).to_lowercase().contains("throw"))
}
pub fn axe(id: &str) -> bool {
    id.ends_with("_AXE") && !id.contains("HUNTAXE") || matches!(id, "HELIX_CHOPPER" | "TREECAPITATOR_AXE")
}
/// The name of the block a state is of.
pub fn block(state: &str) -> &str {
    cracks::name(state)
}