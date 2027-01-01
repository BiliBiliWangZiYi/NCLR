//! Farming's own sums: the crops, their tools, how fast they come and what they bring, the
//! milestones, the hoes' levels, the rare drops and the armour they make.

use crate::data::{Data, Way, brief, long, plain, time};
use crate::levels;
use crate::price::Prices;
use std::collections::{BTreeMap, VecDeque};

/// A crop: its name, the item it gives, its tool, the rare drop, how many a block gives, whether it
/// is planted again out of the harvest, how many times wheat's its milestones take, its enchanted
/// item, the turbo book for it, and the speed most farms are made for.
#[derive(Debug, PartialEq)]
pub struct Crop {
    pub name: &'static str,
    pub id: &'static str,
    pub tool: &'static str,
    pub rare: &'static str,
    pub base: f64,
    pub again: bool,
    pub kind: &'static str,
    pub rich: &'static str,
    pub turbo: &'static str,
    pub speed: u32,
    pub angle: [&'static str; 2],
}
const fn crop(name: &'static str, id: &'static str, tool: &'static str, rare: &'static str, sums: (f64, bool, &'static str), rich: &'static str, turbo: &'static str, speed: u32, angle: [&'static str; 2]) -> Crop {
    Crop { name, id, tool, rare, base: sums.0, again: sums.1, kind: sums.2, rich, turbo, speed, angle }
}
pub const CROPS: [Crop; 13] = [
    crop("Wheat", "WHEAT", "HOE_WHEAT", "CROPIE", (1.0, false, "x1"), "ENCHANTED_WHEAT", "turbo_wheat", 93, ["90", "3"]),
    crop("Carrot", "CARROT_ITEM", "HOE_CARROT", "CROPIE", (3.0, true, "own"), "ENCHANTED_CARROT", "turbo_carrot", 93, ["90", "3"]),
    crop("Potato", "POTATO_ITEM", "HOE_POTATO", "CROPIE", (3.0, true, "own"), "ENCHANTED_POTATO", "turbo_potato", 93, ["90", "3"]),
    crop("Nether Wart", "NETHER_STALK", "HOE_WARTS", "FERMENTO", (2.5, true, "x3"), "ENCHANTED_NETHER_STALK", "turbo_warts", 93, ["90", "0"]),
    crop("Pumpkin", "PUMPKIN", "PUMPKIN_DICER", "SQUASH", (1.0, false, "x1"), "ENCHANTED_PUMPKIN", "turbo_pumpkin", 155, ["90", "-58,5"]),
    crop("Melon Slice", "MELON", "MELON_DICER", "SQUASH", (5.0, false, "x5"), "ENCHANTED_MELON", "turbo_melon", 155, ["90", "-58,5"]),
    crop("Cocoa Beans", "INK_SACK:3", "COCO_CHOPPER", "SQUASH", (3.0, true, "x3"), "ENCHANTED_COCOA", "turbo_coco", 155, ["180", "-45"]),
    crop("Sugar Cane", "SUGAR_CANE", "HOE_CANE", "FERMENTO", (2.0, false, "x2"), "ENCHANTED_SUGAR", "turbo_cane", 328, ["45", "0"]),
    crop("Cactus", "CACTUS", "CACTUS_KNIFE", "FERMENTO", (2.0, false, "x2"), "ENCHANTED_CACTUS_GREEN", "turbo_cactus", 464, ["90", "0"]),
    crop("Mushroom", "MUSHROOM_COLLECTION", "FUNGI_CUTTER", "FERMENTO", (1.0, false, "x1"), "ENCHANTED_RED_MUSHROOM", "turbo_mushrooms", 233, ["60", "0"]),
    crop("Sunflower", "DOUBLE_PLANT", "HOE_SUNFLOWER", "HELIANTHUS", (2.0, true, "x1"), "ENCHANTED_SUNFLOWER", "turbo_sunflower", 328, ["45", "0"]),
    crop("Moonflower", "MOONFLOWER", "HOE_SUNFLOWER", "HELIANTHUS", (2.0, true, "x1"), "ENCHANTED_MOONFLOWER", "turbo_moonflower", 328, ["45", "0"]),
    crop("Wild Rose", "WILD_ROSE", "HOE_WILD_ROSE", "HELIANTHUS", (2.0, true, "x2"), "ENCHANTED_WILD_ROSE", "turbo_rose", 328, ["45", "0"]),
];
/// The switch of each crop's contests.
pub const WANTED: [&str; 13] = ["jacob_c_0", "jacob_c_1", "jacob_c_2", "jacob_c_3", "jacob_c_4", "jacob_c_5", "jacob_c_6", "jacob_c_7", "jacob_c_8", "jacob_c_9", "jacob_c_10", "jacob_c_11", "jacob_c_12"];
pub const MUSHROOM: usize = 9;
pub const SUNFLOWER: usize = 10;
pub const MOONFLOWER: usize = 11;

/// The place of the crop called `name`: "Melon" and "Melon Slice" are one.
pub fn named(name: &str) -> Option<usize> {
    let name = name.trim().to_lowercase();
    CROPS.iter().position(|c| c.name.to_lowercase() == name).or_else(|| match name.as_str() {
        "melon" => named("Melon Slice"),
        "cocoa" | "cocoa bean" => named("Cocoa Beans"),
        "wart" => named("Nether Wart"),
        "cane" => named("Sugar Cane"),
        "mushrooms" => Some(MUSHROOM),
        "rose" => named("Wild Rose"),
        _ => None,
    })
}
/// The crop a tool is for; the same hoe serves the Sunflower by day and the Moonflower by `night`.
pub fn tooled(id: &str, night: bool) -> Option<usize> {
    let n = CROPS.iter().position(|c| id.contains(c.tool))?;
    Some(if n == SUNFLOWER && night { MOONFLOWER } else { n })
}
/// Whether an item is made to farm with, for one crop or for all.
pub fn farms(id: &str) -> bool {
    tooled(id, false).is_some() || ["GARDENING_HOE", "GARDENING_AXE", "ROOKIE_HOE", "BINGHOE", "DAEDALUS_AXE", "STARRED_DAEDALUS_AXE"].iter().any(|t| id.contains(t))
}
/// The crop a block is, by the text of its state: "minecraft:wheat[age=7]".
pub fn grown(state: &str, night: bool) -> Option<usize> {
    let name = state.split('[').next()?.trim_start_matches("minecraft:");
    Some(match name {
        "wheat" => 0,
        "carrots" => 1,
        "potatoes" => 2,
        "nether_wart" => 3,
        "carved_pumpkin" | "pumpkin" => 4,
        "melon" => 5,
        "cocoa" => 6,
        "sugar_cane" => 7,
        "cactus" => 8,
        "red_mushroom" | "brown_mushroom" => MUSHROOM,
        "sunflower" => if night { MOONFLOWER } else { SUNFLOWER },
        "rose_bush" => 12,
        _ => return None,
    })
}
/// Whether a crop is ripe; those that don't age always are.
pub fn ripe(state: &str) -> bool {
    let age = state.split_once("age=").and_then(|(_, a)| a.split([',', ']']).next()?.parse::<u32>().ok());
    let full = match grown(state, false) {
        Some(0..=2) => 7,
        Some(3) => 3,
        Some(6) => 2,
        _ => return true,
    };
    age.is_none_or(|a| a >= full)
}

/// How fast blocks are broken: the times of the last ones, and the columns they were in.
#[derive(Default)]
pub struct Pace {
    broken: VecDeque<(u64, [i32; 2])>,
    pub crop: Option<usize>,
    /// The last speed worth telling.
    steady: f64,
}
/// Over how long it is counted, and after how long of nothing the farming has stopped.
const OVER: u64 = 10_000;
const STOPS: u64 = 3000;
impl Pace {
    /// A block of `crop` went at `[x, z]`: canes that fall on top of each other count once.
    pub fn broke(&mut self, crop: usize, at: [i32; 2], now: u64) -> bool {
        if self.crop != Some(crop) {
            *self = Self { crop: Some(crop), ..Self::default() };
        }
        if self.broken.iter().rev().take(6).any(|b| b.1 == at && now.saturating_sub(b.0) < 300) {
            return false;
        }
        if self.broken.back().is_some_and(|b| now.saturating_sub(b.0) >= STOPS) {
            self.broken.clear();
        }
        self.broken.push_back((now, at));
        while self.broken.front().is_some_and(|b| now.saturating_sub(b.0) > OVER) {
            self.broken.pop_front();
        }
        let (Some(first), n) = (self.broken.front(), self.broken.len()) else { return true };
        let past = now.saturating_sub(first.0);
        if past >= 2000 {
            self.steady = ((n - 1) as f64 * 1000.0 / past as f64).min(20.0);
        }
        true
    }
    pub fn farming(&self, now: u64) -> bool {
        self.broken.back().is_some_and(|b| now.saturating_sub(b.0) < STOPS)
    }
    /// Blocks a second, once there is enough to tell; what it was before a pause.
    pub fn speed(&self) -> f64 {
        self.steady
    }
}
/// The part of the fortune lost to so many pests, their number brought down by the bonus pest chance.
pub fn malus(pests: u32, bonus: u32) -> f64 {
    match pests.saturating_sub(bonus / 100) {
        0..=3 => 0.0,
        4 => 0.05,
        5 => 0.15,
        6 => 0.3,
        7 => 0.5,
        _ => 0.75,
    }
}
/// How many of a crop come in a second.
pub fn yields(crop: usize, fortune: f64, speed: f64) -> f64 {
    (100.0 + fortune) * CROPS[crop].base * speed / 100.0
}
/// What one of a crop sells for, made into its enchanted form or not, to the bazaar or a shopkeeper.
pub fn each(crop: usize, prices: &Prices) -> f64 {
    let c = &CROPS[crop];
    // The mushroom's collection is no item of its own.
    let ids: &[&str] = if crop == MUSHROOM { &["RED_MUSHROOM", "BROWN_MUSHROOM"] } else { &[c.id] };
    let sold = |id: &str| prices.bazaar(id).map_or(0.0, |b| b.sell).max(prices.npc(id).unwrap_or(0.0));
    let raw = ids.iter().map(|id| sold(id)).fold(0.0, f64::max);
    // A green dye is smelted out of a cactus: one for one. Sugar is made out of canes likewise.
    raw.max(sold(c.rich) / 160.0)
}
/// What an hour of a crop brings; `bountiful`: the tool gives coins too.
pub fn money(crop: usize, fortune: f64, speed: f64, bountiful: bool, prices: &Prices) -> f64 {
    let replant = if CROPS[crop].again { speed } else { 0.0 };
    let crops = (yields(crop, fortune, speed) - replant).max(0.0);
    crops * 3600.0 * (each(crop, prices) + if bountiful { 0.2 } else { 0.0 })
}

/// A crop's milestone as the player list tells it: its tier, and how far the next one is, of 1.
pub fn milestone(line: &str) -> Option<(usize, u32, Option<f64>)> {
    let (what, far) = plain(line).trim().rsplit_once(": ").map(|(a, b)| (a.to_owned(), b.trim().to_owned()))?;
    let (name, tier) = what.rsplit_once(' ')?;
    let far = if far == "MAX" { None } else { Some(far.strip_suffix('%')?.parse::<f64>().ok()? / 100.0) };
    Some((named(name)?, tier.parse().ok()?, far))
}
/// What the player's Garden was seen to be, crop by crop.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Known {
    pub tier: u32,
    /// How far the next tier is, of 1; below 0 when there is none.
    pub part: f64,
    pub fortune: f64,
    pub speed: f64,
    /// The speed the player's farm is made for, 0 for the usual one.
    pub walks: u32,
    /// Where the farm starts and where it was last worked at.
    pub start: Option<[i32; 3]>,
    pub last: Option<[i32; 3]>,
    /// Where its rows end, and along which side.
    pub row: Option<(bool, f64, f64)>,
}
impl Known {
    fn missing(&self, crop: usize) -> Option<f64> {
        let need = levels::crop_step(CROPS[crop].id, CROPS[crop].kind, self.tier)?;
        (self.part >= 0.0).then(|| need * (1.0 - self.part))
    }
    /// How long the next milestone takes at the speed and fortune last seen, in seconds.
    pub fn takes(&self, crop: usize) -> Option<f64> {
        let fast = yields(crop, self.fortune, self.speed);
        if self.speed <= 0.0 { None } else { Some(self.missing(crop)? / fast) }
    }
}
/// The Garden experience a milestone gives.
fn gives(tier: u32) -> f64 {
    f64::from(if tier > 30 { 300 } else { tier * 10 })
}
/// The crops whose next milestone comes soonest: for SkyBlock's level each counts alike, for the
/// Garden's (`garden`) by the experience it gives.
pub fn best(known: &[Known; 13], garden: bool) -> Vec<(usize, f64)> {
    let mut all: Vec<_> = known.iter().enumerate().filter_map(|(n, k)| Some((n, k.takes(n)?))).collect();
    let rank = |c: &(usize, f64)| if garden { c.1 / gives(known[c.0].tier + 1) } else { c.1 };
    all.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
    all
}
fn spot(at: Option<[i32; 3]>) -> String {
    at.map_or("-".into(), |[x, y, z]| format!("{x},{y},{z}"))
}
fn unspot(text: &str) -> Option<[i32; 3]> {
    let mut all = text.split(',').map(|n| n.parse().ok());
    Some([all.next()??, all.next()??, all.next()??])
}
pub fn write(known: &[Known; 13]) -> String {
    let line = |(k, c): (&Known, &Crop)| {
        let row = k.row.map_or("-".into(), |(along, from, to)| format!("{},{from:.1},{to:.1}", u8::from(along)));
        format!("{} {} {:.4} {} {:.2} {} {} {} {row}\n", c.id, k.tier, k.part, k.fortune, k.speed, k.walks, spot(k.start), spot(k.last))
    };
    known.iter().zip(&CROPS).filter(|k| *k.0 != Known::default()).map(line).collect()
}
pub fn read(text: &str) -> [Known; 13] {
    let mut out = [Known::default(); 13];
    for line in text.lines() {
        let w: Vec<_> = line.split(' ').collect();
        let (Some(n), true) = (CROPS.iter().position(|c| Some(&c.id) == w.first()), w.len() >= 9) else { continue };
        let number = |n: usize| w[n].parse::<f64>().unwrap_or(0.0);
        let row: Vec<f64> = w[8].split(',').filter_map(|n| n.parse().ok()).collect();
        out[n] = Known {
            tier: number(1) as u32, part: number(2), fortune: number(3), speed: number(4), walks: number(5) as u32,
            start: unspot(w[6]), last: unspot(w[7]),
            row: if let [along, from, to] = row[..] { Some((along > 0.0, from, to)) } else { None },
        };
    }
    out
}

/// Learns where a farm's rows end by where the player turns back.
#[derive(Default)]
pub struct Rows {
    from: Option<[f64; 2]>,
    last: [f64; 2],
    way: f64,
    turned: Option<(bool, f64)>,
}
impl Rows {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    /// The player farms at `at`, x and z: the row's two ends once both were seen.
    pub fn walk(&mut self, at: [f64; 2]) -> Option<(bool, f64, f64)> {
        let Some(from) = self.from else {
            (self.from, self.last) = (Some(at), at);
            return None;
        };
        let went = [at[0] - from[0], at[1] - from[1]];
        // Along x, or along z.
        let along = went[0].abs() >= went[1].abs();
        let axis = usize::from(!along);
        let step = at[axis] - self.last[axis];
        if step.abs() < 0.05 {
            return None;
        }
        let back = self.way != 0.0 && step.signum() != self.way;
        let end = self.last[axis];
        (self.last, self.way) = (at, step.signum());
        if !back || (end - from[axis]).abs() < 10.0 {
            return None;
        }
        let other = self.turned.replace((along, end));
        self.from = Some(at);
        other.filter(|o| o.0 == along && (o.1 - end).abs() >= 10.0).map(|o| (along, o.1.min(end), o.1.max(end)))
    }
    /// How far the end the player goes to is.
    pub fn left(&self, (along, from, to): (bool, f64, f64), at: [f64; 2]) -> Option<f64> {
        let here = at[usize::from(!along)];
        if here < from - 1.0 || here > to + 1.0 || self.way == 0.0 {
            return None;
        }
        Some(if self.way > 0.0 { to - here } else { here - from }.max(0.0))
    }
}

/// The experience a farming tool's next level takes, by its level.
pub fn hoe(level: u32) -> f64 {
    const STEPS: [u32; 49] = [
        1000, 2000, 3000, 5000, 8000, 12_000, 16_000, 20_000, 25_000, 40_000, 60_000, 80_000, 100_000, 120_000, 140_000, 160_000, 180_000, 200_000, 250_000, 300_000,
        350_000, 400_000, 450_000, 500_000, 550_000, 600_000, 650_000, 700_000, 750_000, 800_000, 850_000, 900_000, 950_000, 1_000_000, 1_050_000, 1_100_000, 1_150_000,
        1_200_000, 1_250_000, 1_300_000, 1_500_000, 2_000_000, 2_500_000, 3_000_000, 3_500_000, 4_000_000, 4_500_000, 5_000_000, 5_500_000,
    ];
    f64::from(level.checked_sub(1).and_then(|n| STEPS.get(n as usize)).copied().unwrap_or(200_000))
}
/// What the tool in hand says of its level. `up`: the words when it waits to be upgraded.
pub fn hoe_line(level: u32, xp: f64, up: &str) -> String {
    let next = hoe(level);
    if xp > next {
        return format!("\u{a7}eHoe {level}\u{a7}7: \u{a7}c\u{a7}l{up}");
    }
    format!("\u{a7}eHoe {level}\u{a7}7: \u{a7}b{}\u{a7}7/{} \u{a7}8({:.1}%)", long(xp), brief(next), xp / next * 100.0).replace('.', ",")
}

/// The enchantments that give fortune with a tool, by their name in the item, and each level's.
const BOOKS: [(&str, &str, f64); 4] = [("harvesting", "Harvesting", 12.5), ("sunder", "Sunder", 12.5), ("cultivating", "Cultivating", 2.0), ("pesterminator", "Pesterminator", 2.0)];
const DEDICATION: [f64; 5] = [0.0, 0.5, 0.75, 1.0, 2.0];
/// The fortune a tool gives its own crop: what its tooltip says, and what it leaves out.
pub fn tool_tip(crop: usize, lines: &[String], enchants: &dyn Fn(&str) -> i64, tier: u32, words: [&str; 2]) -> Vec<String> {
    let shown = lines.iter().map(|l| plain(l)).find_map(|l| {
        let rest = l.trim().strip_prefix("Farming Fortune: +")?.to_owned();
        rest.split([' ', '\u{2618}']).next()?.replace(',', "").parse::<f64>().ok()
    });
    let turbo = enchants(CROPS[crop].turbo) as f64 * 5.0;
    let dedication = DEDICATION.get(enchants("dedication").max(0) as usize).copied().unwrap_or(0.0) * f64::from(tier);
    let total = shown.unwrap_or(0.0) + turbo + dedication;
    if total <= 0.0 {
        return Vec::new();
    }
    let n = |n: f64| format!("{:.1}", n).trim_end_matches('0').trim_end_matches('.').replace('.', ",");
    let mut out = vec![String::new(), format!("\u{a7}6{} {}\u{a7}7: \u{a7}6+{}", words[0], CROPS[crop].name, n(total))];
    let parts = BOOKS.map(|(id, name, each)| (name, enchants(id) as f64 * each)).into_iter().chain([("Turbo", turbo), ("Dedication", dedication)]);
    let parts: Vec<_> = parts.filter(|p| p.1 > 0.0).map(|(name, v)| format!("\u{a7}7{name} \u{a7}6+{}", n(v))).collect();
    if !parts.is_empty() {
        out.push(format!("\u{a7}8{} {}", words[1], parts.join("\u{a7}8, ")));
    }
    out
}

/// A rare drop of farming, out of a message without colours.
#[derive(Debug, PartialEq)]
pub enum Rare {
    /// Of a crop, or of a pest: what and how many.
    Crop(String, i64),
    /// While the Crop Fever lasts.
    Fever(String, i64),
    Caught(u64),
    Cured,
}
pub fn rare(line: &str) -> Option<Rare> {
    let line = plain(line);
    let line = line.trim();
    if let Some(rest) = line.strip_prefix("WOAH! You caught a case of the CROP FEVER for ") {
        return Some(Rare::Caught(rest.split(' ').next()?.parse().ok()?));
    }
    if line.starts_with("GONE! Your CROP FEVER") {
        return Some(Rare::Cured);
    }
    let many = |text: &str| {
        let text = text.trim().trim_end_matches('!').trim();
        // "Cropie (+62)", "Mutant Nether Wart x9 (+134)", "48x Enchanted Melon Slice"
        let text = text.split(" (").next().unwrap_or(text).trim();
        if let Some((n, name)) = text.split_once("x ").and_then(|(n, name)| Some((n.replace(',', "").parse().ok()?, name))) {
            return (name.trim().to_owned(), n);
        }
        match text.rsplit_once(" x").and_then(|(name, n)| Some((name, n.replace(',', "").parse().ok()?))) {
            Some((name, n)) => (name.trim().to_owned(), n),
            None => (text.to_owned(), 1),
        }
    };
    let (_, what) = line.split_once("RARE CROP! ").filter(|(before, _)| ["", "VERY "].contains(before)).or_else(|| line.split_once(" DROP! You dropped "))?;
    let (name, n) = many(what);
    if name.is_empty() {
        return None;
    }
    Some(if line.contains("RARE CROP!") { Rare::Crop(name, n) } else { Rare::Fever(name, n) })
}

/// The farming armours, each made out of the one before.
const ARMOURS: [&str; 5] = ["MELON", "CROPIE", "SQUASH", "FERMENTO", "HELIANTHUS"];
/// What is left to find for the armour after the one worn: what, how many are had, and needed.
pub fn armour(data: &Data, worn: &[String], has: &dyn Fn(&str) -> f64) -> Option<(String, Vec<(String, f64, f64)>)> {
    let next = ARMOURS.iter().rposition(|a| worn.iter().filter(|w| w.starts_with(&format!("{a}_"))).count() >= 4).map_or(0, |n| n + 1);
    let set = ARMOURS.get(next)?;
    let mut needs = BTreeMap::<&str, f64>::new();
    for piece in ["HELMET", "CHESTPLATE", "LEGGINGS", "BOOTS"].map(|p| format!("{set}_{p}")) {
        if worn.contains(&piece) {
            continue;
        }
        let recipe = data.find(&piece).and_then(|i| data.ways(i, false).iter().map(|r| &data.recipes[*r as usize]).find(|r| r.way == Way::Craft));
        for part in recipe.iter().flat_map(|r| r.parts.iter().flatten()) {
            // The armour before is worn already, or shows by itself.
            if !ARMOURS.iter().any(|a| part.id.starts_with(&format!("{a}_"))) {
                *needs.entry(part.id).or_default() += part.count;
            }
        }
    }
    let name = |id: &str| data.find(id).map_or_else(|| id.to_owned(), |i| plain(data.item(i).name));
    let needs: Vec<_> = needs.into_iter().map(|(id, n)| (name(id), has(id), n)).collect();
    (!needs.is_empty()).then(|| (format!("{}{} Armor", &set[..1], set[1..].to_lowercase()), needs))
}

/// The seasons and what the Atmospheric Filter gives in each, by the month.
pub fn filter(date: &str) -> Option<(&'static str, &'static str)> {
    [("Spring", "+25 Farming Fortune"), ("Summer", "+20 Farming Wisdom"), ("Autumn", "Pests +15%"), ("Winter", "Brass +5%")].into_iter().find(|s| date.contains(s.0))
}

/// "+12 Farming (1,234/5,000)" in the action bar: what came, and how much there is of the level.
pub fn skill(bar: &str) -> Option<(f64, Option<f64>)> {
    let bar = plain(bar);
    let (before, after) = bar.split_once(" Farming (")?;
    let came = before.rsplit('+').next()?.replace(',', "").parse().ok()?;
    let have = after.split_once('/').and_then(|(n, _)| n.replace(',', "").parse().ok());
    Some((came, have))
}
/// Adds up the experience of the action bar, which says each gain several times.
#[derive(Default)]
pub struct Wisdom {
    have: Option<f64>,
    told: String,
    gains: VecDeque<(u64, f64)>,
}
impl Wisdom {
    pub fn hear(&mut self, bar: &str, now: u64) {
        let Some((came, have)) = skill(bar) else { return };
        let gain = match (self.have, have) {
            (Some(old), Some(new)) if new > old => new - old,
            (Some(old), Some(new)) if new == old => return,
            (_, Some(_)) => came,
            _ if self.told == bar => return,
            _ => came,
        };
        bar.clone_into(&mut self.told);
        self.have = have.or(self.have);
        self.gains.push_back((now, gain));
        self.gains.retain(|g| now.saturating_sub(g.0) < 60_000);
    }
    /// An hour's worth, by the last minute.
    pub fn hourly(&self, now: u64) -> Option<f64> {
        let first = self.gains.front().filter(|g| now.saturating_sub(g.0) < 60_000)?.0;
        let past = self.gains.back()?.0.saturating_sub(first);
        let sum: f64 = self.gains.iter().skip(1).map(|g| g.1).sum();
        (past >= 5000).then(|| sum * 3_600_000.0 / past as f64)
    }
}

/// What the block of the farm says, line by line, each with its switch.
pub struct View<'a> {
    pub crop: usize,
    pub known: &'a Known,
    pub farming: bool,
    pub xp: Option<f64>,
    pub money: f64,
}
pub fn farm_lines(v: &View<'_>, on: &dyn Fn(&str) -> bool, say: &dyn Fn(&str) -> String) -> Vec<String> {
    let c = &CROPS[v.crop];
    let mut out = vec![format!("\u{a7}6\u{a7}l{}{}", c.name, if v.farming { "" } else { " \u{a7}8(Pause)" })];
    if on("farm_speed") && v.known.speed > 0.0 {
        out.push(format!("\u{a7}e{}\u{a7}7: \u{a7}b{} \u{a7}8({} {})", say("hql.farm.crops"), brief(yields(v.crop, v.known.fortune, v.known.speed) * 60.0), format!("{:.1}", v.known.speed).replace('.', ","), say("hql.farm.blocks")));
        if let Some(xp) = v.xp {
            out.push(format!("\u{a7}eFarming XP\u{a7}7: \u{a7}b{}\u{a7}7/h", brief(xp)));
        }
    }
    if on("farm_money") && v.money > 0.0 {
        out.push(format!("\u{a7}eProfit\u{a7}7: \u{a7}6{} Coins\u{a7}7/h", brief(v.money)));
    }
    if on("farm_milestone") && v.known.tier > 0 {
        let left = v.known.takes(v.crop).filter(|_| v.known.part >= 0.0).map(|s| format!(" \u{a7}7- \u{a7}b{}", time(s.ceil()))).unwrap_or_default();
        let part = if v.known.part < 0.0 { "\u{a7}aMAX".to_owned() } else { format!("\u{a7}b{:.1}%", v.known.part * 100.0).replace('.', ",") };
        out.push(format!("\u{a7}eMilestone {}\u{a7}7: {part}{left}", v.known.tier));
    }
    out
}
/// The crop to farm next, for each of the two levels.
pub fn best_lines(known: &[Known; 13]) -> Vec<String> {
    let line = |garden: bool| {
        let best = best(known, garden);
        let list: Vec<_> = best.iter().take(2).map(|(n, s)| format!("\u{a7}f{} \u{a7}b{}", CROPS[*n].name, time(s.ceil()))).collect();
        (!list.is_empty()).then(|| format!("\u{a7}e{}\u{a7}7: {}", if garden { "Garden" } else { "SkyBlock" }, list.join("\u{a7}7, ")))
    };
    [true, false].into_iter().filter_map(line).collect()
}
