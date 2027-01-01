//! What mining brings: the powder chests, the Crystal Nucleus, the corpses, the fossils and the
//! gemstones, each counted from the chat for this session and for ever, with what it is worth.

use crate::data::{Data, brief, long, plain, time};
use crate::json::{Json, quoted};
use crate::price::{Prices, market};
use crate::ui::World;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Powder,
    Nucleus,
    Corpses,
    Fossils,
    Gems,
    Monolith,
    /// The trees, what is hunted and what is fused.
    Trees,
    Hunt,
    Fusion,
    /// The rare crops, what the Crop Fever gives and what the pests do.
    Crops,
    Fever,
    Pests,
    /// The sea creatures, what fishing brings, the experimentation table, the Mining Fiesta and the
    /// treasures of the ice.
    Creatures,
    Fished,
    Table,
    Fiesta,
    Ice,
    /// The Fishing Festival, and the orbs of the Shiny Pig.
    Festival,
    Orbs,
    /// The dragons, the ender nodes, the ghosts, and any mob one hunts.
    Dragon,
    Nodes,
    Ghosts,
    Mobs,
    /// Each slayer.
    Zombie,
    Spider,
    Wolf,
    Vampire,
    Enderman,
    Blaze,
}
const COUNT: usize = 29;
const NAMES: [&str; COUNT] = ["powder", "nucleus", "corpses", "fossils", "gems", "monolith", "trees", "hunt", "fusion", "crops", "fever", "pests", "creatures", "fished", "table", "fiesta", "ice", "festival", "orbs", "dragon", "nodes", "ghosts", "mobs", "zombie", "spider", "wolf", "vampire", "enderman", "blaze"];
/// What is counted besides the items.
pub const RUNS: &str = "#runs";
/// The trees that fell whole.
pub const WHOLE: &str = "#whole";
/// Those hooked by two, and the experience of the table.
pub const DOUBLE: &str = "#double";
pub const XP: &str = "#xp";
const SECONDS: &str = "#seconds";
/// Before the name of what was used up.
const SPENT: &str = "-";
/// How long after the last find the time still counts, in milliseconds.
const ACTIVE: u64 = 120_000;
const NUCLEUS_ACTIVE: u64 = 1_200_000;
/// The same for a slayer's quest.
const SLAYER_ACTIVE: u64 = 300_000;

/// The trackers whose time stands still until the player lets it go on, a bit each: see `mark`.
static PAUSED: AtomicU32 = AtomicU32::new(0);
/// The bit of a tracker: the slayers share one, Diana's (`None`) is the last.
fn mark(kind: Option<Kind>) -> u32 {
    kind.map_or(1 << 31, |kind| 1 << (kind as u32).min(Kind::Zombie as u32))
}
pub fn paused(kind: Option<Kind>) -> bool {
    PAUSED.load(Relaxed) & mark(kind) != 0
}
pub fn pause(kind: Option<Kind>) {
    PAUSED.fetch_xor(mark(kind), Relaxed);
}
/// Says on the first line of a tracker that its time stands still.
pub fn told(kind: Option<Kind>, lines: &mut [String]) {
    if paused(kind) && let Some(first) = lines.first_mut() {
        first.push_str(" \u{a7}c(Pause)");
    }
}

type Counts = BTreeMap<String, i64>;
#[derive(Default)]
struct Haul {
    counts: [Counts; 2],
    active: u64,
    part: u64,
}
#[derive(Default)]
pub struct Hauls {
    file: String,
    all: [Haul; COUNT],
    ticked: u64,
    changed: bool,
    saved: u64,
}

/// A name without its colours and the sign of its gemstone.
pub fn bare(name: &str) -> String {
    plain(name).trim_start_matches(|c: char| !c.is_ascii_alphanumeric()).trim().to_owned()
}
/// What the item table or the markets call what is named `name`.
pub fn id(data: &Data, name: &str) -> Option<String> {
    let name = bare(name);
    let words: Vec<_> = name.split_whitespace().collect();
    if let [quality, gem, "Gemstone"] = words[..] {
        return Some(format!("{quality}_{gem}_GEM").to_uppercase());
    }
    if let [kind, "Essence"] = words[..] {
        return Some(format!("ESSENCE_{kind}").to_uppercase());
    }
    // "Enchanted Book (Missile I)"
    if let Some(book) = name.strip_prefix("Enchanted Book (").and_then(|b| b.strip_suffix(')')) {
        let (what, level) = crate::essence::level(book);
        return Some(format!("ENCHANTMENT_{}_{level}", what.replace([' ', '-'], "_").to_uppercase()));
    }
    if name.contains("Fortune IV") {
        return Some("ENCHANTMENT_FORTUNE_4".into());
    }
    if name.contains("Ice Cold") {
        return Some("ENCHANTMENT_ICE_COLD_1".into());
    }
    if name.contains("Lapidary") || name == "Enchanted Book" {
        return Some("ENCHANTMENT_LAPIDARY_1".into());
    }
    if name.starts_with("Pickonimbus") {
        return Some("PICKONIMBUS".into());
    }
    data.named(&name).map(|i| data.item(i).id.to_owned())
}
/// What one of them sells for.
pub fn price(data: &Data, prices: &Prices, name: &str) -> f64 {
    let Some(id) = id(data, name) else { return 0.0 };
    prices.any(&id).or_else(|| market(data, &id).iter().find_map(|id| prices.any(id))).unwrap_or(0.0)
}
/// The item of a line of loot, four spaces in, and how many: "    Goblin Egg x2".
pub fn item(line: &str) -> Option<(String, i64)> {
    let line = plain(line);
    let said = line.strip_prefix("    ").filter(|l| !l.starts_with(' ') && !l.trim().is_empty())?.trim_end();
    let split = said.rsplit_once(" x").and_then(|(name, n)| Some((name, n.replace(',', "").parse().ok()?)));
    let (name, n) = split.unwrap_or((said, 1));
    Some((bare(name), n)).filter(|i| !i.0.is_empty())
}

impl Hauls {
    /// Goes by the profile whose file is `file`.
    pub fn at(&mut self, world: &dyn World, file: String) {
        if self.file == file {
            return;
        }
        self.save(world, u64::MAX);
        let kept = world.load(&file).and_then(|text| Json::parse(&text));
        *self = Self { file, ..Self::default() };
        for (haul, name) in self.all.iter_mut().zip(NAMES) {
            if let Some(Json::Map(all)) = kept.as_ref().and_then(|k| k.get(name)) {
                haul.counts[1] = all.iter().filter_map(|(name, n)| Some((name.clone(), n.number()? as i64))).collect();
            }
        }
    }
    /// Keeps the counts, at most every few seconds.
    pub fn save(&mut self, world: &dyn World, now: u64) {
        if !self.changed || self.file.is_empty() || now.saturating_sub(self.saved) < 5000 {
            return;
        }
        (self.changed, self.saved) = (false, if now == u64::MAX { 0 } else { now });
        let part = |(haul, name): (&Haul, &str)| {
            let all: Vec<_> = haul.counts[1].iter().map(|(name, n)| format!("{}:{n}", quoted(name))).collect();
            format!("\"{name}\":{{{}}}", all.join(","))
        };
        world.keep(&self.file, &format!("{{{}}}", self.all.iter().zip(NAMES).map(part).collect::<Vec<_>>().join(",")));
    }
    /// Starts the session again.
    pub fn restart(&mut self) {
        self.all.iter_mut().for_each(|h| h.counts[0].clear());
    }
    /// Starts the session of one of them again.
    pub fn forget(&mut self, kind: Kind) {
        self.all[kind as usize].counts[0].clear();
    }
    pub fn add(&mut self, kind: Kind, what: &str, n: i64, now: u64) {
        let haul = &mut self.all[kind as usize];
        haul.active = now.max(1);
        for counts in &mut haul.counts {
            *counts.entry(what.to_owned()).or_default() += n;
        }
        self.changed = true;
    }
    pub fn spend(&mut self, kind: Kind, what: &str, now: u64) {
        self.add(kind, &format!("{SPENT}{what}"), 1, now);
    }
    pub fn count(&self, kind: Kind, total: bool, what: &str) -> i64 {
        self.all[kind as usize].counts[usize::from(total)].get(what).copied().unwrap_or(0)
    }
    /// Whether something came within the last `within` milliseconds.
    pub fn since(&self, kind: Kind, within: u64, now: u64) -> bool {
        let at = self.all[kind as usize].active;
        at > 0 && now.saturating_sub(at) < within
    }
    /// The time goes on while the player mines.
    pub fn tick(&mut self, now: u64) {
        let past = now.saturating_sub(std::mem::replace(&mut self.ticked, now));
        for (n, haul) in self.all.iter_mut().enumerate() {
            let stays = if n == Kind::Nucleus as usize { NUCLEUS_ACTIVE } else if n >= Kind::Zombie as usize { SLAYER_ACTIVE } else { ACTIVE };
            let held = PAUSED.load(Relaxed) & (1 << n.min(Kind::Zombie as usize)) != 0;
            if held || haul.active == 0 || now.saturating_sub(haul.active) >= stays || past > 2000 {
                continue;
            }
            haul.part += past;
            if haul.part >= 1000 {
                for counts in &mut haul.counts {
                    *counts.entry(SECONDS.to_owned()).or_default() += (haul.part / 1000) as i64;
                }
                haul.part %= 1000;
            }
        }
    }
    /// So many an hour, once there is enough to tell.
    fn rate(&self, kind: Kind, total: bool, n: f64) -> String {
        let hours = self.count(kind, total, SECONDS) as f64 / 3600.0;
        if hours < 1.0 / 60.0 { String::new() } else { format!(" §7({}/h)", brief(n / hours)) }
    }
    /// The first line of a haul's block.
    pub fn title(kind: Kind, say: &dyn Fn(&str) -> String) -> String {
        format!("\u{a7}6\u{a7}l{}", say(&format!("hql.mine.{}", NAMES[kind as usize])))
    }
    /// The block of the sea creatures: how many of each, the rare ones first, and the double hooks.
    fn creatures(&self, total: bool, counts: &Counts, say: &dyn Fn(&str) -> String) -> Vec<String> {
        let of = |what: &str| counts.get(what).copied().unwrap_or(0);
        let mut all: Vec<_> = crate::catches::CREATURES.iter().filter_map(|c| Some((c, of(c.0))).filter(|c| c.1 > 0)).collect();
        all.sort_by(|a, b| b.0.3.cmp(&a.0.3).then(b.1.cmp(&a.1)));
        let whole = all.iter().map(|c| c.1).sum::<i64>().max(1) as f64;
        let mut out = vec![Self::title(Kind::Creatures, say)];
        out.push(format!("§e{}§7: §b{}{}", say("hql.mine.creatures.runs"), long(whole), self.rate(Kind::Creatures, total, whole)));
        if of(DOUBLE) > 0 {
            out.push(format!("§eDouble Hook§7: §b{} §7({}%)", long(of(DOUBLE) as f64), of(DOUBLE) * 100 / of(RUNS).max(1)));
        }
        let more = all.len().saturating_sub(9);
        for ((name, _, colour, _), n) in all.into_iter().take(9) {
            out.push(format!("§7{}x §{colour}{name} §8({}%)", long(n as f64), format!("{:.1}", n as f64 * 100.0 / whole).replace('.', ",")));
        }
        if more > 0 {
            out.push(format!("§8+{more} {}", say("hql.mine.others")));
        }
        out
    }
    /// The block of a haul: its best items, `runs` with how many, and what it is all worth.
    pub fn lines(&self, kind: Kind, total: bool, prices: &Prices, data: &Data, say: &dyn Fn(&str) -> String) -> Vec<String> {
        let counts = &self.all[kind as usize].counts[usize::from(total)];
        if counts.keys().all(|k| k == SECONDS) {
            return Vec::new();
        }
        if kind == Kind::Creatures {
            return self.creatures(total, counts, say);
        }
        let mut out = vec![Self::title(kind, say)];
        let runs = counts.get(RUNS).copied().unwrap_or(0);
        if runs > 0 {
            out.push(format!("§e{}§7: §b{}{}", say(&format!("hql.mine.{}.runs", NAMES[kind as usize])), long(runs as f64), self.rate(kind, total, runs as f64)));
        }
        if let Some(n) = counts.get(WHOLE).filter(|n| **n > 0) {
            out.push(format!("§e{}§7: §b{}", say("hql.mine.trees.whole"), long(*n as f64)));
        }
        if let Some(n) = counts.get(XP).filter(|n| **n > 0) {
            out.push(format!("§eEnchanting XP§7: §b{}", brief(*n as f64)));
        }
        for (name, colour) in [("Gemstone Powder", 'd'), ("Mithril Powder", '2'), ("Glacite Powder", 'b'), ("Forest Whispers", '3')] {
            if let Some(n) = counts.get(name).filter(|n| **n > 0) {
                out.push(format!("§{colour}{name}§7: §f{}{}", brief(*n as f64), self.rate(kind, total, *n as f64)));
            }
        }
        let (mut items, mut spent, mut coins) = (Vec::new(), 0.0, 0.0);
        for (name, n) in counts.iter().filter(|c| !c.0.starts_with('#') && !c.0.ends_with(" Powder") && c.0 != "Forest Whispers") {
            if name == "Coins" {
                // Below nothing, it is what the quests cost.
                coins += n.max(&0).to_owned() as f64;
                spent -= n.min(&0).to_owned() as f64;
            } else if let Some(name) = name.strip_prefix(SPENT) {
                spent += price(data, prices, name) * *n as f64;
            } else {
                items.push((name, *n, price(data, prices, name) * *n as f64));
            }
        }
        items.sort_by(|a, b| b.2.total_cmp(&a.2).then(b.1.cmp(&a.1)));
        let worth: f64 = items.iter().map(|i| i.2).sum::<f64>() + coins;
        let count = items.len();
        for (name, n, value) in items.into_iter().take(6) {
            let value = if value > 0.0 { format!("§7: §6{}", brief(value)) } else { String::new() };
            out.push(format!("§7{}x §f{name}{value}", long(n as f64)));
        }
        if count > 6 {
            out.push(format!("§8+{} {}", count - 6, say("hql.mine.others")));
        }
        if spent > 0.0 {
            out.push(format!("§e{}§7: §c-{} Coins", say("hql.mine.spent"), brief(spent)));
        }
        if worth > 0.0 || spent > 0.0 {
            let left = worth - spent;
            let sign = if left < 0.0 { "§c-" } else { "§6" };
            let word = if kind == Kind::Fusion { say("hql.mine.value") } else { "Profit".to_owned() };
            out.push(format!("§e{word}§7: {sign}{} Coins{}", brief(left.abs()), if left > 0.0 { self.rate(kind, total, left) } else { String::new() }));
        }
        let seconds = self.count(kind, total, SECONDS);
        if seconds >= 60 {
            out.push(format!("§8{}", time((seconds / 60 * 60) as f64)));
        }
        out
    }
}

/// Reads the loot that comes line by line in the chat.
#[derive(Default)]
pub struct Loot {
    open: Option<(Kind, u64)>,
    /// The key the last corpse took, and when; when a perk saved one.
    key: Option<(&'static str, u64)>,
    lucky: Option<u64>,
    corpse: Option<Corpse>,
}
/// One corpse: which, the key it took, what it gave, and when it was read to its end.
pub struct Corpse {
    kind: usize,
    key: &'static str,
    items: Vec<(String, i64)>,
    opened: u64,
    read: Option<u64>,
}
impl Corpse {
    /// What it was worth, its key paid.
    pub fn profit(&self, data: &Data, prices: &Prices, key: &str) -> String {
        let worth: f64 = self.items.iter().map(|(name, n)| price(data, prices, name) * *n as f64).sum();
        let paid = if self.key.is_empty() { 0.0 } else { price(data, prices, self.key) };
        let left = worth - paid;
        let sign = if left < 0.0 { "§c-" } else { "§6" };
        let cost = if paid > 0.0 { format!(" §7({key}: §c-{} Coins§7)", brief(paid)) } else { String::new() };
        format!("§eProfit {} Corpse§7: {sign}{} Coins{cost}", CORPSES[self.kind].0, brief(left.abs()))
    }
}
/// The corpse whose loot begins with this line.
pub fn opened(said: &str) -> Option<usize> {
    CORPSES.iter().position(|c| said.eq_ignore_ascii_case(&format!("{} CORPSE LOOT!", c.0)))
}
/// What to write beside a line of loot: what all of its item sells for.
pub fn priced(data: &Data, prices: &Prices, line: &str) -> Option<String> {
    let (name, n) = item(line)?;
    let worth = price(data, prices, &name) * n as f64;
    (worth > 0.0).then(|| format!("§8- §6{} Coins", brief(worth)))
}
/// How long the word that the key was saved is waited for, in milliseconds.
const WAITS: u64 = 400;
/// The corpses: what the chat and the player list call them, the helmet they wear, the key they
/// take, and their colour.
pub const CORPSES: [(&str, &str, &str, u32); 4] = [
    ("Lapis", "LAPIS_ARMOR_HELMET", "", 0x55_55FF),
    ("Tungsten", "MINERAL_HELMET", "Tungsten Key", 0xAA_AAAA),
    ("Umber", "ARMOR_OF_YOG_HELMET", "Umber Key", 0xFF_AA00),
    ("Vanguard", "VANGUARD_HELMET", "Skeleton Key", 0x55_FFFF),
];
const PARTS: [&str; 6] = ["Control Switch", "Electron Transmitter", "FTX 3070", "Robotron Reflector", "Superlite Motor", "Synthetic Heart"];
/// How long the lines of one loot may take to come, in milliseconds.
const COMES: u64 = 3000;
/// A line drawn across the chat.
pub fn bar(line: &str) -> bool {
    line.chars().filter(|c| *c == '▬').count() >= 60
}
impl Loot {
    /// Whether the lines that come are those of a corpse.
    pub fn corpse(&self) -> bool {
        self.corpse.as_ref().is_some_and(|c| c.read.is_none())
    }
    /// The corpse whose loot has all come, once.
    pub fn closed(&mut self, now: u64) -> Option<Corpse> {
        let over = |c: &mut Corpse| c.read.map_or(now.saturating_sub(c.opened) >= COMES, |at| now.saturating_sub(at) >= WAITS);
        self.corpse.take_if(over).filter(|c| !c.items.is_empty())
    }
    /// Hears a message without its colours; `apparatus`: the player gives one in the place of the
    /// robot's parts, the cheaper of both.
    pub fn hear(&mut self, line: &str, hauls: &mut Hauls, apparatus: bool, now: u64) {
        let said = line.trim();
        let mut starts = |kind| {
            self.open = Some((kind, now));
            hauls.add(kind, RUNS, 1, now);
        };
        match said {
            "CHEST LOCKPICKED" | "LOOT CHEST COLLECTED" => return starts(Kind::Powder),
            "CRYSTAL NUCLEUS LOOT BUNDLE" => {
                starts(Kind::Nucleus);
                hauls.spend(Kind::Nucleus, "Jungle Key", now);
                if apparatus {
                    hauls.spend(Kind::Nucleus, "Precursor Apparatus", now);
                } else {
                    PARTS.iter().for_each(|part| hauls.spend(Kind::Nucleus, part, now));
                }
                return;
            }
            "EXCAVATION COMPLETE" => {
                starts(Kind::Fossils);
                return hauls.spend(Kind::Fossils, "Suspicious Scrap", now);
            }
            "You didn't find anything. Maybe next time!" => {
                hauls.add(Kind::Fossils, RUNS, 1, now);
                return hauls.spend(Kind::Fossils, "Suspicious Scrap", now);
            }
            "LUCKY! Your Resourceful perk saved your key from being consumed!" => {
                // The key counted with the corpse is still there, whichever of both lines comes first.
                if let Some(corpse) = &mut self.corpse {
                    corpse.key = "";
                }
                match self.key.take().filter(|k| now.saturating_sub(k.1) < COMES) {
                    Some((key, _)) => hauls.add(Kind::Corpses, &format!("{SPENT}{key}"), -1, now),
                    None => self.lucky = Some(now),
                }
                return;
            }
            _ => {}
        }
        if let Some(which) = opened(said) {
            let corpse = &CORPSES[which];
            starts(Kind::Corpses);
            let saved = self.lucky.take().is_some_and(|at| now.saturating_sub(at) < COMES);
            self.corpse = Some(Corpse { kind: which, key: if saved { "" } else { corpse.2 }, items: Vec::new(), opened: now, read: None });
            if !corpse.2.is_empty() && !saved {
                hauls.spend(Kind::Corpses, corpse.2, now);
                self.key = Some((corpse.2, now));
            }
            return;
        }
        if said == "COMPACT! You found an Enchanted Hard Stone!" {
            // Only while chests are looked for.
            if hauls.since(Kind::Powder, 60_000, now) {
                hauls.add(Kind::Powder, "Enchanted Hard Stone", 1, now);
            }
            return;
        }
        if let Some((name, n)) = pristine(said) {
            return hauls.add(Kind::Gems, &name, n, now);
        }
        if let Some((coins, powder)) = monolith(said) {
            hauls.add(Kind::Monolith, RUNS, 1, now);
            for (what, n) in [("Coins", coins), ("Mithril Powder", powder)] {
                if n > 0 {
                    hauls.add(Kind::Monolith, what, n, now);
                }
            }
            return;
        }
        let Some((kind, _)) = self.open.filter(|o| now.saturating_sub(o.1) < COMES) else { return };
        if bar(line) {
            self.open = None;
            if let Some(corpse) = &mut self.corpse {
                corpse.read.get_or_insert(now);
            }
        } else if let Some((name, n)) = item(line) {
            if kind == Kind::Corpses && let Some(corpse) = &mut self.corpse {
                corpse.items.push((name.clone(), n));
            }
            hauls.add(kind, &name, n, now);
        }
    }
}
/// "PRISTINE! You found ☘ Flawed Jade Gemstone x20!"
fn pristine(said: &str) -> Option<(String, i64)> {
    let rest = said.strip_prefix("PRISTINE! You found ")?.trim_end_matches('!');
    let (name, n) = rest.rsplit_once(" x").and_then(|(name, n)| Some((name, n.replace(',', "").parse().ok()?))).unwrap_or((rest, 1));
    Some((bare(name), n))
}
/// The coins and the powder of a Dark Monolith.
fn monolith(said: &str) -> Option<(i64, i64)> {
    let rest = said.strip_prefix("MONOLITH! ")?.split_once("rewarded ")?.1;
    let before = |what: &str| -> i64 {
        let Some(at) = rest.find(what) else { return 0 };
        let last = rest[..at].split_whitespace().rev().find(|w| w.starts_with(|c: char| c.is_ascii_digit()));
        last.and_then(|n| n.replace(',', "").parse().ok()).unwrap_or(0)
    };
    Some((before("Coins"), before("Mithril Powder")))
}