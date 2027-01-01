//! The Crystal Hollows: where the places players look for are, told by the scoreboard, by who
//! stands there and by the chat; the crystals, the Wishing Compass, the Metal Detector of the
//! Mines of Divan, the powder chests and the messages that say too much.

use crate::haul::bar;
use mod_api::{DrawContext, WorldDepth, WorldLine, WorldQuad};
use std::collections::BTreeMap;

pub const AREA: &str = "Crystal Hollows";
type Block = [i32; 3];
type Point = [f64; 3];

/// A place: its name, the switch that shares it, its colour, who tells of it, and what others call it.
pub struct Place {
    pub name: &'static str,
    pub share: &'static str,
    pub rgb: u32,
    person: &'static str,
    words: &'static [&'static str],
}
const fn at(name: &'static str, share: &'static str, rgb: u32, person: &'static str, words: &'static [&'static str]) -> Place {
    Place { name, share, rgb, person, words }
}
pub const PLACES: [Place; 12] = [
    at("Jungle Temple", "share_temple", 0xAA_00AA, "Kalhuiki Door Guardian", &["temple", "amethyst"]),
    at("Mines of Divan", "share_divan", 0x55_FF55, "", &["divan", "mines", "jade"]),
    at("Goblin Queen's Den", "share_queen", 0xFF_AA00, "", &["queen", "queens", "amber"]),
    at("Lost Precursor City", "share_city", 0x55_FFFF, "", &["city", "precursor", "sapphire"]),
    at("Khazad-dûm", "share_khazad", 0xFF_FF55, "", &["khazad", "khazaddum", "bal", "topaz"]),
    at("Fairy Grotto", "share_grotto", 0xFF_55FF, "", &["grotto", "fairy"]),
    at("Dragon's Lair", "share_dragon", 0xFF_D700, "Golden Dragon", &["dragon", "dragons", "lair"]),
    at("Corleone", "share_corleone", 0xFF_FFFF, "Boss Corleone", &["corleone"]),
    at("King Yolkar", "share_king", 0xFF_5555, "King Yolkar", &["yolkar", "king"]),
    at("Odawa", "share_odawa", 0x00_AA00, "Odawa", &["odawa"]),
    at("Key Guardian", "share_guardian", 0x55_55FF, "Key Guardian", &["guardian"]),
    at("Xalx", "share_xalx", 0x00_AAAA, "Xalx", &["xalx"]),
];
/// The letter of each on the map: B is for the Bal of Khazad-dûm, L for the dragon's Lair.
const LETTERS: [&str; PLACES.len()] = ["T", "D", "Q", "C", "B", "F", "L", "C", "K", "O", "G", "X"];
/// The switches that show each of them, on the map and in the world.
pub const SHOWN: [&str; 12] = ["see_temple", "see_divan", "see_queen", "see_city", "see_khazad", "see_grotto", "see_dragon", "see_corleone", "see_king", "see_odawa", "see_guardian", "see_xalx"];
const TEMPLE: usize = 0;
const DIVAN: usize = 1;
const QUEEN: usize = 2;
const CITY: usize = 3;
const KHAZAD: usize = 4;
const KING: usize = 8;
const ODAWA: usize = 9;

/// The place the scoreboard says the player is in.
pub fn place(said: &str) -> Option<usize> {
    PLACES.iter().take(7).position(|p| said.contains(p.name))
}
/// The one whose person is named, over a head or in the chat.
pub fn person(name: &str) -> Option<usize> {
    PLACES.iter().position(|p| !p.person.is_empty() && name.contains(p.person))
}
/// The one whose person speaks in the chat.
pub fn speaks(line: &str) -> Option<usize> {
    let name = line.trim().strip_prefix("[NPC] ")?.split_once(':')?.0;
    person(name)
}
/// Whether the island goes that far.
fn sound([x, y, z]: Block) -> bool {
    (202..=823).contains(&x) && (31..=189).contains(&y) && (202..=823).contains(&z)
}
/// The three numbers told one after the other, with nothing but spaces, commas and their letters between.
fn numbers(said: &str) -> Option<Block> {
    let bytes = said.as_bytes();
    let (mut all, mut from) = (Vec::<(usize, usize, i32)>::new(), 0);
    while from < bytes.len() {
        let long = bytes[from..].iter().take_while(|b| b.is_ascii_digit()).count();
        if long == 0 {
            from += 1;
            continue;
        }
        if (2..=3).contains(&long) {
            all.push((from, from + long, said[from..from + long].parse().ok()?));
        }
        from += long;
    }
    let near = |a: usize, b: usize| said[a..b].chars().all(|c| " ,xyzXYZ:|/".contains(c));
    all.windows(3).find_map(|n| {
        let at = [n[0].2, n[1].2, n[2].2];
        (near(n[0].1, n[1].0) && near(n[1].1, n[2].0) && sound(at)).then_some(at)
    })
}
/// The place a player tells of in the chat, and where it is.
pub fn told(line: &str) -> Option<(usize, Block)> {
    let line = line.trim();
    let (head, said) = line.split_once(": ")?;
    if head.starts_with('[') && ["[NPC]", "[BOSS]"].iter().any(|b| head.starts_with(b)) {
        return None;
    }
    let at = numbers(said)?;
    let clean: String = said.to_lowercase().chars().filter_map(|c| match c {
        'û' | 'ü' | 'ù' => Some('u'),
        '\'' | '’' => None,
        c if c.is_ascii_alphanumeric() => Some(c),
        _ => Some(' '),
    }).collect();
    let words: Vec<_> = clean.split_whitespace().collect();
    let which = PLACES.iter().position(|p| p.words.iter().any(|w| words.contains(w)))?;
    Some((which, at))
}
/// How a place is told, as the other mods read it.
pub fn tell(which: usize, [x, y, z]: Block) -> String {
    format!("{}: {x}, {y}, {z}", PLACES[which].name)
}

/// The parts of the island.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Region {
    Jungle,
    Mithril,
    Goblin,
    Precursor,
    Magma,
    Nucleus,
}
/// The first four from left to right, then down: their name, their colour, and where that is written in the Nucleus.
pub const REGIONS: [(&str, u32, Point); 4] = [
    ("Jungle", 0x9A_3FC8, [477.0, 116.0, 476.0]),
    ("Mithril Deposits", 0x3F_B85A, [552.0, 116.0, 474.0]),
    ("Goblin Holdout", 0xE0_8A2E, [474.0, 116.0, 554.0]),
    ("Precursor Remnants", 0x38_A8D8, [550.0, 116.0, 550.0]),
];
pub fn region([x, y, z]: Point) -> Region {
    if (463.0..564.0).contains(&x) && (463.0..564.0).contains(&z) && y >= 64.0 {
        Region::Nucleus
    } else if y < 64.0 {
        Region::Magma
    } else {
        match (x >= 513.0, z >= 513.0) {
            (false, false) => Region::Jungle,
            (true, false) => Region::Mithril,
            (false, true) => Region::Goblin,
            (true, true) => Region::Precursor,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub which: usize,
    pub at: Block,
}
/// How a crystal's place is known, from the least sure to the surest: the middle of the Keepers,
/// where the player stood when they took it, the compass, the crystal itself.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub enum Sure {
    Keepers,
    Taken,
    Compass,
    Seen,
}
/// The structure each of `CRYSTALS` is in.
const HOMES: [usize; 5] = [DIVAN, QUEEN, TEMPLE, CITY, KHAZAD];
/// The structure whose crystal `name` tells of: a name tag, or the id of an item.
pub fn crystal(name: &str) -> Option<usize> {
    let name = name.to_uppercase();
    let which = CRYSTALS.iter().position(|c| name.contains(&c.0.to_uppercase()))?;
    name.contains("CRYSTAL").then_some(HOMES[which])
}
/// Whether there is a crystal in the structure.
pub fn holds_crystal(which: usize) -> bool {
    HOMES.contains(&which)
}
#[derive(Default)]
pub struct Hollows {
    /// The crystal of each structure, in each lobby.
    crystals: BTreeMap<(String, usize), (Block, Sure)>,
    lobby: String,
    /// The places of each lobby: one may come back to it.
    known: BTreeMap<String, Vec<Found>>,
}
impl Hollows {
    pub fn enter(&mut self, lobby: &str) {
        if self.lobby != lobby {
            // What was found before the scoreboard told the name is of this one.
            let early = if self.lobby.is_empty() { self.known.remove("") } else { None };
            lobby.clone_into(&mut self.lobby);
            for found in early.unwrap_or_default() {
                self.find(found.which, found.at);
            }
        }
    }
    /// The world was left.
    pub fn leave(&mut self) {
        self.lobby.clear();
        self.known.remove("");
    }
    /// A place is at `at`: true when it was not known.
    pub fn find(&mut self, which: usize, at: Block) -> bool {
        let all = self.known.entry(self.lobby.clone()).or_default();
        let new = sound(at) && all.iter().all(|f| f.which != which);
        if new {
            all.push(Found { which, at });
        }
        new
    }
    /// The crystal of `which` is at `at`; what is known more surely stays.
    pub fn gem(&mut self, which: usize, at: Block, sure: Sure) {
        if self.lobby.is_empty() || !holds_crystal(which) || !sound(at) || region(at.map(f64::from)) == Region::Nucleus {
            return;
        }
        let known = self.crystals.entry((self.lobby.clone(), which)).or_insert((at, sure));
        if sure > known.1 {
            *known = (at, sure);
        }
    }
    /// Where the waypoint of a place goes: on its crystal, else in its middle.
    pub fn mark(&self, found: &Found) -> Block {
        self.crystals.get(&(self.lobby.clone(), found.which)).map_or(found.at, |c| c.0)
    }
    /// Its place is known better now.
    pub fn put(&mut self, which: usize, at: Block) {
        if let Some(found) = self.known.get_mut(&self.lobby).and_then(|all| all.iter_mut().find(|f| f.which == which)) {
            found.at = at;
        }
    }
    pub fn all(&self) -> &[Found] {
        self.known.get(&self.lobby).map_or(&[], Vec::as_slice)
    }
}

/// What the map shows.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub feet: Point,
    /// Which of `PLACES`, their middle, and how wide they are in blocks.
    pub places: Vec<(usize, Block, i32)>,
}
pub const MAP: f32 = 86.0;
fn on_map(at: f64) -> f32 {
    (((at - 202.0) / 621.0).clamp(0.0, 1.0) as f32 * (MAP - 4.0)).floor() + 2.0
}
/// A square of the map with its letter in the middle, as large as it has room for.
fn square(draw: &mut dyn DrawContext, [x, y]: [f32; 2], wide: f32, rgb: u32, letter: &str) {
    draw.fill([x, y, wide, wide], 0xFF00_0000 | rgb);
    let scale = if wide >= 9.0 { 1.0 } else if wide >= 6.0 { 0.75 } else { 0.5 };
    // Dark on a light colour, light on a dark one.
    let part = |at: u32, by: u32| (rgb >> at & 0xFF) * by;
    let ink = if part(16, 299) + part(8, 587) + part(0, 114) > 110_000 { 0xFF00_0000 } else { 0xFFFF_FFFF };
    // Each letter has an empty pixel after it, and one below.
    let long = (draw.text_width(letter) - 1.0) * scale;
    draw.text_scaled(letter, [x + (wide - long) / 2.0, y + (wide - 7.0 * scale) / 2.0], ink, false, scale);
}
/// The map: the four parts around the Nucleus, a square for each place found, and the player.
pub fn draw_map(draw: &mut dyn DrawContext, view: &View, [x, y]: [f32; 2]) {
    draw.fill([x, y, MAP, MAP], 0xFF10_1010);
    let half = (MAP - 4.0) / 2.0;
    for (n, (_, rgb, _)) in REGIONS.iter().enumerate() {
        draw.fill([x + 2.0 + half * (n % 2) as f32, y + 2.0 + half * (n / 2) as f32, half, half], 0xD000_0000 | rgb);
    }
    let (from, to) = (on_map(463.0), on_map(564.0));
    draw.fill([x + from, y + from, to - from, to - from], 0xFFFF_FFFF);
    // The large ones first: a small one stays seen.
    let mut places = view.places.clone();
    places.sort_by_key(|p| -p.2);
    for (which, at, size) in places {
        let wide = (size as f32 / 621.0 * (MAP - 4.0)).round().max(4.0);
        let from = |n: usize| (on_map(f64::from(at[n])) - (wide / 2.0).floor()).clamp(2.0, MAP - 2.0 - wide);
        square(draw, [x + from(0), y + from(2)], wide, PLACES[which].rgb, LETTERS[which]);
    }
    // The player: a dot.
    let (px, py) = (x + on_map(view.feet[0]), y + on_map(view.feet[2]));
    draw.fill([(px - 2.0).max(x), (py - 2.0).max(y), 4.0, 4.0], 0xFF00_0000);
    draw.fill([(px - 1.0).max(x), (py - 1.0).max(y), 2.0, 2.0], 0xFFFF_2020);
}

/// The crystals: their name, their colour, and their barrier in the Nucleus from corner to corner,
/// each eleven blocks wide: they mirror each other around the middle block, 513.
pub const CRYSTALS: [(&str, char, u32, Block, Block); 5] = [
    ("Jade", 'a', 0x55_FF55, [542, 111, 492], [553, 124, 503]),
    ("Amber", '6', 0xFF_AA00, [474, 111, 524], [485, 124, 535]),
    ("Amethyst", '5', 0xC0_40F0, [474, 111, 492], [485, 124, 503]),
    ("Sapphire", 'b', 0x55_FFFF, [542, 111, 524], [553, 124, 535]),
    ("Topaz", 'e', 0xFF_FF55, [508, 111, 473], [519, 124, 484]),
];
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Missing,
    Found,
    Placed,
}
#[derive(Default)]
pub struct Crystals {
    pub states: [State; 5],
    finds: bool,
}
impl Crystals {
    fn named(text: &str) -> Option<usize> {
        CRYSTALS.iter().position(|c| text.contains(c.0))
    }
    /// The lines under "Crystals:" of the player list, which know best.
    pub fn list(&mut self, lines: &[&str]) {
        for line in lines {
            let Some((name, state)) = line.trim().split_once(':') else { continue };
            if let Some(n) = Self::named(name) {
                self.states[n] = if state.contains("Not Found") {
                    State::Missing
                } else if state.contains("Placed") {
                    State::Placed
                } else {
                    State::Found
                };
            }
        }
    }
    /// The chat, for who doesn't have them in the player list; the structure whose crystal was just taken.
    pub fn hear(&mut self, line: &str) -> Option<usize> {
        let said = line.trim();
        if said.starts_with("✦ CRYSTAL FOUND") {
            self.finds = true;
        } else if self.finds && said.ends_with(" Crystal") {
            self.finds = false;
            if let Some(n) = Self::named(said) {
                self.states[n] = State::Found;
                return Some(HOMES[n]);
            }
        } else if let Some(n) = said.strip_prefix("✦ You placed the ").and_then(Self::named) {
            self.states[n] = State::Placed;
        } else if said == "CRYSTAL NUCLEUS LOOT BUNDLE" {
            self.states = Default::default();
        }
        None
    }
    pub fn lines(&self, say: &dyn Fn(&str) -> String) -> Vec<String> {
        let placed = self.states.iter().filter(|s| **s != State::Missing).count();
        let line = |(n, c): (usize, &(&str, char, u32, Block, Block))| {
            let (key, colour) = match self.states[n] {
                State::Missing => ("hql.crystal.missing", 'c'),
                State::Found => ("hql.crystal.found", 'e'),
                State::Placed => ("hql.crystal.placed", 'a'),
            };
            format!("§{}{}§7: §{colour}{}", c.1, c.0, say(key))
        };
        std::iter::once(format!("§d§l{} §7({placed}/5)", say("hql.crystal"))).chain(CRYSTALS.iter().enumerate().map(line)).collect()
    }
}

fn less(a: Point, b: Point) -> Point {
    std::array::from_fn(|n| a[n] - b[n])
}
fn dot(a: Point, b: Point) -> f64 {
    (0..3).map(|n| a[n] * b[n]).sum()
}
fn far(a: Point, b: Point) -> f64 {
    dot(less(a, b), less(a, b)).sqrt()
}

/// The Wishing Compass: where the lines two of them draw meet.
#[derive(Default)]
pub struct Compass {
    /// When and from where one was used last.
    used: Option<(u64, Point)>,
    trail: Vec<Point>,
    last: u64,
    first: Option<(Point, Point)>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    /// One line is known: another is needed from elsewhere.
    More,
    /// The second was used too near the first.
    Near,
    /// The two lines don't meet.
    Lost,
    There(Block),
}
impl Compass {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn uses(&mut self, eye: Point, now: u64) {
        if self.used.is_none_or(|u| now.saturating_sub(u.0) > 1500) {
            self.used = Some((now, eye));
            self.trail.clear();
        }
    }
    /// A green sparkle at `at`.
    pub fn puff(&mut self, at: Point, now: u64) {
        let Some((when, eye)) = self.used.filter(|u| now.saturating_sub(u.0) < 5000) else { return };
        let next = match self.trail.last() {
            Some(last) => far(*last, at) < 0.9 && now.saturating_sub(self.last) < 500,
            None => far(eye, at) < 3.0 && now >= when,
        };
        if next {
            self.trail.push(at);
            self.last = now;
        }
    }
    /// Once the line is drawn, what it tells.
    pub fn tick(&mut self, now: u64) -> Option<Wish> {
        if self.trail.len() < 8 || now.saturating_sub(self.last) < 500 {
            return None;
        }
        let trail = std::mem::take(&mut self.trail);
        let (_, eye) = self.used.take()?;
        let (from, to) = (trail[0], trail[trail.len() - 1]);
        let (way, long) = (less(to, from), far(from, to));
        if long < 1.0 {
            return None;
        }
        let way = way.map(|n| n / long);
        let Some((other, turn)) = self.first else {
            self.first = Some((from, way));
            return Some(Wish::More);
        };
        if far(other, eye) < 8.0 {
            return Some(Wish::Near);
        }
        // Where the two come nearest to each other.
        let (gap, along) = (less(from, other), dot(way, turn));
        let under = 1.0 - along * along;
        self.first = None;
        if under < 1e-5 {
            return Some(Wish::Lost);
        }
        let mine = (along * dot(gap, turn) - dot(gap, way)) / under;
        let its = (dot(gap, turn) - along * dot(gap, way)) / under;
        let (a, b): (Point, Point) = (std::array::from_fn(|n| from[n] + way[n] * mine), std::array::from_fn(|n| other[n] + turn[n] * its));
        if far(a, b) > 5.0 || mine < 0.0 || its < 0.0 {
            return Some(Wish::Lost);
        }
        let at: Block = std::array::from_fn(|n| ((a[n] + b[n]) / 2.0).floor() as i32);
        Some(if sound(at) { Wish::There(at) } else { Wish::Lost })
    }
}
/// Which place the compass shows for who is at `feet`, holds a Jungle Key, and smells like the King.
pub fn wished(feet: Point, key: bool, scent: bool) -> Option<usize> {
    Some(match region(feet) {
        Region::Jungle => if key { TEMPLE } else { ODAWA },
        Region::Mithril => DIVAN,
        Region::Goblin => if scent { QUEEN } else { KING },
        Region::Precursor => CITY,
        Region::Magma => KHAZAD,
        Region::Nucleus => return None,
    })
}

/// The chests of the Mines of Divan, from the middle of its keepers.
const HOARD: [Block; 42] = [
    [-38, -22, 26], [38, -22, -26], [-40, -22, 18], [-41, -20, 22], [-5, -21, 16], [40, -22, -30], [-42, -20, -28], [-43, -22, -40], [42, -19, -41], [43, -21, -16],
    [-1, -22, -20], [6, -21, 28], [7, -21, 11], [7, -21, 22], [-12, -21, -44], [12, -22, 31], [12, -22, -22], [12, -21, 7], [12, -21, -43], [-14, -21, 43],
    [-14, -21, 22], [-17, -21, 20], [-20, -22, 0], [1, -21, 20], [19, -22, 29], [20, -22, 0], [20, -21, -26], [-23, -22, 40], [22, -21, -14], [-24, -22, 12],
    [23, -22, 26], [23, -22, -39], [24, -22, 27], [25, -22, 17], [29, -21, -44], [-31, -21, -12], [-31, -21, -40], [30, -21, -25], [-32, -21, -40], [-36, -20, 42],
    [-37, -21, -14], [-37, -21, -22],
];
/// Where the middle is from each keeper.
const KEEPERS: [(&str, Block); 4] = [("Diamond", [33, 0, 3]), ("Lapis", [-33, 0, -3]), ("Emerald", [-3, 0, 33]), ("Gold", [3, 0, -33])];
#[derive(Default)]
pub struct Detector {
    middle: Option<Block>,
    left: Vec<Block>,
    last: Option<Point>,
}
/// How far the treasure is, as the action bar tells.
pub fn treasure(line: &str) -> Option<f64> {
    let line = crate::data::plain(line);
    let rest = line.split_once("TREASURE: ")?.1;
    rest.split('m').next()?.trim().replace(',', "").parse().ok()
}
impl Detector {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    /// The armour stand named `name` is at `at`.
    pub fn keeper(&mut self, name: &str, at: Block) {
        let Some(kind) = name.split_once("Keeper of ").map(|n| n.1) else { return };
        if let Some((_, to)) = KEEPERS.iter().find(|k| kind.starts_with(k.0)) {
            self.middle.get_or_insert(std::array::from_fn(|n| at[n] + to[n]));
        }
    }
    /// The middle of the four Keepers, where the crystal is.
    pub fn middle(&self) -> Option<Block> {
        self.middle
    }
    /// The treasure is `away` from the player, whose feet are at `feet`.
    pub fn hear(&mut self, away: f64, feet: Point) {
        // What it says is of a moment ago: only who stands still can go by it.
        let still = self.last.replace(feet).is_some_and(|last| far(last, feet) < 0.02);
        let Some(middle) = self.middle.filter(|_| still) else { return };
        let fits = |at: &Block| (far([at[0], at[1] + 1, at[2]].map(f64::from), feet) - away).abs() < 0.25;
        self.left.retain(fits);
        if self.left.is_empty() {
            self.left = HOARD.iter().map(|to| std::array::from_fn(|n| middle[n] + to[n])).filter(fits).collect();
        }
    }
    pub fn found(&mut self) {
        self.left.clear();
    }
    /// Where it can be, once they are few.
    pub fn spots(&self) -> &[Block] {
        if self.left.len() > 8 { &[] } else { &self.left }
    }
}

/// The chests that come out of the stone.
#[derive(Default)]
pub struct Chests {
    there: Vec<(Block, u64)>,
    /// Those the player clicked, when, and whether their loot has come.
    clicked: Vec<(Block, u64, bool)>,
}
/// How long one stays, in milliseconds, and how near one comes.
const STAYS: u64 = 60_000;
const NEAR: f64 = 15.0;
impl Chests {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    /// The player clicked the block at `at`: a chest among them needs no mark any more.
    pub fn click(&mut self, at: Block, now: u64) {
        if self.there.iter().any(|c| c.0 == at) {
            self.there.retain(|c| c.0 != at);
            self.clicked.push((at, now, false));
        }
    }
    /// The block at `at` became a chest, or is one no more.
    pub fn change(&mut self, at: Block, chest: bool, feet: Point, now: u64) {
        self.there.retain(|c| c.0 != at);
        // Its lid moving, or told again by the server, a clicked one is still the same.
        self.clicked.retain(|c| now.saturating_sub(c.1) < STAYS && (chest || c.0 != at));
        if chest && self.clicked.iter().all(|c| c.0 != at) && far(at.map(|n| f64::from(n) + 0.5), feet) < NEAR {
            self.there.push((at, now));
        }
    }
    /// The one just opened goes: the one clicked, else the nearest to the player.
    pub fn open(&mut self, eye: Point) {
        if let Some(clicked) = self.clicked.iter_mut().find(|c| !c.2) {
            clicked.2 = true;
            return;
        }
        let away = |c: &(Block, u64)| far(c.0.map(|n| f64::from(n) + 0.5), eye);
        if let Some(n) = (0..self.there.len()).min_by(|a, b| away(&self.there[*a]).total_cmp(&away(&self.there[*b]))).filter(|n| away(&self.there[*n]) < 8.0) {
            self.there.remove(n);
        }
    }
    /// Those there are, and for how many seconds more.
    pub fn all(&mut self, now: u64) -> Vec<(Block, u64)> {
        self.there.retain(|c| now.saturating_sub(c.1) < STAYS);
        self.there.iter().map(|c| (c.0, (STAYS - now.saturating_sub(c.1)).div_ceil(1000))).collect()
    }
}

/// How far from the player the walls between the parts show.
const SEEN: f64 = 48.0;
/// The walls between the parts, near who is at `feet`.
pub fn walls(feet: Point) -> (Vec<WorldQuad>, Vec<WorldLine>) {
    let (mut quads, mut lines) = (Vec::new(), Vec::new());
    let (low, high) = ((feet[1] - 24.0).max(64.0), (feet[1] + 24.0).min(188.0));
    if low >= high {
        return (quads, lines);
    }
    // Along x or along z: where it stands, from where to where, and the colours of its two sides.
    let mut wall = |along_x: bool, still: f64, from: f64, to: f64, rgb: u32| {
        let (own, other) = if along_x { (feet[0], feet[2]) } else { (feet[2], feet[0]) };
        let (from, to) = (from.max(own - SEEN), to.min(own + SEEN));
        if from >= to || (still - other).abs() > SEEN {
            return;
        }
        let point = |n: f64, y: f64| if along_x { [n, y, still] } else { [still, y, n] };
        let face = [point(from, low), point(to, low), point(to, high), point(from, high)];
        let back = [face[3], face[2], face[1], face[0]];
        quads.extend([face, back].map(|f| WorldQuad::new(f, 0x3000_0000 | rgb, WorldDepth::Tested)));
        for n in 0..4 {
            lines.push(WorldLine::new(face[n], face[(n + 1) % 4], 0xA000_0000 | rgb, 2.0, WorldDepth::Tested));
        }
    };
    for (from, to, sides) in [(202.0, 463.0, [REGIONS[0].1, REGIONS[1].1, REGIONS[2].1]), (564.0, 824.0, [REGIONS[2].1, REGIONS[3].1, REGIONS[3].1])] {
        wall(false, 513.0, from, to, if feet[0] < 513.0 { sides[1] } else { sides[0] });
        let across = if from < 400.0 { [REGIONS[0].1, REGIONS[2].1] } else { [REGIONS[1].1, REGIONS[3].1] };
        wall(true, 513.0, from, to, if feet[2] < 513.0 { across[1] } else { across[0] });
    }
    for (along, still) in [(true, 463.0), (true, 564.0), (false, 463.0), (false, 564.0)] {
        wall(along, still, 463.0, 564.0, 0xE8_E0F0);
    }
    (quads, lines)
}

/// What becomes of a message.
#[derive(Clone, Debug, PartialEq)]
pub enum Fate {
    Stays,
    Goes,
    Becomes(String),
}
/// Makes the long messages of the crystals and the Nucleus short.
#[derive(Default)]
pub struct Filter {
    /// The colour of the bar that opened the one under way, when, whether it is one of these, and what it held.
    open: Option<(char, u64, bool, Vec<String>)>,
}
const EMPTY_WORDS: [&str; 2] = [
    "Keep exploring the Crystal Hollows to find the rest!",
    "PICK IT UP!",
];
impl Filter {
    /// `flat` is the message with its colours as `§` codes, `line` without them.
    pub fn hear(&mut self, flat: &str, line: &str, now: u64, say: &dyn Fn(&str) -> String) -> Fate {
        let said = line.trim();
        if self.open.as_ref().is_some_and(|o| now.saturating_sub(o.1) > 2000) {
            self.open = None;
        }
        if bar(line) {
            let colour = flat.trim_start().strip_prefix('§').and_then(|f| f.chars().next()).unwrap_or(' ');
            if let Some((open, _, true, held)) = self.open.take().filter(|o| o.0 == colour) {
                return Self::short(open, &held, say);
            }
            // The chests' own, yellow and pink, stay as Hypixel writes them.
            if matches!(colour, '5' | '3') {
                self.open = Some((colour, now, false, Vec::new()));
                return Fate::Goes;
            }
            return Fate::Stays;
        }
        // What a player writes meanwhile isn't set in.
        if let Some((_, _, known, held)) = self.open.as_mut().filter(|_| said.is_empty() || line.starts_with(' ')) {
            if !*known && !said.is_empty() {
                *known = said == "CRYSTAL NUCLEUS LOOT BUNDLE" || said.starts_with("✦ CRYSTAL FOUND");
                if !*known {
                    self.open = None;
                    return Fate::Stays;
                }
            }
            held.push(line.to_owned());
            return Fate::Goes;
        }
        if EMPTY_WORDS.contains(&said) {
            return Fate::Goes;
        }
        if let Some(name) = said.strip_prefix("✦ You placed the ").and_then(|s| s.strip_suffix('!')) {
            return Fate::Becomes(format!("§5§l✦ §d{name} §5{}", say("hql.crystal.placed").to_lowercase()));
        }
        Fate::Stays
    }
    fn short(colour: char, held: &[String], say: &dyn Fn(&str) -> String) -> Fate {
        if colour == '5' {
            let count = held.iter().find_map(|l| l.trim().strip_prefix("✦ CRYSTAL FOUND ")).unwrap_or_default();
            let name = held.iter().map(|l| l.trim()).find(|l| l.ends_with(" Crystal")).unwrap_or("Crystal");
            return Fate::Becomes(format!("§5§l✦ §d{name} §5{} §7{count}", say("hql.crystal.found").to_lowercase()));
        }
        let items: Vec<_> = held.iter().filter_map(|l| crate::haul::item(l)).map(|(name, n)| {
            let colour = if name.ends_with("Powder") { 'd' } else { 'f' };
            if n > 1 { format!("§{colour}{name} §8x{}", crate::data::long(n as f64)) } else { format!("§{colour}{name}") }
        }).collect();
        let title = say("hql.mine.nucleus");
        Fate::Becomes(format!("§6{title} §8> {}", items.join("§7, ")))
    }
}