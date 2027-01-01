//! What there is to know of the slayers without the game: the bosses, their quests, what the names
//! over them say, how long they take, and the RNG Meter.

use crate::data::{brief, long, plain};
use crate::json::{Json, quoted};
use crate::ui::World;
use std::collections::{BTreeMap, VecDeque};

pub struct Boss {
    /// How its settings end.
    pub key: &'static str,
    /// The mob in the messages of the chat: "Wolf Slayer LVL 5".
    pub mob: &'static str,
    /// Its names over its head: the one of its quest first.
    pub names: &'static [&'static str],
    /// What kinds of entity it is.
    pub kinds: &'static [&'static str],
    pub rgb: u32,
    pub minis: &'static [&'static str],
    /// The experience, the price and the health of each tier.
    pub xp: &'static [u32],
    pub cost: &'static [u32],
    pub health: &'static [f64],
    /// Where its mobs are, as the scoreboard calls it.
    pub zones: &'static [&'static str],
}
pub const REVENANT: usize = 0;
pub const TARANTULA: usize = 1;
pub const SVEN: usize = 2;
pub const VAMPIRE: usize = 3;
pub const VOIDGLOOM: usize = 4;
pub const INFERNO: usize = 5;
pub const BOSSES: [Boss; 6] = [
    Boss {
        key: "rev", mob: "Zombie", names: &["Revenant Horror", "Atoned Horror"], kinds: &["zombie"], rgb: 0x55_FF55,
        minis: &["Revenant Sycophant", "Revenant Champion", "Deformed Revenant", "Atoned Champion", "Atoned Revenant"],
        xp: &[5, 25, 100, 500, 1500], cost: &[2000, 7500, 20_000, 50_000, 100_000], health: &[500.0, 20e3, 400e3, 1.5e6, 10e6],
        zones: &["Graveyard", "Revenant Cave", "Crypts", "Coal Mine"],
    },
    Boss {
        key: "tara", mob: "Spider", names: &["Tarantula Broodfather", "Conjoined Brood"], kinds: &["spider", "cave_spider"], rgb: 0xFF_5555,
        minis: &["Tarantula Vermin", "Tarantula Beast", "Mutant Tarantula", "Primordial Jockey", "Primordial Viscount"],
        xp: &[5, 25, 100, 500, 1500], cost: &[2000, 7500, 20_000, 50_000, 100_000], health: &[750.0, 30e3, 900e3, 2.4e6, 10e6],
        zones: &["Spider Mound", "Arachne's Burrow", "Arachne's Sanctuary", "Burning Desert"],
    },
    Boss {
        key: "sven", mob: "Wolf", names: &["Sven Packmaster", "Packmaster Soul"], kinds: &["wolf"], rgb: 0x55_FFFF,
        minis: &["Pack Enforcer", "Sven Follower", "Sven Alpha", "Follower Soul", "Primal Soul"],
        xp: &[5, 25, 100, 500, 1500], cost: &[2000, 7500, 20_000, 50_000, 100_000], health: &[2e3, 40e3, 750e3, 2e6],
        zones: &["Ruins", "Howling Cave", "Soul Cave", "Spirit Cave", "Restless Cave"],
    },
    Boss {
        key: "vamp", mob: "Vampire", names: &["Riftstalker Bloodfiend", "Bloodfiend"], kinds: &["player"], rgb: 0xAA_0000,
        minis: &[],
        xp: &[10, 25, 60, 120, 150], cost: &[2000, 4000, 5000, 7000, 10_000], health: &[625.0, 1100.0, 1800.0, 2400.0, 3000.0],
        zones: &["Stillgore Château", "Oubliette"],
    },
    Boss {
        key: "void", mob: "Enderman", names: &["Voidgloom Seraph"], kinds: &["enderman"], rgb: 0xFF_55FF,
        minis: &["Voidling Devotee", "Voidling Radical", "Voidcrazed Maniac"],
        xp: &[5, 25, 100, 500], cost: &[2000, 7500, 20_000, 50_000], health: &[300e3, 12e6, 50e6, 210e6],
        zones: &["Void Sepulture", "Zealot Bruiser Hideout", "Dragon's Nest", "The End"],
    },
    Boss {
        key: "blaze", mob: "Blaze", names: &["Inferno Demonlord"], kinds: &["blaze"], rgb: 0xFF_AA00,
        minis: &["Flare Demon", "Kindleheart Demon", "Burningsoul Demon"],
        xp: &[5, 25, 100, 500], cost: &[10_000, 25_000, 60_000, 150_000], health: &[2.5e6, 10e6, 45e6, 150e6],
        zones: &["Stronghold", "The Wasteland", "Smoldering Tomb"],
    },
];
/// The demons an Inferno Demonlord splits into, with their kinds.
pub const DEMONS: [(&str, &str); 2] = [("ⓉⓎⓅⒽⓄⒺⓊⓈ", "zombified_piglin"), ("ⓆⓊⒶⓏⒾⒾ", "wither_skeleton")];

/// The setting `what` of boss `n`.
pub fn key(what: &str, n: usize) -> String {
    format!("slay_{what}_{}", BOSSES[n].key)
}
/// The one whose mobs are in `zone`.
pub fn zoned(zone: &str) -> Option<usize> {
    BOSSES.iter().position(|b| b.zones.contains(&zone))
}
/// The one with this mob: "Wolf".
pub fn of_mob(mob: &str) -> Option<usize> {
    BOSSES.iter().position(|b| b.mob == mob)
}

/// "1,234", "2.4k", "10M": a number, whatever follows it.
pub fn amount(text: &str) -> Option<f64> {
    let text = text.trim_start();
    let end = text.find(|c: char| !c.is_ascii_digit() && c != ',' && c != '.').unwrap_or(text.len());
    let n: f64 = text[..end].replace(',', "").parse().ok()?;
    Some(n * match text[end..].chars().next() {
        Some('k' | 'K') => 1e3,
        Some('m' | 'M') => 1e6,
        Some('b' | 'B') => 1e9,
        _ => 1.0,
    })
}
/// "(1,234/2,400) Combat XP": both numbers.
fn parts(text: &str) -> Option<[f64; 2]> {
    let (have, need) = text.split_once('/')?;
    let from = have.rfind(|c: char| !c.is_ascii_alphanumeric() && c != ',' && c != '.').map_or(0, |i| i + have[i..].chars().next().map_or(1, char::len_utf8));
    Some([amount(&have[from..])?, amount(need)?]).filter(|p| p[1] > 0.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    /// The mobs before the boss: how much was done, of how much.
    Grind([f64; 2]),
    Fight,
    Slain,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quest {
    pub boss: usize,
    /// From 1.
    pub tier: usize,
    pub stage: Stage,
}
impl Quest {
    /// Reads the scoreboard's lines, with or without their colours.
    pub fn read(rows: &[String]) -> Option<Self> {
        let rows: Vec<String> = rows.iter().map(|r| plain(r).trim().to_owned()).collect();
        let at = rows.iter().position(|r| r == "Slayer Quest")?;
        let name = rows.get(at + 1)?;
        let boss = BOSSES.iter().position(|b| b.names.iter().any(|n| name.starts_with(n)))?;
        let tier = crate::essence::unroman(name.split_whitespace().last()?)?;
        let line = rows.get(at + 2).map_or("", String::as_str);
        let stage = if line.contains("Slay the boss") {
            Stage::Fight
        } else if line.contains("slain") {
            Stage::Slain
        } else {
            Stage::Grind(parts(line).unwrap_or([0.0, 1.0]))
        };
        Some(Self { boss, tier: tier.clamp(1, BOSSES[boss].health.len()), stage })
    }
    pub fn title(&self) -> String {
        format!("{} {}", BOSSES[self.boss].names[0], crate::price::roman(self.tier as i64))
    }
    pub fn cost(&self) -> i64 {
        BOSSES[self.boss].cost.get(self.tier - 1).copied().map_or(0, i64::from)
    }
    pub fn xp(&self, boost: f64) -> f64 {
        BOSSES[self.boss].xp.get(self.tier - 1).map_or(0.0, |n| f64::from(*n) * boost)
    }
    /// The most health of the one named `name`.
    pub fn health(&self, name: &str) -> f64 {
        if name.contains("Conjoined Brood") { 20e6 } else { BOSSES[self.boss].health.get(self.tier - 1).copied().unwrap_or(1.0) }
    }
}
/// How many mobs are left: the last few steps of the quest tell what one gives.
#[derive(Default)]
pub struct Kills {
    last: Option<[f64; 2]>,
    steps: VecDeque<f64>,
}
impl Kills {
    pub fn see(&mut self, stage: Stage) {
        let Stage::Grind(now) = stage else { return };
        if let Some(last) = self.last {
            if last[1] != now[1] || now[0] < last[0] {
                self.steps.clear();
            } else if now[0] > last[0] {
                // A miniboss is no measure.
                let step = now[0] - last[0];
                if self.steps.is_empty() || step < 4.0 * self.usual() {
                    self.steps.push_back(step);
                    self.steps.truncate(20);
                    if self.steps.len() > 12 {
                        self.steps.pop_front();
                    }
                }
            }
        }
        self.last = Some(now);
    }
    /// The middle of the last steps: two mobs at once now and then change nothing.
    fn usual(&self) -> f64 {
        let mut all: Vec<f64> = self.steps.iter().copied().collect();
        all.sort_by(f64::total_cmp);
        all.get((all.len().max(1) - 1) / 2).copied().unwrap_or(0.0)
    }
    pub fn left(&self) -> Option<u32> {
        let [have, need] = self.last?;
        let step = self.usual();
        (step > 0.0).then(|| ((need - have).max(0.0) / step).ceil() as u32)
    }
}

/// What the name over a boss tells.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub boss: usize,
    pub name: &'static str,
    pub health: Option<f64>,
    /// The hits its shield still takes.
    pub hits: Option<u32>,
    /// Whether a Shuriken is stuck in it, whether the Steak Stake kills it.
    pub shuriken: bool,
    pub steak: bool,
}
pub fn tag(text: &str) -> Option<Tag> {
    let text = plain(text);
    let (boss, name) = BOSSES.iter().enumerate().find_map(|(n, b)| Some((n, *b.names.iter().find(|name| text.contains(**name))?)))?;
    let after = &text[text.find(name)? + name.len()..];
    let words: Vec<&str> = after.split_whitespace().collect();
    let health = words.iter().find_map(|w| w.strip_suffix('❤')).and_then(amount).or_else(|| after.contains('❤').then(|| words.iter().rev().find_map(|w| amount(w))).flatten());
    let hits = words.windows(2).find(|w| w[1].starts_with("Hit")).and_then(|w| amount(w[0])).map(|n| n as u32);
    Some(Tag { boss, name, health, hits, shuriken: text.contains('✯'), steak: text.contains('҉') })
}
/// The miniboss named in `text`: whose, and its name.
pub fn mini(text: &str) -> Option<(usize, &'static str)> {
    BOSSES.iter().enumerate().find_map(|(n, b)| Some((n, *b.minis.iter().find(|m| text.contains(**m))?)))
}
/// Whose boss it is: "Spawned by: Alex", "Alex's SLAYER BOSS".
pub fn owner(text: &str) -> Option<&str> {
    let text = text.trim();
    let name = text.strip_prefix("Spawned by: ").or_else(|| text.strip_suffix(" SLAYER BOSS").map(|t| t.trim_end_matches("'s").trim_end_matches('\'')))?;
    Some(name.trim()).filter(|n| !n.is_empty())
}
/// "03:12", maybe with a count before it: "4 03:12", the stacks of the Bloodfrenzy.
pub fn timer(text: &str) -> Option<(Option<u32>, u32)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let at = words.iter().position(|w| w.split_once(':').is_some_and(|(m, s)| !m.is_empty() && s.len() == 2 && (m.to_owned() + s).chars().all(|c| c.is_ascii_digit())))?;
    let (minutes, seconds) = words[at].split_once(':')?;
    let count = at.checked_sub(1).and_then(|n| words[n].parse().ok());
    Some((count, minutes.parse::<u32>().ok()? * 60 + seconds.parse::<u32>().ok()?))
}
/// "7s 8 hits": what a Fire Pillar still takes.
pub fn pillar(text: &str) -> Option<[u32; 2]> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let [seconds, hits, "hits" | "hit"] = words[..] else { return None };
    Some([seconds.strip_suffix('s')?.parse().ok()?, hits.parse().ok()?])
}
/// "12s 3/5": what an egg sac still takes.
pub fn egg(text: &str) -> Option<(u32, String)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let [seconds, hits] = words[..] else { return None };
    let whole = hits.split_once('/').is_some_and(|(a, b)| [a, b].iter().all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())));
    whole.then_some(())?;
    Some((seconds.strip_suffix('s')?.parse().ok()?, hits.to_owned()))
}
/// A number of damage: "✧1,234✧", "56,789".
pub fn damage(text: &str) -> bool {
    let text = plain(text);
    let bare = text.trim().trim_matches(['✧', '✯', '⚔', '+', '❤', '♞', '☄', '✷', 'ﬗ']);
    !bare.is_empty() && bare.starts_with(|c: char| c.is_ascii_digit()) && bare.chars().all(|c| c.is_ascii_digit() || c == ',')
}
/// The mobs one kills for a quest: their names are of no use at full health, nor once dead.
const MOBS: [&[&str]; 6] = [
    &["Zombie", "Zombie Villager", "Crypt Ghoul", "Graveyard Zombie"],
    &["Dasher Spider", "Weaver Spider", "Splitter Spider", "Voracious Spider", "Silverfish", "Flaming Spider"],
    &["Wolf", "Howling Spirit", "Pack Spirit"],
    &[],
    &["Enderman", "Voidling Fanatic"],
    &["Blaze", "Mutated Blaze", "Bezal", "Smoldering Blaze"],
];
/// Whose mob it is, when its name says nothing worth reading.
pub fn dull(text: &str) -> Option<usize> {
    let text = plain(text);
    let rest = text.trim().strip_prefix("[Lv")?.split_once("] ")?.1;
    let (name, health) = rest.trim().rsplit_once(' ')?;
    let (have, most) = health.strip_suffix('❤')?.split_once('/')?;
    let name = name.trim_matches(|c: char| !c.is_ascii_alphabetic());
    let n = MOBS.iter().position(|m| m.contains(&name))?;
    (have == most || have == "0").then_some(n)
}
/// The attunements, with their colours and the blades that have them.
pub const TUNES: [(&str, u32); 4] = [("ASHEN", 0x55_5555), ("SPIRIT", 0xFF_FFFF), ("AURIC", 0xFF_FF55), ("CRYSTAL", 0x55_FFFF)];
pub fn tune(text: &str) -> Option<usize> {
    TUNES.iter().position(|t| text.contains(t.0))
}
/// The two attunements of the dagger `id`.
pub fn dagger(id: &str) -> Option<[usize; 2]> {
    let has = |names: [&str; 3]| names.iter().any(|n| id.starts_with(n));
    if has(["FIREDUST_DAGGER", "BURSTFIRE_DAGGER", "HEARTFIRE_DAGGER"]) {
        Some([0, 2])
    } else if has(["MAWDUST_DAGGER", "BURSTMAW_DAGGER", "HEARTMAW_DAGGER"]) {
        Some([1, 3])
    } else {
        None
    }
}
/// The phase of `parts` a boss is in, from its health.
pub fn phase(health: f64, most: f64, parts: u32) -> u32 {
    let gone = (1.0 - health / most.max(1.0)).clamp(0.0, 1.0);
    ((gone * f64::from(parts)) as u32 + 1).min(parts)
}
/// Its health as words and as a bar.
pub fn bar(health: f64, most: f64) -> String {
    let part = (health / most.max(1.0)).clamp(0.0, 1.0);
    let colour = if part > 0.5 { 'a' } else if part > 0.2 { 'e' } else { 'c' };
    let full = (part * 24.0).ceil() as usize;
    format!("§{colour}{}§8{} §f{}§7/{}❤ §{colour}{:.0}%", "|".repeat(full), "|".repeat(24 - full), brief(health), brief(most), part * 100.0)
}
/// How fast its health goes, from what it was over the last seconds.
#[derive(Default)]
pub struct Pace(VecDeque<(u64, f64)>);
impl Pace {
    const OVER: u64 = 5000;
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn see(&mut self, health: f64, now: u64) {
        self.0.push_back((now, health));
        while self.0.front().is_some_and(|f| now.saturating_sub(f.0) > Self::OVER) {
            self.0.pop_front();
        }
    }
    /// The damage and the healing of a second.
    pub fn each(&self) -> Option<[f64; 2]> {
        let (first, last) = (self.0.front()?, self.0.back()?);
        let past = last.0.saturating_sub(first.0) as f64 / 1000.0;
        if past < 1.0 {
            return None;
        }
        let mut all = [0.0; 2];
        for (a, b) in self.0.iter().zip(self.0.iter().skip(1)) {
            all[usize::from(b.1 > a.1)] += (b.1 - a.1).abs();
        }
        Some(all.map(|n| n / past))
    }
    pub fn line(&self) -> Option<String> {
        let [hurt, heals] = self.each()?;
        let heals = if heals > 0.0 { format!(" §7| §a+{}/s", brief(heals)) } else { String::new() };
        Some(format!("§c-{}/s{heals}", brief(hurt)))
    }
}

/// What the chat says of a quest.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Started,
    Slain,
    Complete,
    Failed,
    Cocooned,
    /// The level of a slayer, and the experience its next one takes, 0 at the last.
    Level(usize, u32, f64),
    /// What the RNG Meter holds.
    Meter(f64),
    /// The item chosen in the RNG Meter of a slayer.
    Goal(Option<usize>, String),
    Mini,
    /// A rare drop, and whether it is among the rarest.
    Drop(String, bool),
}
pub fn said(line: &str) -> Option<Said> {
    let line = plain(line);
    let line = line.trim();
    match line {
        "SLAYER QUEST STARTED!" => return Some(Said::Started),
        "NICE! SLAYER BOSS SLAIN!" => return Some(Said::Slain),
        "SLAYER QUEST COMPLETE!" => return Some(Said::Complete),
        "SLAYER QUEST FAILED!" | "Your Slayer Quest has been cancelled!" => return Some(Said::Failed),
        _ => {}
    }
    if line.starts_with("YOU COCOONED YOUR SLAYER BOSS") {
        return Some(Said::Cocooned);
    }
    if line.starts_with("SLAYER MINI-BOSS ") {
        return Some(Said::Mini);
    }
    if let Some(stored) = line.strip_prefix("RNG Meter - ").and_then(|l| l.strip_suffix(" Stored XP")) {
        return amount(stored).map(Said::Meter);
    }
    if let Some(rest) = line.strip_prefix("You set your ").filter(|l| l.contains("RNG Meter to drop ")) {
        let which = BOSSES.iter().position(|b| rest.starts_with(b.mob) || b.names.iter().any(|n| rest.contains(n)));
        return Some(Said::Goal(which, rest.split_once("to drop ")?.1.trim_end_matches('!').to_owned()));
    }
    let up = line.strip_prefix("LVL UP! ➜ ");
    if let Some((mob, rest)) = up.unwrap_or(line).split_once(" Slayer LVL ") {
        let which = of_mob(mob)?;
        let level = amount(rest)? as u32;
        let next = rest.split_once("Next LVL in ").and_then(|r| amount(r.1)).unwrap_or(0.0);
        // The one of a level gained says nothing of the next.
        return (up.is_none()).then_some(Said::Level(which, level, next));
    }
    let (head, item) = line.split_once(" DROP!")?;
    let name = item.trim().trim_start_matches('(').split(')').next()?.trim();
    let name = name.split_once("x ").filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).map_or(name, |n| n.1);
    let head = head.trim();
    (["RARE", "VERY RARE", "CRAZY RARE", "INSANE", "PRAY TO RNGESUS"].contains(&head) && !name.is_empty())
        .then(|| Said::Drop(name.to_owned(), ["CRAZY RARE", "INSANE", "PRAY TO RNGESUS"].contains(&head)))
}

/// What is kept of a slayer from one time to the next.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pub level: Option<u32>,
    pub next: f64,
    /// The RNG Meter: what is in it, the item chosen and what that takes. An item "" is none.
    pub meter: f64,
    pub goal: Option<String>,
    pub needs: f64,
    /// The fastest kill of each tier, in milliseconds.
    pub best: BTreeMap<usize, u64>,
}
#[derive(Default)]
pub struct Book {
    file: String,
    pub all: [Kept; 6],
    changed: bool,
    /// How long the last quests took, in milliseconds.
    pub times: VecDeque<u64>,
}
impl Book {
    pub fn at(&mut self, world: &dyn World, file: String) {
        if self.file == file {
            return;
        }
        self.save(world);
        let json = world.load(&file).and_then(|t| Json::parse(&t));
        *self = Self { file, ..Self::default() };
        for (kept, boss) in self.all.iter_mut().zip(&BOSSES) {
            let Some(json) = json.as_ref().and_then(|j| j.get(boss.key)) else { continue };
            let number = |key: &str| json.get(key).and_then(Json::number);
            kept.level = number("level").map(|n| n as u32);
            kept.next = number("next").unwrap_or(0.0);
            kept.meter = number("meter").unwrap_or(0.0);
            kept.needs = number("needs").unwrap_or(0.0);
            kept.goal = json.get("goal").and_then(Json::text).map(str::to_owned);
            kept.best = (1..=5).filter_map(|n| Some((n, number(&format!("best{n}"))? as u64))).collect();
        }
    }
    pub fn save(&mut self, world: &dyn World) {
        if !std::mem::take(&mut self.changed) || self.file.is_empty() {
            return;
        }
        let one = |(k, b): (&Kept, &Boss)| {
            let mut all = vec![format!("\"next\":{},\"meter\":{},\"needs\":{}", k.next, k.meter, k.needs)];
            all.extend(k.level.map(|n| format!("\"level\":{n}")));
            all.extend(k.goal.as_ref().map(|g| format!("\"goal\":{}", quoted(g))));
            all.extend(k.best.iter().map(|(n, t)| format!("\"best{n}\":{t}")));
            format!("\"{}\":{{{}}}", b.key, all.join(","))
        };
        world.keep(&self.file, &format!("{{{}}}", self.all.iter().zip(&BOSSES).map(one).collect::<Vec<_>>().join(",")));
    }
    pub fn change(&mut self, n: usize) -> &mut Kept {
        self.changed = true;
        &mut self.all[n]
    }
    /// A boss died after so long: whether that is a new record.
    pub fn killed(&mut self, quest: &Quest, took: u64) -> bool {
        let best = &mut self.change(quest.boss).best;
        let new = best.get(&quest.tier).is_none_or(|b| took < *b);
        if new {
            best.insert(quest.tier, took);
        }
        new
    }
    pub fn took(&mut self, long: u64) {
        self.times.push_back(long);
        if self.times.len() > 10 {
            self.times.pop_front();
        }
    }
    pub fn mean(&self) -> Option<u64> {
        (!self.times.is_empty()).then(|| self.times.iter().sum::<u64>() / self.times.len() as u64)
    }
}
/// How many bosses of `gain` it takes for `left`.
pub fn bosses(left: f64, gain: f64) -> Option<u32> {
    (gain > 0.0 && left > 0.0).then(|| (left / gain).ceil() as u32)
}
/// "23,4s", "2m 05s".
pub fn lasts(millis: u64) -> String {
    if millis < 60_000 { format!("{:.1}s", millis as f64 / 1000.0).replace('.', ",") } else { format!("{}m {:02}s", millis / 60_000, millis / 1000 % 60) }
}
impl Kept {
    /// The lines of the RNG Meter, for bosses that give `gain`.
    pub fn meter_lines(&self, gain: f64, say: &dyn Fn(&str) -> String) -> Vec<String> {
        let mut out = vec![format!("§d§lRNG Meter§7: §f{}", brief(self.meter))];
        match &self.goal {
            None => {}
            Some(goal) if goal.is_empty() => out.push(format!("§c{}", say("hql.slay.nogoal"))),
            Some(goal) => {
                out.push(format!("§f{goal}"));
                if self.needs > 0.0 {
                    let part = (self.meter / self.needs * 100.0).min(100.0);
                    let left = bosses(self.needs - self.meter, gain).map_or(String::new(), |n| format!(" §7- §b{} §7boss", long(f64::from(n))));
                    out.push(format!("§e{}{left}", format!("{part:.1}%").replace('.', ",")));
                }
            }
        }
        out
    }
}
/// The open menu "Revenant Horror RNG Meter", or a slot of Maddox's: which slayer, the item chosen
/// ("" for none), what the meter holds and what the item takes.
pub fn meter(title: &str, items: &[Option<Vec<String>>]) -> Option<(usize, String, Option<[f64; 2]>)> {
    let boss = BOSSES.iter().position(|b| title.contains("RNG Meter") && title.contains(b.names[0]))?;
    let clean = |lines: &Vec<String>| lines.iter().map(|l| plain(l).trim().to_owned()).collect::<Vec<_>>();
    let mut some = false;
    for lines in items.iter().flatten().map(clean) {
        let text = lines.join(" ");
        some |= text.contains("Click to select") || text.contains("SELECTED");
        if text.contains("SELECTED") {
            let numbers = lines.iter().find_map(|l| parts(l).filter(|p| p[1] >= 100.0));
            return Some((boss, crate::haul::bare(lines.first()?), numbers));
        }
    }
    some.then_some((boss, String::new(), None))
}
/// Whether the item of Maddox's menu can't be started here.
pub fn refused(lines: &[String]) -> bool {
    lines.iter().any(|l| {
        let l = plain(l);
        l.contains("Only inside The Rift!") || l.contains("Doesn't exist here!")
    })
}
/// Whether a reward waits to be taken.
pub fn waits(lines: &[String]) -> bool {
    lines.iter().any(|l| plain(l).contains("Click to claim"))
}
/// "Next Upgrade: +20❈ (0/50)" of a piece of slayer armour: how far it is.
pub fn upgrade(lines: &[String]) -> Option<String> {
    let line = lines.iter().map(|l| plain(l)).find(|l| l.contains("Next Upgrade:"))?;
    let [have, need] = parts(line.rsplit_once('(')?.1)?;
    let name = crate::haul::bare(lines.first()?);
    Some(format!("§f{name}§7: §a{}§7/§a{} §8({:.0}%)", long(have), long(need), have / need * 100.0))
}
/// The effigies of the Château, and those the scoreboard says are not broken: the ones in gray.
pub const EFFIGIES: [[i32; 3]; 6] = [[150, 79, 95], [193, 93, 119], [235, 110, 147], [293, 96, 134], [262, 99, 94], [240, 129, 118]];
pub fn effigies(rows: &[String]) -> Vec<[i32; 3]> {
    let Some(row) = rows.iter().find(|r| plain(r).contains("Effigies")) else { return Vec::new() };
    let (mut colour, mut chars, mut signs) = ('f', row.chars(), Vec::new());
    while let Some(c) = chars.next() {
        if c == '§' {
            colour = chars.next().filter(|c| !matches!(c, 'l' | 'o' | 'r')).unwrap_or(colour);
        } else if !c.is_ascii() {
            signs.push(colour);
        }
    }
    let from = signs.len().saturating_sub(6);
    signs[from..].iter().zip(EFFIGIES).filter(|(c, _)| matches!(c, '7' | '8')).map(|(_, at)| at).collect()
}
