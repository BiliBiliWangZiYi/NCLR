//! What the Accessory Bag and the Museum still miss, told left of their menus with what it costs.

use crate::data::Data;
use crate::paint::{Rect, inside};
use crate::places::paged;
use crate::ui::World;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

/// The panels that go by the price of a point.
const FILE: &str = "missing.txt";

/// The accessories, a line for each family: its tiers from the lowest, the looks of one apart by a comma.
static FAMILIES: LazyLock<Vec<Vec<Vec<&'static str>>>> = LazyLock::new(|| {
    let lines = include_str!("../assets/hql/accessories.txt").lines();
    lines.map(|l| l.split(' ').map(|tier| tier.split(',').collect()).collect()).collect()
});

/// What the museum takes: an item, or a set of armour (`=NAME`).
struct Gift {
    kind: &'static str,
    id: &'static str,
    /// The one that counts for this one too.
    above: &'static str,
    /// The pieces of a set; the other forms of an item.
    ids: Vec<&'static str>,
    /// The experience it gives.
    xp: f64,
}
static GIFTS: LazyLock<Vec<Gift>> = LazyLock::new(|| {
    let lines = include_str!("../assets/hql/museum.txt").lines();
    lines
        .filter_map(|l| {
            let mut parts = l.split('|');
            let (kind, id, above, ids, xp) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?.parse().ok()?);
            Some(Gift { kind, id, above, ids: ids.split(',').filter(|i| !i.is_empty()).collect(), xp })
        })
        .collect()
});

/// The gifts by their names.
static BY: LazyLock<HashMap<&'static str, &'static Gift>> = LazyLock::new(|| GIFTS.iter().map(|g| (g.id.trim_start_matches('='), g)).collect());
/// Whether `has` holds for a gift or for one of a higher tier, which counts for those below it.
fn counts(gift: &Gift, has: &dyn Fn(&Gift) -> bool) -> bool {
    let mut next = Some(gift);
    for _ in 0..20 {
        let Some(now) = next else { return false };
        if has(now) {
            return true;
        }
        next = BY.get(now.above).copied().filter(|_| !now.above.is_empty());
    }
    false
}

/// What the museum and the Accessory Bag were last seen to hold.
#[derive(Default)]
pub struct Owned {
    looked: u64,
    ids: HashSet<String>,
    /// The categories that were opened, as their places are named.
    kinds: BTreeSet<String>,
    /// The accessories of the bag; None before it was opened.
    bag: Option<HashSet<String>>,
}
impl Owned {
    /// Reads what is kept of them again, at most once a second.
    pub fn learn<'a>(&mut self, now: u64, items: impl Iterator<Item = (&'a str, &'a str)>) {
        if self.looked > 0 && now.saturating_sub(self.looked) < 1000 {
            return;
        }
        *self = Self { looked: now.max(1), ..Self::default() };
        for (place, snbt) in items {
            if place.starts_with("accessories_") {
                self.bag.get_or_insert_default().extend(ids(snbt).map(str::to_owned));
            }
            let Some(kind) = place.strip_prefix("museum_") else {
                self.ids.extend(given(snbt).map(str::to_owned));
                continue;
            };
            if !self.kinds.contains(kind) {
                self.kinds.insert(kind.to_owned());
            }
            // Grey dye stands there for an item that isn't given yet.
            if !snbt.contains("gray_dye") {
                self.ids.extend(ids(snbt).map(str::to_owned));
            }
        }
    }
    /// The item under the pointer says itself that it was given; until all is read again.
    pub fn gave(&mut self, id: &str) {
        if !self.ids.contains(id) {
            self.ids.insert(id.to_owned());
        }
    }
    /// The line a tooltip gets for item `id`, when the museum takes it.
    pub fn line(&self, id: &str, say: &dyn Fn(&str) -> String) -> Option<String> {
        let takes = || GIFTS.iter().filter(|g| g.id == id || g.ids.contains(&id));
        let first = takes().next()?;
        let given = |g: &Gift| self.ids.contains(g.id) || g.ids.iter().any(|id| self.ids.contains(*id));
        let told = if takes().any(|g| counts(g, &given)) {
            format!("\u{a7}a\u{a7}l\u{2714} {}", say("hql.museum.yes"))
        } else if self.kinds.iter().any(|k| k.to_uppercase().contains(&first.kind[..5])) {
            format!("\u{a7}c\u{a7}l\u{2716} {}", say("hql.museum.no"))
        } else {
            // It can't be told before its category was opened.
            format!("\u{a7}7{}", say("hql.museum.unseen"))
        };
        Some(format!("\u{a7}dMuseum: {told}"))
    }
    /// The same for an accessory: whether it, or a higher tier of it, is in the bag.
    pub fn bagged(&self, id: &str, say: &dyn Fn(&str) -> String) -> Option<String> {
        let (tiers, tier) = FAMILIES.iter().find_map(|tiers| Some((tiers, tiers.iter().position(|t| t.contains(&id))?)))?;
        let told = match &self.bag {
            Some(bag) if tiers[tier..].iter().flatten().any(|id| bag.contains(*id)) => format!("\u{a7}a\u{a7}l\u{2714} {}", say("hql.bag.yes")),
            Some(_) => format!("\u{a7}c\u{a7}l\u{2716} {}", say("hql.bag.no")),
            None => format!("\u{a7}7{}", say("hql.bag.unseen")),
        };
        Some(format!("\u{a7}6Accessory Bag: {told}"))
    }
    /// Adds those lines to a tooltip, each if its switch `is` on, right under the prices or apart
    /// from the rest.
    pub fn tell(&self, id: &str, lines: &mut Vec<String>, is: &dyn Fn(&str) -> bool, say: &dyn Fn(&str) -> String) {
        let museum = self.line(id, say).filter(|_| is("museum_tip"));
        let more: Vec<_> = museum.into_iter().chain(self.bagged(id, say).filter(|_| is("bag_tip"))).collect();
        if !more.is_empty() && !lines.last().is_some_and(|l| l.contains(" Coins")) {
            lines.push(String::new());
        }
        lines.extend(more);
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Bag,
    /// One of the categories, or "" for all of them.
    Museum(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub item: Option<u32>,
    pub id: &'static str,
    pub name: String,
    pub price: Option<f64>,
    /// The player has it, elsewhere.
    pub held: bool,
    /// A lower tier is in the bag.
    pub up: bool,
    /// How many of the bag's accessories of one rarity have no Recombobulator yet, the price being that
    /// of one; 0 for a row that is an item.
    pub recomb: usize,
    /// The Magical Power, or the museum's experience, it adds.
    pub gain: f64,
}
impl Row {
    fn group(&self) -> usize {
        // What can't be bought comes after all the rest.
        if self.price.is_none() && !self.held {
            3
        } else if self.recomb > 0 {
            2
        } else {
            usize::from(self.up)
        }
    }
    /// What each point of that costs.
    pub fn each(&self) -> Option<f64> {
        self.price.filter(|_| self.gain > 0.0).map(|p| p / self.gain)
    }
}
pub struct Panel {
    pub rect: Rect,
    pub fit: usize,
}
#[derive(Default)]
pub struct Missing {
    pub open: Option<Place>,
    pub rows: Vec<Row>,
    /// How many there are, and how many in all.
    pub done: usize,
    pub all: usize,
    pub total: f64,
    /// Not all the pages, or the categories, were seen.
    pub partly: bool,
    pub scroll: usize,
    pub panel: Option<Panel>,
    pub owned: Owned,
    looked: u64,
    /// Whether the bag, and the museum, go by the price of a point; None until the file was read.
    each: Option<[bool; 2]>,
    /// The pages opened, by their titles.
    seen: BTreeSet<(String, u32)>,
}

/// How many pages a title tells: 3 for "(1/3) Accessory Bag".
fn pages(title: &str) -> u32 {
    let after = title.split_once('(').and_then(|t| t.1.split_once(')')?.0.split_once('/'));
    after.and_then(|(_, of)| of.trim().parse().ok()).unwrap_or(1)
}
/// The SkyBlock ids written in an item kept as text, those of what is in it too.
fn ids(snbt: &str) -> impl Iterator<Item = &str> {
    snbt.match_indices("id").filter_map(|(n, _)| {
        if snbt[..n].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
            return None;
        }
        let rest = &snbt[n + 2..];
        let rest = rest.strip_prefix('"').unwrap_or(rest).strip_prefix(':')?.trim_start().strip_prefix('"')?;
        let id = &rest[..rest.find('"')?];
        id.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "_:-".contains(c)).then_some(id)
    })
}
/// What Hypixel writes on an item that was given to the museum, and leaves there when it is taken back.
pub const GIVEN: &str = "donated_museum";
/// The ids of the items that say so, in an item kept as text: each of what is in it by itself.
fn given(snbt: &str) -> impl Iterator<Item = &str> {
    snbt.match_indices(GIVEN).filter_map(|(n, _)| {
        let rest = snbt[n + GIVEN.len()..].trim_start_matches('"').strip_prefix(":1b")?;
        // Its id comes later among the same keys, not in what is nested between them.
        let (mut depth, mut quote, mut escaped) = (0, None, false);
        for (n, c) in rest.char_indices() {
            if let Some(end) = quote {
                (quote, escaped) = (Some(end).filter(|_| escaped || c != end), c == '\\' && !escaped);
                continue;
            }
            match c {
                '"' | '\'' => quote = Some(c),
                '{' | '[' => depth += 1,
                '}' | ']' if depth == 0 => return None,
                '}' | ']' => depth -= 1,
                ',' if depth == 0 => {
                    let key = rest[n + 1..].trim_start();
                    if key.starts_with("id:") || key.starts_with("\"id\":") {
                        return ids(key).next();
                    }
                }
                _ => {}
            }
        }
        None
    })
}
/// Which panel goes beside the menu titled `title`; `mine`: the museum is the player's own.
pub fn titled(title: &str, rift: bool, mine: bool) -> Option<Place> {
    let (name, _) = paged(title);
    // Those of the Rift are others.
    if name == "Accessory Bag" {
        return (!rift).then_some(Place::Bag);
    }
    if name == "Your Museum" {
        return Some(Place::Museum(""));
    }
    let kind = name.strip_prefix("Museum ➜ ").filter(|_| mine)?.to_uppercase();
    // "Dungeons" and "Dungeoneering", "Fishing Items".
    let known = GIFTS.iter().map(|g| g.kind).find(|k| kind.contains(&k[..5]));
    Some(Place::Museum(known.unwrap_or_default()))
}

impl Missing {
    fn which(&self) -> usize {
        usize::from(self.open != Some(Place::Bag))
    }
    /// Whether the panel goes by the price of each point.
    pub fn by_point(&self) -> bool {
        self.each.unwrap_or_default()[self.which()]
    }
    /// Reads the orders last chosen, once.
    pub fn load(&mut self, world: &dyn World) {
        if self.each.is_none() {
            let text = world.load(FILE).unwrap_or_default();
            self.each = Some(["bag", "museum"].map(|name| text.lines().any(|l| l == name)));
        }
    }
    /// Goes by the price, or by that of each point.
    pub fn order(&mut self, world: &dyn World, each: bool) {
        self.load(world);
        let which = self.which();
        let mut all = self.each.unwrap_or_default();
        all[which] = each;
        self.each = Some(all);
        self.scroll = 0;
        self.sort();
        let text: String = ["bag", "museum"].iter().zip(all).filter(|n| n.1).map(|n| format!("{}\n", n.0)).collect();
        world.keep(FILE, &text);
    }
    /// What only has to be put in, then the cheapest; what isn't sold is last.
    fn sort(&mut self) {
        let each = self.by_point();
        let cost = |r: &Row| if r.held { -1.0 } else { if each { r.each() } else { r.price }.unwrap_or(f64::MAX) };
        self.rows.sort_by(|a, b| a.group().cmp(&b.group()).then(cost(a).total_cmp(&cost(b))).then(b.gain.total_cmp(&a.gain)).then_with(|| a.name.cmp(&b.name)));
    }
    /// The menu titled `title` is open.
    pub fn enter(&mut self, title: &str, place: Place) {
        let (name, page) = paged(title);
        if self.open.as_ref() != Some(&place) {
            (self.scroll, self.looked) = (0, 0);
        }
        let of = pages(title);
        self.partly = (1..=of).any(|n| n != page && !self.seen.contains(&(name.clone(), n)));
        self.seen.insert((name, page));
        self.open = Some(place);
    }
    /// Whether it is time to count again.
    pub fn looks(&mut self, now: u64) -> bool {
        let time = self.open.is_some() && (self.looked == 0 || now.saturating_sub(self.looked) >= 1000);
        if time {
            self.looked = now.max(1);
        }
        time
    }
    /// Counts what `items`, each with its place, leave out.
    pub fn count<'a>(&mut self, data: &Data, price: impl Fn(&str) -> Option<f64>, items: impl Iterator<Item = (String, &'a str)>) {
        let Some(open) = self.open.clone() else { return };
        let (mut there, mut held): (HashSet<&str>, HashSet<&str>) = Default::default();
        let mut rooms = 0;
        let mut better: HashSet<&str> = HashSet::new();
        let mut last = String::new();
        for (place, snbt) in items {
            let counts = match open {
                Place::Bag => place.starts_with("accessories") || place == "inventory",
                Place::Museum(_) => place.starts_with("museum_"),
            };
            if counts && place != last {
                rooms += 1;
            }
            if counts && snbt.contains("rarity_upgrades") {
                better.extend(ids(snbt));
            }
            // Grey dye stands in the museum for an item that isn't there yet.
            if !(counts && snbt.contains("gray_dye")) {
                if counts { &mut there } else { &mut held }.extend(ids(snbt));
            }
            // Given, then taken back.
            if !counts && matches!(open, Place::Museum(_)) {
                there.extend(given(snbt));
            }
            last = place;
        }
        let named = |id: &'static str| {
            let item = data.find(id);
            let name = item.map_or_else(|| words(id), |i| data.item(i).name.to_owned());
            (item, name)
        };
        let mut rows = Vec::new();
        // Of each rarity, those without a Recombobulator, apart when it adds more to some.
        let mut plain: Vec<(usize, f64, usize)> = Vec::new();
        match open {
            Place::Bag => {
                (self.done, self.all) = (0, FAMILIES.len());
                for tiers in FAMILIES.iter() {
                    let has = |all: &HashSet<&str>| tiers.iter().rposition(|t| t.iter().any(|id| all.contains(id)));
                    let own = has(&there);
                    self.done += usize::from(own == Some(tiers.len() - 1));
                    // The one that is worn may still go up a rarity.
                    let best = own.and_then(|n| tiers[n].iter().copied().find(|id| there.contains(id)));
                    if let Some((rarity, gain)) = best.filter(|id| !better.contains(id)).and_then(|id| recombobulated(data, id)) {
                        match plain.iter_mut().find(|p| (p.0, p.1) == (rarity, gain)) {
                            Some(p) => p.2 += 1,
                            None => plain.push((rarity, gain, 1)),
                        }
                    }
                    if own == Some(tiers.len() - 1) {
                        continue;
                    }
                    let kept = has(&held).filter(|n| own.is_none_or(|own| *n > own));
                    // The best of them, or the best that is sold; what the player has already comes first.
                    let from = own.map_or(0, |n| n + 1);
                    let sold = (from..tiers.len()).rev().find_map(|n| {
                        let cheapest = tiers[n].iter().filter_map(|id| Some((*id, price(id)?))).min_by(|a, b| a.1.total_cmp(&b.1));
                        cheapest.map(|c| (c.0, Some(c.1)))
                    });
                    let (id, price) = match kept {
                        Some(n) => (tiers[n].iter().find(|id| held.contains(*id)).copied().unwrap_or(tiers[n][0]), None),
                        None => sold.unwrap_or((tiers[tiers.len() - 1][0], None)),
                    };
                    let (item, name) = named(id);
                    let before = own.map_or(0.0, |n| tiers[n].iter().filter(|id| there.contains(*id)).map(|id| power(data, id)).fold(0.0, f64::max));
                    let gain = (power(data, id) - before).max(0.0);
                    rows.push(Row { item, id, name, price, held: kept.is_some(), up: own.is_some(), recomb: 0, gain });
                }
                for (rarity, gain, recomb) in plain {
                    let (name, _, code) = RARITIES[rarity];
                    let name = format!("\u{a7}fRecomb x{recomb} \u{a7}{code}[{name}]");
                    rows.push(Row { item: data.find(RECOMB), id: RECOMB, name, price: price(RECOMB), held: false, up: false, recomb, gain });
                }
                self.total = rows.iter().filter_map(|r| Some(r.price? * r.recomb.max(1) as f64)).sum();
            }
            Place::Museum(kind) => {
                self.partly |= rooms < if kind.is_empty() { 5 } else { 1 };
                let given = |g: &Gift| there.contains(g.id) || g.ids.iter().any(|id| there.contains(id));
                // What the player has isn't missing, though it isn't given yet.
                let own = |g: &Gift| match g.id.strip_prefix('=') {
                    Some(_) => g.ids.iter().all(|id| held.contains(id)),
                    None => held.contains(g.id) || g.ids.iter().any(|id| held.contains(id)),
                };
                let mine: Vec<&Gift> = GIFTS.iter().filter(|g| kind.is_empty() || g.kind == kind).collect();
                self.all = mine.len();
                self.done = mine.iter().filter(|g| counts(g, &given)).count();
                let left = mine.into_iter().filter(|g| !counts(g, &|g| given(g) || own(g)));
                // Giving one gives the experience of those below it too.
                let mut gains: HashMap<&str, f64> = HashMap::new();
                for low in GIFTS.iter().filter(|g| !counts(g, &given)) {
                    let mut next = Some(low);
                    for _ in 0..20 {
                        let Some(now) = next else { break };
                        *gains.entry(now.id).or_default() += low.xp;
                        next = BY.get(now.above).copied().filter(|_| !now.above.is_empty());
                    }
                }
                self.total = 0.0;
                for g in left {
                    let set = g.id.strip_prefix('=');
                    let id = if set.is_some() { g.ids.first().copied().unwrap_or(g.id) } else { g.id };
                    let (item, mut name) = named(id);
                    let price = if let Some(set) = set {
                        name = format!("{}{} Set", colour(&name), crate::data::plain(&words(set)));
                        g.ids.iter().map(|id| price(id)).sum::<Option<f64>>()
                    } else {
                        price(id)
                    };
                    if g.above.is_empty() {
                        self.total += price.unwrap_or(0.0);
                    }
                    rows.push(Row { item, id, name, price, held: false, up: false, recomb: 0, gain: gains.get(g.id).copied().unwrap_or(0.0) });
                }
            }
        }
        self.rows = rows;
        self.sort();
    }
    /// The lines of the panel: a heading, by its key and how many are under it, or one of the rows.
    pub fn lines(&self) -> Vec<Result<&Row, (&'static str, usize)>> {
        let mut lines = Vec::new();
        for (group, key) in ["hql.miss.new", "hql.miss.up", "hql.miss.recomb", "hql.miss.unpriced"].into_iter().enumerate() {
            let rows = || self.rows.iter().filter(move |r| r.group() == group);
            if rows().next().is_some() {
                lines.push(Err((key, rows().map(|r| r.recomb.max(1)).sum())));
                lines.extend(rows().map(Ok));
            }
        }
        lines
    }
    pub fn wheel(&mut self, mouse: [f32; 2], up: f32) -> bool {
        let over = self.panel.as_ref().is_some_and(|p| inside(p.rect, mouse));
        if over {
            self.scroll = if up > 0.0 { self.scroll.saturating_sub(3) } else { self.scroll + 3 };
        }
        over
    }
}
const RECOMB: &str = "RECOMBOBULATOR_3000";
/// The rarities with the Magical Power each gives and its colour; the next of one is what a Recombobulator makes of it.
const RARITIES: [(&str, f64, char); 8] =
    [("VERY SPECIAL", 5.0, 'c'), ("SPECIAL", 3.0, 'c'), ("MYTHIC", 22.0, 'd'), ("LEGENDARY", 16.0, '6'), ("EPIC", 12.0, '5'), ("RARE", 8.0, '9'), ("UNCOMMON", 5.0, 'a'), ("COMMON", 3.0, 'f')];
/// Which of them an accessory's lore ends with.
fn rarity(lore: &str) -> Option<usize> {
    let last = lore.rsplit("\u{a7}l").find(|l| l.contains("CESSORY"))?;
    RARITIES.iter().position(|r| last.starts_with(r.0))
}
/// The rarity of an accessory, by its place, and the Magical Power a Recombobulator adds; None when it can't.
fn recombobulated(data: &Data, id: &str) -> Option<(usize, f64)> {
    let lore = data.item(data.find(id)?).lore;
    let n = rarity(lore).filter(|n| ![0, 2].contains(n))?;
    let twice = if crate::data::plain(lore).contains("2x Accessory Power") { 2.0 } else { 1.0 };
    Some((n, (RARITIES[n - 1].1 - RARITIES[n].1) * twice))
}
/// The Magical Power of an accessory, which its lore tells, else its rarity.
fn power(data: &Data, id: &str) -> f64 {
    let Some(item) = data.find(id) else { return 0.0 };
    let lore = crate::data::plain(data.item(item).lore);
    let told = lore.split_once("Accessory Power: +").or_else(|| lore.split_once("Magical Power: +")).map(|t| t.1);
    let digits: String = told.unwrap_or_default().chars().take_while(char::is_ascii_digit).collect();
    if let Ok(n) = digits.parse() {
        return n;
    }
    rarity(data.item(item).lore).map_or(0.0, |n| RARITIES[n].1)
}
/// The `§` code a name starts with.
fn colour(name: &str) -> String {
    name.chars().take(2).collect::<String>().chars().filter(|_| name.starts_with('§')).collect()
}
/// "BAT_PERSON" as it is said.
fn words(id: &str) -> String {
    let word = |w: &str| w.chars().take(1).chain(w.chars().skip(1).flat_map(char::to_lowercase)).collect::<String>();
    id.trim_start_matches('=').split('_').map(word).collect::<Vec<_>>().join(" ")
}
