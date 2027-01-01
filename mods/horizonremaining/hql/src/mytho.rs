//! What Diana's event brings: the creatures dug out, what they and the burrows drop, and how many
//! came since the last of the rare ones. Counted from the chat, the sacks, the inventory and the
//! purse, for this session, for this mayor and for ever. What is counted, and the questions of the
//! party's chat, follow SBO (Apache-2.0).

use crate::data::{brief, long, plain, time};
use crate::json::{Json, quoted};
use crate::price::Prices;
use crate::ui::World;
use std::collections::BTreeMap;

const MOBS: [&str; 12] = [
    "King Minos", "Manticore", "Minos Inquisitor", "Sphinx", "Minos Champion", "Minotaur", "Gaia Construct", "Harpy", "Cretan Bull", "Stranded Nymph",
    "Siamese Lynxes", "Minos Hunter",
];
/// The rare ones: what their drops are counted since, and what players call them.
const RARE: [(&str, &str); 4] = [("King Minos", "King"), ("Manticore", "Manti"), ("Minos Inquisitor", "Inq"), ("Sphinx", "Sphinx")];
/// What a message must hold for each drop, its name with its colour, and what the markets call it.
const DROPS: [(&str, &str, &str); 25] = [
    ("Shimmering Wool", "§6Shimmering Wool", "SHIMMERING_WOOL"),
    ("Manti-core", "§6Manti-core", "MANTI_CORE"),
    ("Fateful Stinger", "§6Fateful Stinger", "FATEFUL_STINGER"),
    ("Chimera", "§dChimera", "ENCHANTMENT_ULTIMATE_CHIMERA_1"),
    ("Brain Food", "§5Brain Food", "BRAIN_FOOD"),
    ("Looting VII", "§9Looting VII", "ENCHANTMENT_LOOTING_7"),
    ("Daedalus Stick", "§6Daedalus Stick", "DAEDALUS_STICK"),
    ("Minos Relic", "§5Minos Relic", "MINOS_RELIC"),
    ("Mythological Dye", "§cMythological Dye", "DYE_MYTHOLOGICAL"),
    ("Myth the Fish", "§5Myth the Fish", "MYTH_THE_FISH"),
    ("Braided Griffin Feather", "§5Braided Griffin Feather", "BRAIDED_GRIFFIN_FEATHER"),
    ("Griffin Feather", "§9Griffin Feather", "GRIFFIN_FEATHER"),
    ("Mythos Fragment", "§9Mythos Fragment", "MYTHOS_FRAGMENT"),
    ("Crown of Greed", "§6Crown of Greed", "CROWN_OF_GREED"),
    ("Washed-up Souvenir", "§6Washed-up Souvenir", "WASHED_UP_SOUVENIR"),
    ("Hilt of Revelations", "§9Hilt of Revelations", "HILT_OF_REVELATIONS"),
    ("Dwarf Turtle Shelmet", "§9Dwarf Turtle Shelmet", "DWARF_TURTLE_SHELMET"),
    ("Crochet Tiger Plushie", "§5Crochet Tiger Plushie", "CROCHET_TIGER_PLUSHIE"),
    ("Antique Remedies", "§5Antique Remedies", "ANTIQUE_REMEDIES"),
    ("Cretan Urn", "§5Cretan Urn", "CRETAN_URN"),
    ("Fake Shuriken", "§9Fake Shuriken", "FAKE_SHURIKEN"),
    ("Enchanted Ancient Claw", "§9Enchanted Ancient Claw", "ENCHANTED_ANCIENT_CLAW"),
    ("Ancient Claw", "§9Ancient Claw", "ANCIENT_CLAW"),
    ("Enchanted Gold", "§aEnchanted Gold", "ENCHANTED_GOLD"),
    ("Coins", "§6Coins", "SKYBLOCK_COIN"),
];
/// The last ones never come with a message of their own: they are seen in the sacks or the inventory.
pub const QUIET: [&str; 3] = ["ENCHANTED_ANCIENT_CLAW", "ANCIENT_CLAW", "ENCHANTED_GOLD"];
const SHARDS: [&str; 6] = ["King Minos", "Sphinx", "Minotaur", "Cretan Bull", "Harpy", "Minos Hunter"];
/// What is counted since what: what the player asks for, what comes, since what, and the names both show by.
const SINCE: [(&str, &str, &str, &str, &str); 12] = [
    ("king", "", "King Minos", "Mobs", "King"),
    ("wool", "King Minos", "Shimmering Wool", "Kings", "Wool"),
    ("manti", "", "Manticore", "Mobs", "Manti"),
    ("core", "Manticore", "Manti-core", "Mantis", "Core"),
    ("stinger", "Manticore", "Fateful Stinger", "Mantis", "Stinger"),
    ("inq", "", "Minos Inquisitor", "Mobs", "Inq"),
    ("chim", "Minos Inquisitor", "Chimera", "Inqs", "Chimera"),
    ("sphinx", "", "Sphinx", "Mobs", "Sphinx"),
    ("food", "Sphinx", "Brain Food", "Sphinxes", "Food"),
    ("looting", "Sphinx", "Looting VII", "Sphinxes", "Looting"),
    ("relic", "Minos Champion", "Minos Relic", "Champs", "Relic"),
    ("stick", "Minotaur", "Daedalus Stick", "Minotaurs", "Stick"),
];
const BURROWS: &str = "burrows";
const SECONDS: &str = "seconds";
const TOTAL: &str = "mobs";
/// Added to the name of what was shared by another player's kill.
const SHARED: &str = " LS";

/// How long after the last find the time still counts, a shared kill gives what comes, a rare
/// creature seen may be the one shared, and the purse may grow by what it left, in milliseconds.
const ACTIVE: u64 = 120_000;
const SHARE: u64 = 2500;
const SIGHT: u64 = 8000;
const PURSE: u64 = 60_000;
/// More at once is a sale, not what a creature carried.
const POCKET: i64 = 150_000;

/// The creature a message says was dug out.
pub fn mob(line: &str) -> Option<&'static str> {
    let out = line.split_once("You dug out ").or_else(|| line.split_once("You dug "))?;
    let out = out.1.trim_end_matches('!');
    let out = ["a ", "an ", "the "].iter().find_map(|w| out.strip_prefix(w)).unwrap_or(out);
    MOBS.iter().find(|m| **m == out).copied()
}
/// The rare creature a name over a head is of.
pub fn rare(name: &str) -> Option<&'static str> {
    RARE.iter().find(|r| name.contains(r.0)).map(|r| r.0)
}
/// The drop `text` is of.
fn drop(text: &str) -> Option<usize> {
    let text = text.replace("Looting 7", "Looting VII");
    // The first that fits: the longer names are before those they hold.
    DROPS.iter().position(|d| text.contains(d.0) && !QUIET.contains(&d.2))
}
fn amount(text: &str) -> Option<i64> {
    text.trim().replace(',', "").parse().ok()
}

type Counts = BTreeMap<String, i64>;
/// Which of the counts show.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Span {
    Session,
    #[default]
    Event,
    Total,
}
impl Span {
    pub const KEYS: [&'static str; 3] = ["hql.diana.session", "hql.diana.event", "hql.diana.total"];
    pub fn of(n: usize) -> Self {
        [Self::Session, Self::Event, Self::Total].get(n).copied().unwrap_or_default()
    }
}

#[derive(Default)]
pub struct Mytho {
    file: String,
    /// This session's, this mayor's and all there ever was.
    counts: [Counts; 3],
    since: Counts,
    /// Which mayor's.
    reign: u64,
    changed: bool,
    saved: u64,
    /// When something was last found, a kill last shared, and coins last dug out.
    active: u64,
    shared: u64,
    treasure: u64,
    /// The rare creature last seen near, and when.
    sight: Option<(&'static str, u64)>,
    /// The last tick the time was counted to, and what is short of a second.
    ticked: u64,
    part: u64,
    purse: Option<i64>,
    held: Option<[i64; 3]>,
}
impl Mytho {
    /// Goes by the profile whose file is `file`.
    pub fn at(&mut self, world: &dyn World, file: String, reign: u64) {
        if self.file != file {
            self.save(world, u64::MAX);
            let kept = world.load(&file).and_then(|text| Json::parse(&text));
            let counts = |key: &str| -> Counts {
                let Some(Json::Map(all)) = kept.as_ref().and_then(|k| k.get(key)) else { return Counts::new() };
                all.iter().filter_map(|(name, n)| Some((name.clone(), n.number()? as i64))).collect()
            };
            let old = kept.as_ref().and_then(|k| k.get("reign")?.number()).map_or(reign, |n| n as u64);
            *self = Self { file, counts: [Counts::new(), counts("event"), counts("total")], since: counts("since"), reign: old, ..Self::default() };
        }
        if self.reign != reign {
            (self.reign, self.changed) = (reign, true);
            self.counts[1].clear();
        }
    }
    /// Keeps the counts, at most every few seconds.
    pub fn save(&mut self, world: &dyn World, now: u64) {
        if !self.changed || self.file.is_empty() || now.saturating_sub(self.saved) < 5000 {
            return;
        }
        (self.changed, self.saved) = (false, if now == u64::MAX { 0 } else { now });
        let part = |all: &Counts| {
            let all: Vec<_> = all.iter().map(|(name, n)| format!("{}:{n}", quoted(name))).collect();
            format!("{{{}}}", all.join(","))
        };
        world.keep(&self.file, &format!("{{\"reign\":{},\"event\":{},\"total\":{},\"since\":{}}}", self.reign, part(&self.counts[1]), part(&self.counts[2]), part(&self.since)));
    }
    /// Starts the session again.
    pub fn restart(&mut self) {
        self.counts[0].clear();
    }
    pub fn active(&self, now: u64) -> bool {
        self.active > 0 && now.saturating_sub(self.active) < ACTIVE
    }
    fn add(&mut self, what: &str, n: i64) {
        for counts in &mut self.counts {
            *counts.entry(what.to_owned()).or_default() += n;
        }
        self.changed = true;
    }
    fn find(&mut self, what: &str, n: i64, now: u64) {
        self.active = now;
        self.add(what, n);
    }
    pub fn count(&self, span: Span, what: &str) -> i64 {
        self.counts[span as usize].get(what).copied().unwrap_or(0)
    }

    fn spawned(&mut self, mob: &'static str, now: u64) {
        self.find(mob, 1, now);
        self.add(TOTAL, 1);
        for (key, comes, of, ..) in SINCE {
            if comes.is_empty() || comes == mob {
                *self.since.entry(key.to_owned()).or_default() += 1;
            }
            if of == mob {
                self.since.insert(key.to_owned(), 0);
            }
        }
    }
    fn dropped(&mut self, n: usize, now: u64) {
        let name = DROPS[n].0;
        if now.saturating_sub(self.shared) < SHARE && self.shared > 0 && SINCE.iter().any(|s| s.2 == name) {
            return self.find(&format!("{name}{SHARED}"), 1, now);
        }
        self.find(name, 1, now);
        if let Some(since) = SINCE.iter().find(|s| s.2 == name) {
            self.since.insert(since.0.to_owned(), 0);
        }
    }
    /// Hears a message, without its colours.
    pub fn hear(&mut self, line: &str, own: &str, now: u64) {
        let line = plain(line);
        let line = line.trim();
        if let Some(coins) = line.strip_prefix("Wow! You dug out ").and_then(|l| l.strip_suffix(" coins!")) {
            self.treasure = now;
            if let Some(coins) = amount(coins) {
                self.find("Coins", coins, now);
            }
        } else if crate::diana::dug(line).is_some() {
            self.find(BURROWS, 1, now);
        } else if let Some(mob) = mob(line) {
            self.spawned(mob, now);
        } else if let Some(rest) = line.strip_prefix("RARE DROP! ") {
            // Of other places too: those are not in the list.
            if let Some(n) = drop(rest).filter(|_| rest.contains("You dug out") || self.active(now) || now.saturating_sub(self.shared) < SHARE) {
                self.dropped(n, now);
            }
        } else if let Some(rest) = line.strip_prefix("LOOT SHARE ") {
            if let Some((n, name)) = shard(rest) {
                self.find(&format!("{name} Shard"), n, now);
            } else if rest.starts_with("You received loot for assisting") {
                self.shared = now;
                if let Some((mob, _)) = self.sight.filter(|s| now.saturating_sub(s.1) < SIGHT) {
                    self.find(&format!("{mob}{SHARED}"), 1, now);
                }
            }
        } else if let Some(rest) = line.strip_prefix("CHARM! ") {
            if let Some((n, name)) = rest.split_once(" and received ").and_then(|r| shard(r.1)) {
                self.find(&format!("{name} Shard"), n, now);
            }
        } else if line.contains("Mythological Dye") && !own.is_empty() && !line.contains(" > ") && !line.contains(": ") && line.contains(own) {
            self.dropped(8, now);
        } else if line.contains("You just dug out") && line.contains("Myth the Fish") {
            self.dropped(9, now);
        }
    }
    /// A rare creature is near.
    pub fn see(&mut self, mob: &'static str, now: u64) {
        self.sight = Some((mob, now));
    }
    /// What the sacks say came.
    pub fn sacks(&mut self, moved: &[(String, f64)], now: u64) {
        if !self.active(now) {
            return;
        }
        for (id, n) in moved.iter().filter(|m| m.1 > 0.0 && QUIET.contains(&m.0.as_str())) {
            if let Some(drop) = DROPS.iter().find(|d| d.2 == id) {
                self.add(drop.0, *n as i64);
            }
        }
    }
    /// How many of `QUIET` the player carries, and what is in the purse; `still` when a menu is
    /// open, where items come from elsewhere.
    pub fn carry(&mut self, held: [i64; 3], purse: Option<i64>, still: bool, now: u64) {
        let before = self.held.replace(held);
        if let Some(before) = before.filter(|_| !still && self.active(now)) {
            for n in 0..3 {
                let more = held[n] - before[n];
                if (1..=64).contains(&more) && let Some(drop) = DROPS.iter().find(|d| d.2 == QUIET[n]) {
                    self.add(drop.0, more);
                }
            }
        }
        let Some(purse) = purse else { return };
        let more = purse - self.purse.replace(purse).unwrap_or(purse);
        let recent = self.active > 0 && now.saturating_sub(self.active) < PURSE;
        // What was dug out has been counted from its message.
        if recent && !still && (1..=POCKET).contains(&more) && now.saturating_sub(self.treasure) > 2000 {
            self.add("Coins", more);
        }
    }
    /// The time goes on while the player hunts.
    pub fn tick(&mut self, now: u64) {
        let past = now.saturating_sub(std::mem::replace(&mut self.ticked, now));
        if !self.active(now) || past > 2000 || crate::haul::paused(None) {
            return;
        }
        self.part += past;
        if self.part >= 1000 {
            self.add(SECONDS, (self.part / 1000) as i64);
            self.part %= 1000;
        }
    }

    fn hours(&self, span: Span) -> f64 {
        self.count(span, SECONDS) as f64 / 3600.0
    }
    /// So many an hour, once there is enough to tell.
    fn rate(&self, span: Span, n: f64) -> Option<f64> {
        let hours = self.hours(span);
        (hours >= 1.0 / 60.0).then(|| n / hours)
    }
    /// Each thing found: its line's name, how many, and what they bring.
    fn finds(&self, span: Span, prices: &Prices) -> Vec<(String, i64, f64)> {
        let mut all = Vec::new();
        for (name, shown, id) in DROPS {
            let own = self.count(span, name) + self.count(span, &format!("{name}{SHARED}"));
            let each = if id == "SKYBLOCK_COIN" { 1.0 } else { prices.any(id).unwrap_or(0.0) };
            all.push((shown.to_owned(), own, own as f64 * each));
        }
        for name in SHARDS {
            let own = self.count(span, &format!("{name} Shard"));
            let each = prices.any(&format!("SHARD_{}", name.to_uppercase().replace(' ', "_"))).unwrap_or(0.0);
            all.push((format!("§a{name} Shard"), own, own as f64 * each));
        }
        all.retain(|f| f.1 > 0);
        all.sort_by(|a, b| b.2.total_cmp(&a.2));
        all
    }
    pub fn profit(&self, span: Span, prices: &Prices) -> f64 {
        self.finds(span, prices).iter().map(|f| f.2).sum()
    }
    /// What each of the three blocks shows, `say` giving the words of the language.
    pub fn lines(&self, span: Span, prices: &Prices, say: &dyn Fn(&str) -> String) -> [Vec<String>; 3] {
        const MOST: usize = 14;
        let of = say(Span::KEYS[span as usize]);
        let mut profit = vec![format!("§6§lDiana Profit §7({of})")];
        let finds = self.finds(span, prices);
        for (name, n, worth) in finds.iter().take(MOST) {
            let many = if name == "§6Coins" { String::new() } else { format!("§7{}x ", long(*n as f64)) };
            profit.push(format!("{many}{name}§7: §6{}", if *worth > 0.0 { brief(*worth) } else { "?".into() }));
        }
        if finds.len() > MOST {
            let rest: f64 = finds[MOST..].iter().map(|f| f.2).sum();
            profit.push(format!("§7+{}: §6{}", finds.len() - MOST, brief(rest)));
        }
        let burrows = self.count(span, BURROWS);
        let hourly = |n: f64, colour: char| self.rate(span, n).map(|r| format!(" §7(§{colour}{}/h§7)", brief(r))).unwrap_or_default();
        profit.push(format!("§e{}§7: §b{}{}", say("hql.diana.burrows"), long(burrows as f64), hourly(burrows as f64, 'b')));
        let worth = self.profit(span, prices);
        profit.push(format!("§e{}§7: §6{} Coins{}", say("hql.diana.profit"), brief(worth), hourly(worth, '6')));
        let seconds = self.count(span, SECONDS) as f64;
        profit.push(format!("§e{}§7: §f{}", say("hql.diana.time"), if seconds > 0.0 { time(seconds) } else { "0s".into() }));

        let mut mobs = vec![format!("§6§lDiana Mobs §7({of})")];
        let all = self.count(span, TOTAL);
        for (n, mob) in MOBS.into_iter().enumerate() {
            let own = self.count(span, mob);
            let part = own as f64 * 100.0 / all.max(1) as f64;
            let shared = self.count(span, &format!("{mob}{SHARED}"));
            // The rare ones always, the others once met.
            if n >= RARE.len() && own == 0 {
                continue;
            }
            let shared = if shared > 0 { format!(" §7[§b{shared} LS§7]") } else { String::new() };
            mobs.push(format!("§{}{mob}§7: §f{} §7({}%){shared}", if n < 4 { 'd' } else if n < 6 { '5' } else { 'a' }, long(own as f64), percent(part)));
        }
        mobs.push(format!("§e{}§7: §f{}{}", say("hql.diana.all"), long(all as f64), hourly(all as f64, 'b')));

        let mut since = vec!["§6§lDiana Since".to_owned()];
        since.extend(SINCE.iter().map(|s| format!("§e{} §7{} §e{}§7: §b{}", s.3, say("hql.diana.since"), s.4, self.since(s.0))));
        [profit, mobs, since]
    }
    fn since(&self, key: &str) -> i64 {
        self.since.get(key).copied().unwrap_or(0)
    }
    /// The answer to `!since what`; the rarest hunted ones without `what`. `None` for what isn't counted.
    pub fn tell_since(&self, what: &str) -> Option<String> {
        let line = |s: &(&str, &str, &str, &str, &str)| format!("{} since {}: {}", s.3, s.4, self.since(s.0));
        if what.is_empty() {
            return Some(["inq", "chim", "king", "manti", "sphinx"].iter().filter_map(|key| SINCE.iter().find(|s| s.0 == *key)).map(line).collect::<Vec<_>>().join(" | "));
        }
        let what = match what {
            "chimera" | "chims" => "chim",
            "inqs" | "inquisitor" => "inq",
            "kings" | "minos" => "king",
            "manticore" | "mantis" => "manti",
            "brain" | "brainfood" => "food",
            "daedalus" | "sticks" => "stick",
            other => other,
        };
        SINCE.iter().find(|s| s.0 == what).map(line)
    }
    pub fn tell_profit(&self, span: Span, prices: &Prices) -> String {
        let worth = self.profit(span, prices);
        let rate = self.rate(span, worth).map(|r| format!(" ({}/h)", brief(r))).unwrap_or_default();
        format!("Diana profit: {} Coins{rate}", brief(worth))
    }
    pub fn tell_burrows(&self, span: Span) -> String {
        let n = self.count(span, BURROWS) as f64;
        let rate = self.rate(span, n).map(|r| format!(" ({}/h)", brief(r))).unwrap_or_default();
        format!("Burrows: {}{rate}", long(n))
    }
    /// "Inquisitors: 12 (1,4%) +3 LS": those of all the creatures, or the chimeras of the inquisitors.
    fn tell(&self, span: Span, name: &str, what: &str, of: &str) -> String {
        let (n, all) = (self.count(span, what), self.count(span, of));
        let shared = self.count(span, &format!("{what}{SHARED}"));
        let shared = if shared > 0 { format!(" +{shared} LS") } else { String::new() };
        format!("{name}: {n} ({}%){shared}", percent(n as f64 * 100.0 / all.max(1) as f64))
    }
    pub fn tell_inquisitors(&self, span: Span) -> String {
        self.tell(span, "Inquisitors", "Minos Inquisitor", TOTAL)
    }
    pub fn tell_chimeras(&self, span: Span) -> String {
        self.tell(span, "Chimeras", "Chimera", "Minos Inquisitor")
    }
}
fn percent(n: f64) -> String {
    format!("{n:.1}").replace('.', ",")
}
/// "You received 2 Harpy Shards for assisting Someone!", "a Harpy Shard" or "2 Harpy Shards!".
fn shard(text: &str) -> Option<(i64, &'static str)> {
    let text = text.strip_prefix("You received ").unwrap_or(text);
    let (n, rest) = text.split_once(' ')?;
    let n = if matches!(n, "a" | "an") { 1 } else { amount(n.trim_start_matches('x'))? };
    let name = rest.split(" Shard").next().filter(|name| name.len() < rest.len())?;
    SHARDS.iter().find(|s| **s == name).map(|s| (n, *s))
}
/// What the purse holds, by a line of the scoreboard: "Purse: 1,234,567 (+12)".
pub fn purse(line: &str) -> Option<i64> {
    let line = plain(line);
    let (_, rest) = line.split_once("Purse: ").or_else(|| line.split_once("Piggy: "))?;
    let whole: String = rest.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == ',').filter(char::is_ascii_digit).collect();
    whole.parse().ok()
}