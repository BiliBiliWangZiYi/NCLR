//! What is in the player's sacks, as last seen in their menus, and what it sells for.

use crate::data::{Data, long, plain};
use crate::json::{Json, quoted};
use crate::price::{Prices, coins, market, own_market, spaced};
use crate::stack::ids;
use crate::ui::World;
use mod_api::{Compound, Text, text::TextHover};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

/// How often the open sack is read, and how long a change waits to be written, in milliseconds.
const LOOK: u64 = 250;
const WAIT: u64 = 3000;
const SIZES: [&str; 6] = ["Beginner ", "Small ", "Medium ", "Extra Large ", "Large ", "Greater "];

/// What each sack can hold, by the id it has whatever its size. From the NotEnoughUpdates items.
static CONTENTS: LazyLock<HashMap<String, Vec<&'static str>>> = LazyLock::new(|| {
    let lines = include_str!("../assets/hql/sacks.tsv").lines().filter_map(|l| l.split_once('\t'));
    lines.map(|(id, all)| (sizeless(id), all.split(',').collect())).collect()
});
/// `LARGE_COMBAT_SACK` as `COMBAT_SACK`.
fn sizeless(id: &str) -> String {
    let size = SIZES.iter().find_map(|s| id.strip_prefix(s.to_uppercase().replace(' ', "_").as_str()));
    size.unwrap_or(id).to_owned()
}
/// "Large Gemstone Sack" and the title "Gemstones Sack" as "gemstone sack".
pub fn family(name: &str) -> Option<String> {
    let name = plain(name);
    let name = name.trim();
    let name = SIZES.iter().find_map(|s| name.strip_prefix(s)).unwrap_or(name);
    let kind = name.strip_suffix(" Sack")?.trim_end_matches('s').to_lowercase();
    Some(format!("{kind} sack"))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Open {
    /// The Sack of Sacks.
    All,
    One(String),
}
/// The sack menu titled `title`, if it is one.
pub fn shown(title: &str) -> Option<Open> {
    let title = plain(title);
    // "Mining Sack (1/2)"
    let title = title.split(" (").next()?.trim();
    if title == "Sack of Sacks" { Some(Open::All) } else { family(title).map(Open::One) }
}

/// "1,234", "20.2k"
fn number(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', "").to_lowercase();
    let (n, unit) = match text.char_indices().last()? {
        (at, 'k') => (&text[..at], 1e3),
        (at, 'm') => (&text[..at], 1e6),
        (at, 'b') => (&text[..at], 1e9),
        _ => (&text[..], 1.0),
    };
    n.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0).map(|n| n * unit)
}

/// So many of one thing in a sack.
#[derive(Clone, Debug, PartialEq)]
pub struct Stored {
    /// What tells it from the others under the same icon: "Rough", "II"; empty when alone.
    pub label: String,
    /// What the markets call it.
    pub id: String,
    pub count: f64,
}
/// What an item of a sack's menu says is stored: `lines` are its name and description.
pub fn stored(data: &Data, tag: Option<&Compound>, lines: &[String]) -> Vec<Stored> {
    let Some((name, lore)) = lines.split_first() else { return Vec::new() };
    let name = plain(name);
    let named = |name: &str| data.named(name).and_then(|i| market(data, data.item(i).id).into_iter().next());
    let mut out = Vec::new();
    for line in lore {
        let line = plain(line);
        let Some((label, rest)) = line.trim().split_once(':') else { continue };
        let of = rest.contains('/');
        let Some(count) = number(rest.trim().split(['/', ' ']).next().unwrap_or("")) else { continue };
        let id = match label {
            "Stored" if of => tag.and_then(|t| own_market(t, 1)).or_else(|| named(&name)),
            "I" | "II" | "III" if of => named(&format!("{} {label}", name.trim())),
            "Rough" | "Flawed" | "Fine" | "Flawless" | "Perfect" => {
                let words: Vec<&str> = name.split_whitespace().collect();
                let at = words.iter().position(|w| w.starts_with("Gemstone"));
                at.and_then(|at| at.checked_sub(1)).map(|at| format!("{label}_{}_GEM", words[at]).to_uppercase())
            }
            _ => None,
        };
        if let Some(id) = id {
            out.push(Stored { label: if label == "Stored" { String::new() } else { label.to_owned() }, id, count });
        }
    }
    out
}

/// What a message of the sacks says came or went, in what shows over it.
pub fn moved(data: &Data, message: &Text) -> Vec<(String, f64)> {
    if !plain(&message.plain()).trim_start().starts_with("[Sacks]") {
        return Vec::new();
    }
    hovers(message).iter().flat_map(|text| moves(data, text)).collect()
}
/// What a message shows under the pointer, all its pieces together.
pub fn hovers(message: &Text) -> Vec<String> {
    fn walk(text: &Text, out: &mut BTreeSet<String>) {
        if let Some(TextHover::Text(over, ..)) = &text.style.hover {
            out.insert(over.plain());
        }
        text.visit_children(|child, _| walk(child, out));
    }
    // Several pieces of the message may show the same.
    let mut all = BTreeSet::new();
    walk(message, &mut all);
    all.into_iter().collect()
}
/// The lines like "+1,234 Bone (Combat Sack)" in `text`.
pub fn moves(data: &Data, text: &str) -> Vec<(String, f64)> {
    let line = |line: &str| {
        let line = plain(line);
        let line = line.trim();
        let (sign, rest) = match line.strip_prefix('+') {
            Some(rest) => (1.0, rest),
            None => (-1.0, line.strip_prefix('-')?),
        };
        let (count, name) = rest.trim().split_once(' ')?;
        let name = name.rsplit_once(" (").map_or(name, |n| n.0);
        let id = market(data, data.item(data.named(name)?).id).into_iter().next()?;
        Some((id, sign * number(count)?))
    };
    text.lines().filter_map(line).collect()
}

/// A line of the panel beside an open sack.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub item: Option<u32>,
    pub name: String,
    /// How many, or 0 for a whole sack.
    pub count: f64,
    /// What it all comes to; 0 when nobody buys it.
    pub value: f64,
    /// Whether the bazaar has it.
    pub sold: bool,
}
/// The panel, once it has its place.
pub struct Panel {
    pub rect: [f32; 4],
    pub total: f64,
    pub lines: Vec<Line>,
    pub fit: usize,
}

#[derive(Default)]
pub struct Sacks {
    pub panel: Option<Panel>,
    pub scroll: usize,
    /// What the panel was last about.
    pub about: Option<Open>,
    /// Where they are kept, another for each profile.
    file: String,
    /// By sack, how many of what the markets call so.
    all: BTreeMap<String, BTreeMap<String, f64>>,
    since: Option<u64>,
    looked: u64,
    pub open: Option<Open>,
}
impl Sacks {
    /// The sacks of the profile whose file this is.
    pub fn at(&mut self, world: &dyn World, file: String) {
        if self.file == file {
            return;
        }
        self.save(world, true);
        self.all.clear();
        if let Some(Json::Map(sacks)) = world.load(&file).and_then(|text| Json::parse(&text)) {
            for (name, items) in sacks {
                let Json::Map(items) = items else { continue };
                self.all.insert(name, items.into_iter().filter_map(|(id, n)| Some((id, n.number()?))).collect());
            }
        }
        self.file = file;
    }
    /// Writes what changed: a moment after it did, or `now` at once.
    pub fn save(&mut self, world: &dyn World, now: bool) {
        if self.since.is_none_or(|since| !now && world.millis().saturating_sub(since) < WAIT) {
            return;
        }
        self.since = None;
        let sack = |(name, all): (&String, &BTreeMap<String, f64>)| {
            let items: Vec<_> = all.iter().map(|(id, n)| format!("{}:{n}", quoted(id))).collect();
            format!("{}:{{{}}}", quoted(name), items.join(","))
        };
        let text = self.all.iter().map(sack).collect::<Vec<_>>().join(",\n");
        world.keep(&self.file, &format!("{{\n{text}\n}}\n"));
    }
    /// All that is known to be in them: the sack, what the markets call the item, and how many.
    pub fn items(&self) -> impl Iterator<Item = (&str, &str, f64)> {
        let sacks = self.all.iter().flat_map(|(sack, all)| all.iter().map(move |(id, n)| (sack.as_str(), id.as_str(), *n)));
        sacks.filter(|item| item.2 > 0.0)
    }
    /// Whether this sack was ever open.
    pub fn knows(&self, sack: &str) -> bool {
        self.all.contains_key(sack)
    }
    /// Whether it is time to read the open sack again.
    pub fn looks(&mut self, now: u64) -> bool {
        let time = matches!(self.open, Some(Open::One(_))) && now.saturating_sub(self.looked) >= LOOK;
        if time {
            self.looked = now;
        }
        time
    }
    /// What the open sack holds, or a page of it.
    pub fn learn(&mut self, now: u64, found: &[Stored]) {
        let Some(Open::One(name)) = &self.open else { return };
        if found.is_empty() {
            return;
        }
        let sack = self.all.entry(name.clone()).or_default();
        for item in found {
            if sack.insert(item.id.clone(), item.count) != Some(item.count) {
                self.since.get_or_insert(now);
            }
        }
    }
    /// What came or went since a sack was open; one never seen stays unknown.
    pub fn shift(&mut self, now: u64, moved: &[(String, f64)]) {
        for (id, n) in moved {
            for count in self.all.values_mut().filter_map(|sack| sack.get_mut(id)) {
                *count = (*count + n).max(0.0);
                self.since.get_or_insert(now);
            }
        }
    }
    /// What the open sack holds, or each of them in the Sack of Sacks, the most valuable first.
    pub fn list(&self, data: &Data, prices: &Prices) -> Vec<Line> {
        let mut lines: Vec<Line> = match &self.open {
            Some(Open::One(name)) => {
                let all = self.all.get(name).into_iter().flatten().filter(|i| *i.1 > 0.0);
                all.map(|(id, &count)| {
                    let item = data.find(id).or_else(|| data.find(&id.replace(':', "-")));
                    let name = item.map_or_else(|| id.clone(), |i| data.item(i).name.to_owned());
                    Line { item, name, count, value: prices.any(id).unwrap_or(0.0) * count, sold: prices.bazaar(id).is_some() }
                }).collect()
            }
            Some(Open::All) => self.all.iter().map(|(sack, all)| {
                let words = sack.split(' ').map(|w| w.chars().take(1).flat_map(char::to_uppercase).chain(w.chars().skip(1)).collect::<String>());
                let name = words.collect::<Vec<_>>().join(" ");
                let item = ["Large ", "Medium ", "Small ", ""].iter().find_map(|size| data.named(&format!("{size}{name}")));
                Line { item, name, count: 0.0, value: all.iter().map(|(id, n)| prices.any(id).unwrap_or(0.0) * n).sum(), sold: false }
            }).collect(),
            None => Vec::new(),
        };
        lines.sort_by(|a, b| b.value.total_cmp(&a.value).then(b.count.total_cmp(&a.count)));
        lines
    }
    pub fn wheel(&mut self, mouse: [f32; 2], up: f32) -> bool {
        let over = self.panel.as_ref().is_some_and(|p| crate::paint::inside(p.rect, mouse));
        if over {
            self.scroll = if up > 0.0 { self.scroll.saturating_sub(3) } else { self.scroll + 3 };
        }
        over
    }
    /// What is in the sack named `name`; `None` when it was never open.
    fn inside(&self, data: &Data, name: &str, tag: Option<&Compound>) -> Option<Vec<(String, f64)>> {
        if let Some(all) = family(name).and_then(|f| self.all.get(&f)) {
            return Some(all.iter().map(|(id, n)| (id.clone(), *n)).collect());
        }
        // Some menus aren't titled as their sack is named.
        let id = tag.and_then(|t| ids(t).into_iter().next()).or_else(|| Some(data.item(data.named(name)?).id.to_owned()))?;
        let found: Vec<_> = CONTENTS
            .get(&sizeless(&id))?
            .iter()
            .filter_map(|id| {
                let id = market(data, id).into_iter().next()?;
                let n = self.all.values().find_map(|sack| sack.get(&id))?;
                Some((id, *n))
            })
            .collect();
        (!found.is_empty()).then_some(found)
    }

    /// What the tooltip of an item in a sack menu gets in the place of its price; `None` for one
    /// that is no sack and says nothing stored.
    pub fn tip(&self, data: &Data, prices: &Prices, tag: Option<&Compound>, lines: &[String], say: &dyn Fn(&str) -> String) -> Option<Vec<String>> {
        let mut out = Vec::new();
        if self.open.as_ref()? == &Open::All {
            let name = lines.first()?;
            family(name)?;
            if !prices.known() {
                return Some(out);
            }
            let Some(all) = self.inside(data, name, tag) else {
                return Some(spaced(vec![format!("§8{}", say("hql.sack.unknown"))]));
            };
            let sum = |each: &dyn Fn(&str) -> Option<f64>| -> f64 { all.iter().map(|(id, n)| each(id).unwrap_or(0.0) * n).sum() };
            let npc = sum(&|id| prices.npc(id));
            if npc > 0.0 {
                out.push(format!("§7{}: §6{} Coins", say("hql.price.npc"), coins(npc)));
            }
            out.push(format!("§7{}: §6{} Coins", say("hql.sack.value"), coins(sum(&|id| prices.any(id)))));
            return Some(spaced(out));
        }
        let all = stored(data, tag, lines);
        match &all[..] {
            [] => return None,
            // None left: the price of one.
            [one] if one.label.is_empty() => out = prices.lines(std::slice::from_ref(&one.id), one.count.max(1.0), say),
            _ => {
                let mut total = 0.0;
                for item in &all {
                    let Some(each) = prices.any(&item.id).filter(|_| item.count > 0.0) else { continue };
                    total += each * item.count;
                    out.push(format!("§7{}: §6{} Coins §8({} x{})", item.label, coins(each * item.count), coins(each), long(item.count)));
                }
                if out.len() > 1 {
                    out.push(format!("§7Total: §6{} Coins", coins(total)));
                }
            }
        }
        Some(spaced(out))
    }
}
