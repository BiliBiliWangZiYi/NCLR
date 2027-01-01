//! The Greenhouse and the Composter: the plans of SkyMutations and SkyShards, the DNA Analyzer, the
//! Phantomleaf that hides, and how long the Composter goes on.

use crate::json::Json;
use std::collections::BTreeMap;

/// What lz-string packs a text into for an address, given back.
pub fn unpack(text: &str) -> Option<String> {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+-$";
    let codes: Vec<u32> = text.replace(' ', "+").bytes().map(|b| SIGNS.iter().position(|s| *s == b).map(|n| n as u32)).collect::<Option<_>>()?;
    let mut at = 0_usize;
    let mut bits = |many: u32| -> Option<u32> {
        let mut out = 0;
        for n in 0..many {
            let code = codes.get(at / 6)?;
            out |= (code >> (5 - at % 6) & 1) << n;
            at += 1;
        }
        Some(out)
    };
    let mut words: Vec<Vec<u16>> = vec![Vec::new(); 3];
    let letter = |bits: &mut dyn FnMut(u32) -> Option<u32>, kind: u32| Some(vec![bits(if kind == 0 { 8 } else { 16 })? as u16]);
    let first = match bits(2)? {
        2 => return Some(String::new()),
        kind => letter(&mut bits, kind)?,
    };
    words.push(first.clone());
    let (mut last, mut out) = (first.clone(), first);
    let (mut room, mut wide) = (4_u32, 3_u32);
    loop {
        let mut code = bits(wide)?;
        match code {
            2 => return String::from_utf16(&out).ok(),
            0 | 1 => {
                words.push(letter(&mut bits, code)?);
                code = words.len() as u32 - 1;
                room -= 1;
            }
            _ => {}
        }
        if room == 0 {
            room = 1 << wide;
            wide += 1;
        }
        let word = match words.get(code as usize) {
            Some(word) => word.clone(),
            None if code as usize == words.len() => [&last[..], &last[..1]].concat(),
            None => return None,
        };
        out.extend(&word);
        words.push([&last[..], &word[..1]].concat());
        last = word;
        room -= 1;
        if room == 0 {
            room = 1 << wide;
            wide += 1;
        }
        if out.len() > 200_000 {
            return None;
        }
    }
}

/// The codes of one of deflate's trees, by their lengths: how many of each length, and the signs in order.
struct Tree {
    counts: [u16; 16],
    signs: Vec<u16>,
}
impl Tree {
    fn new(lengths: &[u8]) -> Self {
        let mut counts = [0; 16];
        lengths.iter().for_each(|l| counts[*l as usize] += 1);
        counts[0] = 0;
        let mut signs: Vec<u16> = (0..lengths.len() as u16).filter(|n| lengths[*n as usize] > 0).collect();
        signs.sort_by_key(|n| lengths[*n as usize]);
        Self { counts, signs }
    }
}
struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl Bits<'_> {
    fn take(&mut self, many: usize) -> Option<usize> {
        let mut out = 0;
        for n in 0..many {
            out |= (*self.bytes.get(self.at / 8)? as usize >> (self.at % 8) & 1) << n;
            self.at += 1;
        }
        Some(out)
    }
    fn sign(&mut self, tree: &Tree) -> Option<usize> {
        let (mut code, mut first, mut index) = (0_i32, 0_i32, 0_i32);
        for n in 1..16 {
            code |= self.take(1)? as i32;
            let count = i32::from(tree.counts[n]);
            if code - count < first {
                return tree.signs.get((index + code - first) as usize).map(|s| *s as usize);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}
/// What raw deflate packed, given back.
pub fn inflate(bytes: &[u8]) -> Option<Vec<u8>> {
    const LONG: [(usize, usize); 29] = [
        (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2), (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4), (115, 4), (131, 5), (163, 5),
        (195, 5), (227, 5), (258, 0),
    ];
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let mut bits = Bits { bytes, at: 0 };
    let mut out = Vec::new();
    loop {
        let last = bits.take(1)? == 1;
        let (signs, backs) = match bits.take(2)? {
            0 => {
                bits.at = bits.at.div_ceil(8) * 8;
                let many = bits.take(16)?;
                bits.take(16)?;
                let from = bits.at / 8;
                out.extend_from_slice(bytes.get(from..from + many)?);
                bits.at += many * 8;
                if last {
                    return Some(out);
                }
                continue;
            }
            1 => {
                let lengths: Vec<u8> = (0..288).map(|n| match n { 0..144 => 8, 144..256 => 9, 256..280 => 7, _ => 8 }).collect();
                (Tree::new(&lengths), Tree::new(&[5; 30]))
            }
            2 => {
                let (signs, backs, many) = (bits.take(5)? + 257, bits.take(5)? + 1, bits.take(4)? + 4);
                let mut lengths = [0; 19];
                for n in ORDER.into_iter().take(many) {
                    lengths[n] = bits.take(3)? as u8;
                }
                let tree = Tree::new(&lengths);
                let mut all: Vec<u8> = Vec::new();
                while all.len() < signs + backs {
                    let (what, many) = match bits.sign(&tree)? {
                        16 => (*all.last()?, 3 + bits.take(2)?),
                        17 => (0, 3 + bits.take(3)?),
                        18 => (0, 11 + bits.take(7)?),
                        n => (n as u8, 1),
                    };
                    all.extend(std::iter::repeat_n(what, many));
                }
                (Tree::new(&all[..signs]), Tree::new(all.get(signs..signs + backs)?))
            }
            _ => return None,
        };
        loop {
            match bits.sign(&signs)? {
                256 => break,
                n @ 0..256 => out.push(n as u8),
                n => {
                    let (base, more) = *LONG.get(n - 257)?;
                    let many = base + bits.take(more)?;
                    let back = bits.sign(&backs)?;
                    let more = (back / 2).saturating_sub(1);
                    let back = if back < 4 { back + 1 } else { (2 + back % 2 << more) + 1 + bits.take(more)? };
                    for _ in 0..many {
                        out.push(*out.get(out.len().checked_sub(back)?)?);
                    }
                }
            }
            if out.len() > 1_000_000 {
                return None;
            }
        }
        if last {
            return Some(out);
        }
    }
}

/// A plan of the ten by ten plants, by x then z from the least of both; "" for nothing, and what
/// begins with '?' is the mutation to come: its place stays empty.
pub type Plan = Vec<Vec<String>>;
const SIDE: usize = 10;
/// What SkyShards numbers: the crops first, then the mutations.
const PLANTS: [&str; 57] = [
    "Wheat Seeds", "Potato", "Carrot", "Pumpkin Seeds", "Melon Seeds", "Cocoa Beans", "Sugar Cane", "Cactus", "Nether Wart", "Red Mushroom", "Brown Mushroom", "Moonflower", "Sunflower", "Wild Rose", "Fire", "Dead Plant", "Fermento",
    "Ashwreath", "Choconut", "Dustgrain", "Gloomgourd", "Lonelily", "Scourroot", "Shadevine", "Veilshroom", "Witherbloom", "Chocoberry", "Cindershade", "Coalroot", "Creambloom", "Duskbloom", "Thornshade", "Blastberry", "Cheesebite",
    "Chloronite", "Do Not Eat Shroom", "Fleshtrap", "Magic Jellybean", "Noctilume", "Snoozling", "Soggybud", "Chorus Fruit", "PlantBoy Advance", "Puffercloud", "Shellfruit", "Startlevine", "Stoplight Petal", "Thunderling", "Turtlellini",
    "Zombud", "All In Aloe", "Devourer", "Glasscorn", "Godseed", "Jerryflower", "Phantomleaf", "Timestalk",
];
/// How many blocks along a mutation takes.
fn size(name: &str) -> usize {
    match name {
        "Snoozling" | "Godseed" => 3,
        "Noctilume" | "PlantBoy Advance" | "Glasscorn" => 2,
        _ => 1,
    }
}
fn empty() -> Plan {
    vec![vec![String::new(); SIDE]; SIDE]
}
/// Reads a link or a code of SkyMutations or SkyShards.
pub fn plan(text: &str) -> Option<Plan> {
    let text = text.trim();
    let code = text.split_once("layout=").or_else(|| text.split_once("/share/")).map_or(text, |r| r.1);
    let code: String = code.chars().take_while(|c| c.is_ascii_alphanumeric() || "-_=+$".contains(*c)).collect();
    if code.len() < 4 {
        return None;
    }
    unpack(&code).and_then(|json| mutations(&json)).or_else(|| shards(&code))
}
fn mutations(json: &str) -> Option<Plan> {
    let json = Json::parse(json)?;
    let mut plan = empty();
    let mut some = false;
    for cell in json.list()? {
        let cell = cell.list()?;
        let (x, z, name) = (cell.first()?.number()? as usize, cell.get(1)?.number()? as usize, cell.get(2)?.text()?);
        let wanted = cell.get(3).and_then(Json::number) == Some(0.0);
        if x < SIDE && z < SIDE {
            plan[SIDE - 1 - x][z] = if wanted { format!("?{name}") } else { name.to_owned() };
            some = true;
        }
    }
    some.then_some(plan)
}
fn shards(code: &str) -> Option<Plan> {
    let code = code.trim_end_matches('=').replace('-', "+").replace('_', "/");
    let bytes = crate::json::decode(&format!("{code}{}", "=".repeat((4 - code.len() % 4) % 4)))?;
    let text = String::from_utf8(inflate(&bytes)?).ok()?;
    let mut parts = text.split('|');
    let mut palette = || -> Option<Vec<&str>> {
        let read = |n: &str| usize::from_str_radix(n, 36).ok().and_then(|n| PLANTS.get(n).copied());
        parts.next()?.split(',').filter(|n| !n.is_empty()).map(read).collect()
    };
    let (inputs, targets) = (palette()?, palette()?);
    let grid = parts.next()?;
    // One letter a cell; with more than 26 kinds two.
    let cells: Vec<char> = grid.chars().collect();
    let wide = [1, 2].into_iter().find(|w| cells.len() == SIDE * SIDE * w)?;
    let mut plan = empty();
    for (at, cell) in cells.chunks(wide).enumerate() {
        let target = cell.iter().all(char::is_ascii_uppercase);
        if !target && !cell.iter().all(char::is_ascii_lowercase) {
            continue;
        }
        let n = cell.iter().fold(0, |all, c| all * 26 + c.to_ascii_lowercase() as usize - 97);
        let Some(name) = if target { &targets } else { &inputs }.get(n) else { continue };
        // Rows go south, columns east; a wide one is written at its first place.
        let (row, column) = (at / SIDE, at % SIDE);
        for (dr, dc) in (0..size(name)).flat_map(|a| (0..size(name)).map(move |b| (a, b))) {
            if row + dr < SIDE && column + dc < SIDE {
                plan[column + dc][row + dr] = if target { format!("?{name}") } else { (*name).to_owned() };
            }
        }
    }
    Some(plan)
}
/// The plan turned a quarter, or seen in a mirror.
pub fn turned(plan: &Plan) -> Plan {
    (0..SIDE).map(|x| (0..SIDE).map(|z| plan[z][SIDE - 1 - x].clone()).collect()).collect()
}
pub fn mirrored(plan: &Plan) -> Plan {
    plan.iter().rev().cloned().collect()
}
/// The items a plan takes.
pub fn takes(plan: &Plan) -> BTreeMap<&str, usize> {
    let mut all = BTreeMap::new();
    for name in plan.iter().flatten().filter(|n| !n.is_empty() && !n.starts_with('?')) {
        *all.entry(name.as_str()).or_insert(0) += 1;
    }
    all
}
/// Whether what stands there is what the plan wants: `None` when nothing does.
pub fn fits(wanted: &str, there: Option<&str>) -> Option<bool> {
    let there = there?;
    let short = |t: &str| t.to_lowercase().replace([' ', '_', '-'], "").trim_end_matches("seeds").trim_end_matches('s').to_owned();
    let (wanted, there) = (short(wanted), short(there));
    let both = |w: &str| wanted.contains(w) && there.contains(w);
    Some(there.contains(&wanted) || wanted.contains(&there) && !there.is_empty() || both("mushroom") || both("fire") || wanted.contains("deadplant") && there.contains("deadbush") || wanted.contains("carrot") && there.contains("carrot"))
}

/// The next two slots to swap in the DNA Analyzer, and how many swaps are left: nine columns of four
/// colours, where each colour may move by one row at most from a column to the next.
pub fn dna(columns: &[[u8; 4]; 9]) -> Option<(usize, usize, usize)> {
    let mut orders = Vec::new();
    for a in 0..4_u8 {
        for b in 0..4 {
            for c in 0..4 {
                for d in 0..4 {
                    if a != b && a != c && a != d && b != c && b != d && c != d {
                        orders.push([a, b, c, d]);
                    }
                }
            }
        }
    }
    let row = |order: &[u8; 4], colour: u8| order.iter().position(|c| *c == colour).unwrap_or(0) as i32;
    let joins = |a: &[u8; 4], b: &[u8; 4]| (0..4).all(|c| (row(a, c) - row(b, c)).abs() <= 1);
    // How many swaps of two make one order out of another: four less its cycles.
    let swaps = |from: &[u8; 4], to: &[u8; 4]| {
        let (mut now, mut n) = (*from, 0);
        for r in 0..4 {
            if now[r] != to[r] {
                let other = (r..4).find(|o| now[*o] == to[r]).unwrap_or(r);
                now.swap(r, other);
                n += 1;
            }
        }
        n
    };
    if columns.iter().any(|c| (0..4).any(|n| !c.contains(&n))) {
        return None;
    }
    let mut best: Vec<(usize, Vec<usize>)> = orders.iter().enumerate().map(|(n, o)| (swaps(&columns[0], o), vec![n])).collect();
    for column in &columns[1..] {
        best = orders.iter().enumerate().map(|(n, order)| {
            let from = best.iter().filter(|b| joins(&orders[*b.1.last().unwrap_or(&0)], order)).min_by_key(|b| b.0);
            from.map_or((999, vec![n]), |(cost, way)| (cost + swaps(column, order), way.iter().copied().chain([n]).collect()))
        }).collect();
    }
    let (left, way) = best.into_iter().min_by_key(|b| b.0)?;
    let (column, wrong) = way.iter().enumerate().find_map(|(c, n)| (0..4).find(|r| columns[c][*r] != orders[*n][*r]).map(|r| (c, r)))?;
    let wanted = orders[way[column]][wrong];
    let other = columns[column].iter().position(|c| *c == wanted)?;
    Some((9 + wrong * 9 + column, 9 + other * 9 + column, left))
}

/// Finds the Phantomleaf by its sounds: each tells by its loudness how far it is.
#[derive(Default)]
pub struct Leaf {
    pub on: bool,
    last: Option<[f64; 2]>,
    maybe: Vec<[i32; 2]>,
}
impl Leaf {
    /// A message of it; whether it was one.
    pub fn hear(&mut self, line: &str) -> bool {
        let Some(said) = crate::data::plain(line).trim().strip_prefix("[CROP] Phantomleaf: ").map(str::to_owned) else { return false };
        *self = Self { on: said.starts_with("Poof!"), ..Self::default() };
        true
    }
    /// It rang at `volume` while the player stood at x, z; only a player who stays tells it right.
    pub fn rings(&mut self, at: [f64; 2], volume: f64) {
        let still = self.last.replace(at) == Some(at);
        if !self.on || !still || volume >= 1.0 {
            return;
        }
        let far = 30.0 * (1.0 - volume);
        let off = |b: &[i32; 2]| ((f64::from(b[0]) + 0.5 - at[0]).hypot(f64::from(b[1]) + 0.5 - at[1]) - far).abs();
        let near = |b: &[i32; 2]| off(b) < 0.002;
        let narrowed: Vec<_> = self.maybe.iter().copied().filter(near).collect();
        self.maybe = if narrowed.is_empty() {
            let [x, z] = at.map(|n| n.floor() as i32);
            (-31..=31).flat_map(|a| (-31..=31).map(move |b| [x + a, z + b])).filter(near).collect()
        } else {
            narrowed
        };
    }
    pub fn places(&self) -> &[[i32; 2]] {
        &self.maybe
    }
}

/// The Composter's upgrades: speed, multi drop, fuel cap, matter cap, cost.
pub const UPGRADES: [&str; 5] = ["Composter Speed", "Multi Drop", "Fuel Cap", "Organic Matter Cap", "Cost Reduction"];
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Composter {
    pub levels: [u32; 5],
}
impl Composter {
    /// How long until it stops, in seconds.
    pub fn lasts(&self, matter: f64, fuel: f64) -> f64 {
        let less = 1.0 - f64::from(self.levels[4]) / 100.0;
        (matter / (4000.0 * less)).min(fuel / (2000.0 * less)).floor() * self.each()
    }
    /// Seconds for one compost.
    pub fn each(&self) -> f64 {
        600.0 / (1.0 + 0.2 * f64::from(self.levels[0]))
    }
    /// What an hour costs and brings, by the cheapest of what it takes; `price` of an id.
    pub fn money(&self, price: &dyn Fn(&str) -> f64) -> Option<(f64, f64)> {
        let cheapest = |all: &[(&str, f64)]| all.iter().map(|(id, n)| price(id) / n).filter(|p| *p > 0.0).min_by(f64::total_cmp);
        let (matter, fuel) = (cheapest(&MATTER)?, cheapest(&FUEL)?);
        let less = 1.0 - f64::from(self.levels[4]) / 100.0;
        let runs = 3600.0 / self.each();
        let cost = (matter * 4000.0 + fuel * 2000.0) * less * runs;
        let gain = price("COMPOST") * (1.0 + 0.03 * f64::from(self.levels[1])) * runs;
        (gain > 0.0).then_some((cost, gain))
    }
    pub fn text(&self) -> String {
        self.levels.map(|n| n.to_string()).join(" ")
    }
    pub fn read(text: &str) -> Self {
        let mut n = text.split(' ').map(|n| n.parse().unwrap_or(0));
        Self { levels: std::array::from_fn(|_| n.next().unwrap_or(0)) }
    }
}
/// What may go into it, and how much it is worth there; the enchanted forms that sell best included.
const MATTER: [(&str, f64); 14] = [
    ("WHEAT", 1.0), ("CARROT_ITEM", 0.29), ("POTATO_ITEM", 0.33), ("PUMPKIN", 1.0), ("MELON", 0.2), ("RED_MUSHROOM", 1.0), ("INK_SACK:3", 0.4), ("SUGAR_CANE", 0.5), ("NETHER_STALK", 0.33), ("SEEDS", 1.0), ("CACTUS", 0.5),
    ("BOX_OF_SEEDS", 25_600.0), ("CROPIE", 2500.0), ("SQUASH", 10_000.0),
];
const FUEL: [(&str, f64); 4] = [("BIOFUEL", 3000.0), ("VOLTA", 10_000.0), ("OIL_BARREL", 10_000.0), ("SUNFLOWER_OIL", 20_000.0)];
