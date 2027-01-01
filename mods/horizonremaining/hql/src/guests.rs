//! Who comes to the Garden, and Jacob's contests: what visitors ask and give, what it costs, the
//! shopping list, the medals and the shops that take them.

use crate::data::{Data, brief, long, plain};
use crate::farm::{self, CROPS};
use crate::haul::{bare, price};
use crate::plots::number;
use crate::price::Prices;
use std::collections::BTreeMap;

/// What a visitor asks and gives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    pub needs: Vec<(String, i64)>,
    pub gives: Vec<(String, i64)>,
    pub brass: i64,
    pub xp: i64,
}
/// "Enchanted Carrot x12": what and how many.
fn many(line: &str) -> (String, i64) {
    let line = line.trim().trim_end_matches('\u{2764}').trim();
    let split = line.rsplit_once(" x").and_then(|(name, n)| Some((name, n.replace(',', "").parse().ok()?)));
    let front = || line.split_once("x ").and_then(|(n, name)| Some((name, n.trim_start_matches('+').replace(',', "").parse().ok()?)));
    let (name, n) = split.or_else(front).unwrap_or((line, 1));
    (bare(name), n)
}
/// Reads the button "Accept Offer".
pub fn offer(lines: &[String]) -> Option<Offer> {
    let lines: Vec<_> = lines.iter().map(|l| plain(l)).collect();
    if lines.first()?.trim() != "Accept Offer" {
        return None;
    }
    let (mut out, mut part) = (Offer::default(), 0);
    for line in lines.iter().skip(1) {
        let line = line.trim();
        if line.starts_with("Items Required") || line.starts_with("Item Required") {
            part = 1;
        } else if line.starts_with("Rewards") {
            part = 2;
        } else if line.is_empty() {
            part = if part == 1 { 1 } else { 0 };
        } else if part == 1 {
            out.needs.push(many(line));
        } else if part == 2 {
            let amount = |what: &str| line.strip_suffix(what).and_then(|n| number(n.trim().trim_start_matches('+'))).map(|n| n as i64);
            if let Some(n) = amount(" Brass").or_else(|| amount(" Copper")) {
                out.brass = n;
            } else if let Some(n) = amount(" Garden Experience") {
                out.xp = n;
            } else if !line.ends_with(" XP") && !line.ends_with("Experience") && !line.ends_with(" Bits") {
                out.gives.push(many(line.trim_start_matches('+')));
            }
        }
    }
    (!out.needs.is_empty()).then_some(out)
}
const RARE: [&str; 34] = [
    "Flowering Bouquet", "Overgrown Grass", "Green Bandana", "Dedication IV", "Music Rune", "Space Helmet", "Cultivating I", "Replenish I", "Delicate V", "Copper Dye", "Brass Dye", "Jungle Key", "Fruit Bowl", "Harvest Harbinger V",
    "Hypercharge Chip", "Quickdraw Chip", "Farming Exp Boost", "Unfulfilled Jerryseed", "Voter's Badge", "Wild Strawberry Dye", "Velvet Top Hat", "Cashmere Jacket", "Satin Trousers", "Oxford Shoes", "Carnival Ticket",
    "Visitors' Gratitude", "Farming Contest Display", "Astronaut", "Fast Food", "Jelly Greenhouse Skin", "Harbinger", "Spaceman", "Barn Skin", "Greenhouse Skin",
];
impl Offer {
    /// The rare thing it gives.
    pub fn rare(&self) -> Option<&str> {
        self.gives.iter().map(|g| g.0.as_str()).find(|g| RARE.iter().any(|r| g.contains(r)))
    }
    pub fn cost(&self, data: &Data, prices: &Prices) -> f64 {
        self.needs.iter().map(|(name, n)| price(data, prices, name) * *n as f64).sum()
    }
    /// What it costs once its own gifts are taken off, for each Brass.
    pub fn each(&self, data: &Data, prices: &Prices) -> Option<f64> {
        let back: f64 = self.gives.iter().map(|(name, n)| price(data, prices, name) * *n as f64).sum();
        (self.brass > 0).then(|| (self.cost(data, prices) - back) / self.brass as f64)
    }
    /// More of the tooltip of "Accept Offer".
    pub fn tip(&self, data: &Data, prices: &Prices, words: [&str; 2]) -> Vec<String> {
        let cost = self.cost(data, prices);
        if cost <= 0.0 {
            return Vec::new();
        }
        let mut out = vec![String::new(), format!("\u{a7}e{}\u{a7}7: \u{a7}6{} Coins", words[0], brief(cost))];
        if let Some(each) = self.each(data, prices) {
            let sign = if each < 0.0 { "\u{a7}a+" } else { "\u{a7}6" };
            out.push(format!("\u{a7}e{}\u{a7}7: {sign}{} Coins", words[1], brief(each.abs())));
        }
        out
    }
}
/// What is kept of a click: 1 to refuse what is rare or cheap, 2 to accept what is too dear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kept {
    Refusing,
    Accepting,
}
pub fn kept(offer: &Offer, data: &Data, prices: &Prices, rare: bool, dear: Option<f64>) -> Option<Kept> {
    if offer.rare().is_some() {
        return rare.then_some(Kept::Refusing);
    }
    let (most, each) = (dear?, offer.each(data, prices)?);
    if offer.cost(data, prices) <= 0.0 {
        return None;
    }
    Some(if each > most { Kept::Accepting } else { Kept::Refusing })
}
/// The shopping list: each item all visitors ask together, what it costs, and how much of it the sacks have.
pub fn shopping(offers: &BTreeMap<String, Offer>, here: &[String], data: &Data, prices: &Prices, has: &dyn Fn(&str) -> f64) -> Vec<(String, String)> {
    let mut all = BTreeMap::<&str, i64>::new();
    for (_, offer) in offers.iter().filter(|o| here.contains(o.0)) {
        for (name, n) in &offer.needs {
            *all.entry(name).or_default() += n;
        }
    }
    let mut lines: Vec<_> = all.into_iter().map(|(name, n)| (name, n, price(data, prices, name) * n as f64, has(name))).collect();
    lines.sort_by(|a, b| b.2.total_cmp(&a.2));
    let total: f64 = lines.iter().map(|l| l.2).sum();
    let mut out: Vec<_> = lines.into_iter().map(|(name, n, cost, had)| {
        let enough = had >= n as f64;
        let bag = if had > 0.0 { format!(" \u{a7}8({}{})", if enough { "\u{a7}a" } else { "\u{a7}e" }, long(had) + "\u{a7}8") } else { String::new() };
        (format!("\u{a7}f{name} \u{a7}7x{}{bag}", long(n as f64)), if cost > 0.0 { format!("\u{a7}6{}", brief(cost)) } else { String::new() })
    }).collect();
    if out.len() > 1 && total > 0.0 {
        out.push(("\u{a7}eTotal".into(), format!("\u{a7}6{} Coins", brief(total))));
    }
    out
}
/// "Duke has arrived on your Garden!"
pub fn arrives(line: &str) -> Option<String> {
    let line = plain(line);
    let name = line.trim().strip_suffix(" has arrived on your Garden!")?;
    (!name.contains(':')).then(|| name.trim().to_owned())
}

/// What the visitors brought in all, kept for each profile.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub served: i64,
    pub refused: i64,
    pub coins: i64,
    pub brass: i64,
    pub xp: i64,
}
impl Stats {
    pub fn read(text: &str) -> Self {
        let mut n = text.split_whitespace().map(|n| n.parse().unwrap_or(0));
        let mut next = || n.next().unwrap_or(0);
        Self { served: next(), refused: next(), coins: next(), brass: next(), xp: next() }
    }
    pub fn text(&self) -> String {
        format!("{} {} {} {} {}", self.served, self.refused, self.coins, self.brass, self.xp)
    }
    pub fn lines(&self, say: &dyn Fn(&str) -> String) -> Vec<String> {
        if *self == Self::default() {
            return Vec::new();
        }
        let line = |key: &str, colour: &str, value: String| format!("\u{a7}e{}\u{a7}7: {colour}{value}", say(key));
        vec![
            format!("\u{a7}6\u{a7}l{}", say("hql.guest.stats")),
            line("hql.guest.served", "\u{a7}a", long(self.served as f64)),
            line("hql.guest.refused", "\u{a7}c", long(self.refused as f64)),
            line("hql.guest.spent", "\u{a7}6", format!("{} Coins", brief(self.coins as f64))),
            format!("\u{a7}eBrass\u{a7}7: \u{a7}c{}", long(self.brass as f64)),
            format!("\u{a7}eGarden XP\u{a7}7: \u{a7}2{}", long(self.xp as f64)),
        ]
    }
}
/// Reads what a visitor gave, which comes line by line, to tell it in one.
#[derive(Default)]
pub struct Thanks {
    open: Option<(String, u64)>,
    gives: Vec<String>,
}
impl Thanks {
    /// Whether the line is of it; `true` with the name at its first one.
    pub fn hear(&mut self, flat: &str, now: u64) -> Option<Option<String>> {
        let line = plain(flat);
        let said = line.trim();
        if let Some(rest) = said.strip_prefix("OFFER ACCEPTED with ") {
            let name = rest.split(" (").next().unwrap_or(rest).trim().to_owned();
            self.open = Some((name.clone(), now));
            self.gives.clear();
            return Some(Some(name));
        }
        let (_, at) = self.open.as_ref()?;
        if now.saturating_sub(*at) > 1500 {
            return None;
        }
        if said.is_empty() || said == "REWARDS" || said.chars().all(|c| c == '\u{25ac}') {
            return Some(None);
        }
        if line.starts_with("    ") {
            // Its colours stay.
            self.gives.push(flat.trim_start().to_owned());
            return Some(None);
        }
        None
    }
    /// The one line, once all has come.
    pub fn done(&mut self, now: u64) -> Option<String> {
        let (name, _) = self.open.take_if(|o| now.saturating_sub(o.1) > 600)?;
        let gives = std::mem::take(&mut self.gives);
        Some(format!("\u{a7}6\u{a7}lVISITOR \u{a7}f{name}\u{a7}7: {}", gives.join("\u{a7}7, ")))
    }
}

/// The medals: their name, their colour, and how many bronze ones they are worth.
pub const MEDALS: [(&str, &str, u32, f64); 5] = [("BRONZE", "\u{a7}c", 0xCD_7F32, 1.0), ("SILVER", "\u{a7}f", 0xD0_D0D0, 2.0), ("GOLD", "\u{a7}6", 0xFF_AA00, 8.0), ("PLATINUM", "\u{a7}3", 0x00_AAAA, 0.0), ("DIAMOND", "\u{a7}b", 0x55_FFFF, 0.0)];
/// "GOLD (Top 10%): 123,456": the medal, and what it took.
fn bracket(line: &str) -> Option<(usize, f64)> {
    let line = plain(line);
    let (name, rest) = line.trim().split_once(" (Top ")?;
    let n = number(rest.split_once("): ")?.1)?;
    Some((MEDALS.iter().position(|m| m.0 == name.trim())?, n))
}
/// The Farming Fortune each medal of a contest took, at `speed` blocks a second.
pub fn needs(lines: &[String], speed: &dyn Fn(usize) -> f64) -> Vec<String> {
    let brackets: Vec<_> = lines.iter().filter_map(|l| bracket(l)).collect();
    let crop = lines.iter().find_map(|l| {
        let l = plain(l);
        CROPS.iter().position(|c| l.contains(c.name))
    });
    let Some(crop) = crop.filter(|_| !brackets.is_empty()) else { return Vec::new() };
    let fast = Some(speed(crop)).filter(|s| *s >= 15.0).unwrap_or(19.9);
    let mut out = vec![String::new(), format!("\u{a7}7{} \u{a7}8({} blocs/s)", "Farming Fortune", format!("{fast:.1}").replace('.', ","))];
    out.extend(brackets.into_iter().map(|(m, n)| {
        let fortune = (n / fast / 60.0 * 100.0 / 20.0 / CROPS[crop].base - 100.0).max(0.0);
        format!("{}{}\u{a7}7: \u{a7}6{}\u{2618}", MEDALS[m].1, MEDALS[m].0, long(fortune.ceil()))
    }));
    out
}
/// The medal a contest of the menu gave, and whether it waits to be claimed.
pub fn medal(lines: &[String]) -> (Option<usize>, bool) {
    let lines: Vec<_> = lines.iter().map(|l| plain(l)).collect();
    let won = lines.iter().find_map(|l| l.split_once("You placed in the ").and_then(|r| MEDALS.iter().position(|m| r.1.contains(m.0))));
    (won, lines.iter().any(|l| l.contains("Click to claim")))
}
/// The contest the scoreboard tells of: the crop, the time left, what was collected, the medal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contest {
    pub crop: usize,
    pub left: u64,
    pub count: f64,
    pub medal: Option<usize>,
}
pub fn contest(rows: &[String]) -> Option<Contest> {
    let rows: Vec<_> = rows.iter().map(|r| plain(r)).collect();
    let at = rows.iter().position(|r| r.contains("Jacob's Contest"))?;
    let mut out = None;
    for row in rows.iter().skip(at + 1).take(3) {
        let row = row.trim().trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
        if let Some((name, left)) = row.rsplit_once(' ').and_then(|(name, left)| Some((farm::named(name)?, crate::plots::seconds(left)?))) {
            out = Some(Contest { crop: name, left, ..Contest::default() });
        } else if let Some(c) = &mut out {
            let medal = MEDALS.iter().position(|m| row.starts_with(m.0));
            c.medal = medal.or(c.medal);
            if medal.is_some() || row.starts_with("Collected") {
                c.count = row.rsplit(' ').next().and_then(number).unwrap_or(0.0);
            }
        }
    }
    out
}
/// How many a contest's record takes for one hundredth of fortune.
const RECORDS: [f64; 13] = [100.0, 300.0, 300.0, 300.0, 100.0, 500.0, 300.0, 200.0, 200.0, 100.0, 200.0, 200.0, 200.0];
/// Hears Jacob at the end of a contest.
#[derive(Default)]
pub struct Jacob {
    got: Option<f64>,
}
impl Jacob {
    /// What a record brings, once he told the one before.
    pub fn hear(&mut self, line: &str, crop: Option<usize>) -> Option<String> {
        let line = plain(line);
        let said = line.trim().strip_prefix("[NPC] Jacob: ")?;
        if let Some(rest) = said.strip_prefix("You collected ") {
            self.got = rest.split(' ').next().and_then(number);
            return None;
        }
        let old = number(said.strip_prefix("Your previous Personal Best was ")?.trim_end_matches('.'))?;
        let got = self.got.take()?;
        let gain = crop.map(|c| (got - old) / RECORDS[c] / 100.0).filter(|g| *g > 0.0);
        Some(format!("\u{a7}6Record\u{a7}7: \u{a7}a+{}{}", long(got - old), gain.map(|g| format!(" \u{a7}7(\u{a7}6+{g:.2}\u{2618}\u{a7}7)").replace('.', ",")).unwrap_or_default()))
    }
}
/// How many of the crop a whole contest gives at this speed and fortune.
pub fn score(crop: usize, fortune: f64, speed: f64) -> f64 {
    farm::yields(crop, fortune, speed) * 1200.0
}
/// The units of the shops: how many one line of a cost is worth.
pub fn medals(what: &str) -> Option<f64> {
    let what = what.to_uppercase();
    what.contains("MEDAL").then(|| MEDALS.iter().find(|m| what.contains(m.0)).map_or(1.0, |m| m.3))
}
pub fn brass(what: &str) -> Option<f64> {
    ["Brass", "Copper"].contains(&what).then_some(1.0)
}
pub fn hunted(what: &str) -> Option<f64> {
    ["Pest", "Pests"].contains(&what).then_some(1.0)
}
