//! Hunting: the shards the chat tells of, the one the player is after, where the hidden creatures
//! may be, and the Critter Safari.

use crate::data::plain;
use crate::shards::{self, ALL};
use std::collections::BTreeSet;

pub type Block = [i32; 3];
pub type Point = [f64; 3];

/// The shards a message says were gained, how many, and whether they were fused.
#[derive(Clone, Debug, PartialEq)]
pub struct Gain {
    pub name: String,
    pub n: i64,
    pub fused: bool,
}
fn count(word: &str) -> Option<i64> {
    word.strip_prefix('x').or_else(|| word.strip_suffix('x'))?.replace(',', "").parse().ok()
}
pub fn gain(line: &str) -> Option<Gain> {
    let line = plain(line);
    let said = line.trim();
    // Someone else's words start with their name.
    let known = ["You caught ", "GOOD CATCH!", "GREAT CATCH!", "OUTSTANDING CATCH!", "LOOT SHARE", "FUSION!", "CHARM!", "SALT!", "You received ", "NAGA!"];
    if !known.iter().any(|k| said.starts_with(k)) {
        return None;
    }
    let fused = said.starts_with("FUSION!");
    if let Some(rest) = said.split(" charmed ").nth(1) {
        let (name, more) = rest.split_once(" and captured ")?;
        let name = name.trim_start_matches("a ").trim_start_matches("an ");
        let n = more.split_whitespace().find_map(|w| w.replace(',', "").parse().ok()).unwrap_or(1);
        return Some(Gain { name: name.trim().to_owned(), n, fused });
    }
    let at = said.find(" Shard")?;
    let start = ["You caught ", "You received ", "You obtained ", "received "].iter().filter_map(|k| said[..at].rfind(k).map(|n| n + k.len())).max()?;
    let mut name = said[start..at].trim();
    let mut n = None;
    if let Some((first, rest)) = name.split_once(' ') {
        if matches!(first, "a" | "an") {
            name = rest;
        } else if let Some(many) = count(first) {
            (name, n) = (rest, Some(many));
        }
    }
    let after = said[at..].split_whitespace().nth(1).map(|w| w.trim_end_matches(['!', '.']));
    let n = n.or_else(|| after.and_then(count)).unwrap_or(1);
    (!name.is_empty()).then(|| Gain { name: name.to_owned(), n, fused })
}

/// The shard the player is after.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Goal {
    pub name: String,
    pub want: i64,
    pub have: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Stop,
    Help,
    Want(Goal),
}
/// `/hql shard Bal 48` and `/hql shard stop`.
pub fn order(command: &str) -> Option<Order> {
    let command = command.trim().trim_start_matches('/');
    let mut words = command.split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("hql") || !words.next()?.eq_ignore_ascii_case("shard") {
        return None;
    }
    let mut words: Vec<_> = words.collect();
    if words.len() == 1 && words[0].eq_ignore_ascii_case("stop") {
        return Some(Order::Stop);
    }
    let want = words.last().and_then(|w| w.trim_start_matches('x').replace(',', "").parse::<i64>().ok()).filter(|n| (1..1_000_000).contains(n));
    if want.is_some() {
        words.pop();
    }
    let name = words.join(" ");
    let shard = ALL.iter().find(|s| s.name.trim_end_matches(" Shard").eq_ignore_ascii_case(name.trim_end_matches(" Shard")) || s.attribute.eq_ignore_ascii_case(&name));
    Some(shard.map_or(Order::Help, |s| Order::Want(Goal { name: s.name.trim_end_matches(" Shard").to_owned(), want: want.unwrap_or(1), have: 0 })))
}
impl Goal {
    pub fn read(text: &str) -> Option<Self> {
        let mut parts = text.trim().split('|');
        Some(Self { name: parts.next()?.to_owned(), want: parts.next()?.parse().ok()?, have: parts.next()?.parse().ok()? }).filter(|g| !g.name.is_empty())
    }
    pub fn text(&self) -> String {
        format!("{}|{}|{}", self.name, self.want, self.have)
    }
    /// Counts those gained; true when that was the last one.
    pub fn count(&mut self, gain: &Gain) -> bool {
        if !gain.name.eq_ignore_ascii_case(&self.name) {
            return false;
        }
        let before = self.have;
        self.have += gain.n;
        before < self.want && self.have >= self.want
    }
    pub fn line(&self) -> String {
        let colour = if self.have >= self.want { 'a' } else { 'e' };
        let name = ALL.iter().find(|s| s.name.trim_end_matches(" Shard") == self.name).map_or(self.name.as_str(), |s| s.short());
        format!("{name}§7: §{colour}{}§7/§a{}", self.have, self.want)
    }
}
/// Which slots of the Hunting Box hold enough to bring their attribute to its most.
pub fn ready(slots: &[Option<Vec<String>>], missing: &dyn Fn(usize) -> Option<u32>) -> Vec<usize> {
    let enough = |lines: &Vec<String>| shards::held(lines).is_some_and(|(n, own)| missing(n).is_some_and(|m| m > 0 && own >= m));
    slots.iter().enumerate().filter(|(_, l)| l.as_ref().is_some_and(enough)).map(|(n, _)| n).collect()
}

/// Where the Hideonleaves of Galatea and the Hideonsuns of Torrhus Canyon may be.
const LEAVES: [Block; 51] = [
    [-699, 121, 18], [-602, 114, 14], [-590, 114, 38], [-712, 120, 82], [-618, 97, 95], [-622, 119, 40], [-705, 95, 77], [-745, 120, -14], [-761, 120, -15], [-670, 115, -77], [-559, 125, 78],
    [-634, 116, 54], [-742, 115, -42], [-719, 97, 25], [-707, 118, 63], [-699, 113, -68], [-693, 120, 86], [-595, 114, 23], [-677, 121, 63], [-676, 132, -77], [-533, 122, 41], [-582, 98, 58],
    [-562, 109, 18], [-541, 115, -32], [-550, 117, -33], [-610, 114, -36], [-630, 117, -39], [-672, 116, -72], [-668, 119, 86], [-632, 90, 42], [-561, 122, -3], [-542, 123, -13], [-676, 127, -61],
    [-666, 89, 48], [-727, 95, 29], [-603, 100, 21], [-593, 96, 39], [-625, 97, 63], [-660, 98, 63], [-688, 96, 56], [-550, 120, -4], [-593, 96, 83], [-593, 97, 91], [-698, 103, 32],
    [-612, 104, -7], [-578, 128, 24], [-589, 124, -52], [-595, 121, -46], [-582, 119, -47], [-536, 123, 70], [-597, 114, -39],
];
const SUNS: [Block; 28] = [
    [-622, 123, 277], [-550, 98, 184], [-731, 92, 293], [-757, 93, 225], [-671, 122, 268], [-565, 116, 183], [-620, 132, 176], [-616, 145, 186], [-661, 122, 167], [-541, 131, 209], [-731, 98, 156],
    [-691, 116, 213], [-679, 94, 209], [-676, 95, 278], [-533, 103, 255], [-670, 124, 151], [-660, 122, 179], [-724, 132, 180], [-670, 91, 232], [-631, 115, 257], [-631, 94, 277], [-587, 100, 289],
    [-596, 99, 248], [-541, 104, 204], [-739, 111, 235], [-738, 92, 196], [-712, 95, 298], [-718, 92, 206],
];
/// The way from one of these places to the next.
#[derive(Default)]
pub struct Tour {
    done: BTreeSet<Block>,
    pub next: Option<Block>,
}
impl Tour {
    pub fn places(area: &str) -> &'static [Block] {
        match area {
            crate::isles::GALATEA => &LEAVES,
            crate::isles::TORRHUS => &SUNS,
            _ => &[],
        }
    }
    /// The next place, once none is left at the one the player came to; `there` are the shulkers near.
    pub fn follow(&mut self, area: &str, feet: Point, there: &[Point]) {
        let far = |at: Block, from: Point| crate::souls::far(at.map(|n| f64::from(n) + 0.5), from);
        if let Some(at) = self.next && far(at, feet) < 10.0 && there.iter().all(|s| far(at, *s) > 3.0) {
            self.done.insert(at);
            self.next = None;
        }
        if self.next.is_none() {
            let places = Self::places(area);
            if places.iter().all(|p| self.done.contains(p)) {
                self.done.clear();
            }
            self.next = places.iter().copied().filter(|p| !self.done.contains(p)).min_by(|a, b| far(*a, feet).total_cmp(&far(*b, feet)));
        }
    }
}

/// The biomes of the Critter Safari: their name, colour code, where their name is written, and their critters.
pub const BIOMES: [(&str, char, u32, Point, &[&str]); 4] = [
    ("Cavern", '6', 0xFF_AA00, [-72.6, 66.5, 23.9], &["Cavernfish", "Flitter", "Shyworm", "Driftling", "Chuckwalla", "Rockmite", "Scrappy", "Snoozle", "Gemzie"]),
    ("Forest", '2', 0x00_AA00, [-27.1, 67.0, 22.8], &["Foxtrot", "Honeybug", "Hideonfloor", "Treefrog", "Woodchucker", "Fluffling", "Bluebird", "Parakeet", "Macaw"]),
    ("Haunted", '5', 0xAA_00AA, [-25.5, 67.0, -23.2], &["Solsnatcher", "Bloodbat", "Litterbug", "Areita", "Duplico", "Gazer", "Hideonwall", "Gimmiegold", "Hideyho", "Doomspiral"]),
    ("Icy", '9', 0x55_55FF, [-73.3, 66.0, -23.4], &["Strongarm", "Polaris", "Billygoat", "Tepid", "Nozzlenose", "Mantis Shrimp", "Shuddersquid", "Troodon", "Wumpa"]),
];
/// Whether an island is the Critter Safari.
pub fn safari(area: &str) -> bool {
    area.contains("Safari")
}
/// The biome a line of the scoreboard names.
pub fn biome(row: &str) -> Option<usize> {
    row.contains('⏣').then(|| BIOMES.iter().position(|b| row.contains(b.0))).flatten()
}
/// What was caught in this Safari.
#[derive(Default)]
pub struct Safari {
    caught: BTreeSet<String>,
}
impl Safari {
    pub fn clear(&mut self) {
        self.caught.clear();
    }
    fn count(&self, biome: usize) -> usize {
        BIOMES[biome].4.iter().filter(|c| self.caught.contains(**c)).count()
    }
    /// Counts a catch: the biome it completes.
    pub fn catch(&mut self, name: &str) -> Option<usize> {
        let biome = BIOMES.iter().position(|b| b.4.contains(&name))?;
        (self.caught.insert(name.to_owned()) && self.count(biome) == BIOMES[biome].4.len()).then_some(biome)
    }
    /// The whole list of the biome the player is in, and how many of the others.
    pub fn lines(&self, here: Option<usize>) -> Vec<String> {
        let all: usize = BIOMES.iter().map(|b| b.4.len()).sum();
        let mut out = vec![format!("§a§lCritter Safari §7({}/{all})", self.caught.len())];
        for (n, (name, code, _, _, critters)) in BIOMES.iter().enumerate() {
            let count = self.count(n);
            let colour = if count == critters.len() { 'a' } else { 'f' };
            out.push(format!("§{code}{name}§7: §{colour}{count}§7/{}", critters.len()));
            if here == Some(n) {
                out.extend(critters.iter().map(|c| if self.caught.contains(*c) { format!(" §a✔ §7{c}") } else { format!(" §c✖ §f{c}") }));
            }
        }
        out
    }
}
/// Where Hideyho may hide in the haunted biome.
const HIDES: [Block; 20] = [
    [37, 69, -16], [1, 70, -54], [11, 70, -62], [-5, 70, -81], [-4, 67, -64], [17, 78, -63], [13, 78, -50], [0, 78, -79], [-8, 78, -83], [-20, 78, -78], [-13, 78, -83], [-21, 78, -50],
    [-15, 78, -57], [-17, 70, -59], [28, 70, -55], [-20, 70, -80], [19, 69, -24], [13, 70, -88], [-28, 71, -81], [-7, 86, -63],
];
#[derive(Default)]
pub struct Hideyho {
    /// The places left, and from when they show.
    left: Vec<Block>,
    from: u64,
}
impl Hideyho {
    pub fn hear(&mut self, said: &str, feet: Point, now: u64) {
        let Some(said) = said.trim().strip_prefix("[MOB] Hideyho: ") else { return };
        if said.starts_with("Hehe, you found me") {
            // It goes away from there.
            let away = |at: &Block| crate::souls::far(at.map(f64::from), feet);
            self.left = HIDES.to_vec();
            if let Some(n) = (0..self.left.len()).min_by(|a, b| away(&self.left[*a]).total_cmp(&away(&self.left[*b]))) {
                self.left.remove(n);
            }
            self.from = u64::MAX;
        } else if said.starts_with("No peeking") {
            self.from = now + 2000;
        } else if said.starts_with("Aah! You found me") {
            self.left.clear();
        }
    }
    /// The places that are left to look at: those the player was at are not.
    pub fn follow(&mut self, feet: Point, now: u64) {
        if now >= self.from {
            self.left.retain(|at| crate::souls::far(at.map(|n| f64::from(n) + 0.5), feet) > 3.0);
        }
    }
    pub fn places(&self, now: u64) -> &[Block] {
        if now >= self.from { &self.left } else { &[] }
    }
}

/// A creature to outline, with how wide and high it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beast {
    pub name: &'static str,
    pub rgb: u32,
    pub size: [f64; 2],
}
/// The hidden creature an entity is, by its kind, in `area`.
pub fn beast(kind: &str, area: &str, biome: Option<usize>) -> Option<Beast> {
    let one = |name, rgb, size| Some(Beast { name, rgb, size });
    let kind = kind.strip_prefix("minecraft:").unwrap_or(kind);
    if safari(area) {
        return match (kind, biome.map(|b| BIOMES[b].0)) {
            ("shulker", Some("Forest")) => one("Hideonfloor", 0x55_FF55, [1.0, 1.0]),
            ("bat", Some("Haunted")) => one("Bloodbat", 0xFF_5555, [0.6, 0.9]),
            _ => None,
        };
    }
    match (kind, area) {
        ("shulker", crate::isles::GALATEA) => one("Hideonleaf", 0x55_FF55, [1.0, 1.0]),
        ("shulker", crate::isles::TORRHUS) => one("Hideonsun", 0xFF_AA00, [1.0, 1.0]),
        ("turtle", crate::isles::GALATEA) => one("Shellwise", 0x55_FFAA, [1.2, 0.5]),
        ("axolotl", crate::isles::GALATEA) => one("Coralot", 0xFF_AAFF, [0.8, 0.5]),
        ("parrot", crate::isles::TORRHUS) => one("Blue Jay", 0x55_AAFF, [0.5, 0.9]),
        _ => None,
    }
}
/// The one a name tag tells of.
pub fn tagged(name: &str, area: &str) -> Option<Beast> {
    let one = |name, rgb| Some(Beast { name, rgb, size: [0.8, -1.0] });
    match () {
        () if safari(area) && name.contains("Rockmite") => one("Rockmite", 0xFF_AA00),
        () if safari(area) && name.contains("Duplico") => one("Duplico", 0xFF_55FF),
        () if name.contains("Birries") => one("Birries", 0xFF_5577),
        () => None,
    }
}
/// The items that leash a creature.
pub const LASSOS: [&str; 4] = ["ABYSMAL_LASSO", "VINERIP_LASSO", "ENTANGLER_LASSO", "EVERSTRETCH_LASSO"];