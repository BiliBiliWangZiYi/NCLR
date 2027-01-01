//! Combat everywhere, and the End: the dragons, the Endstone Protector, the ender nodes, the
//! zealots, the ghosts, the bosses of the den, the bestiary, the orbs and flares, the arrows, what
//! any mob brings, the cooldowns on the items and the short damage numbers.
//!
//! The weights, the places and what is said are facts gathered by the SkyHanni and Skyblocker
//! projects in their open repositories.
use crate::compat::ClientCompat as _;

use crate::data::{brief, long, plain, time};
use crate::digs::held_id;
use crate::haul::{Kind, RUNS};
use crate::plots::number;
use crate::waters::Bag;
use crate::zones::{self, At, Block, Cx, Heard, Mark, Sight, Thing};
use crate::{Game, diana};
use mod_api::ItemStack;
use std::collections::{BTreeMap, HashMap};

const END: &str = "The End";
const DEN: &str = "Spider's Den";
/// Where the Endstone Protector may rise.
const PROTECTORS: [(i32, i32); 6] = [(-649, -219), (-644, -269), (-689, -273), (-727, -284), (-639, -328), (-678, -332)];
const RISES: u64 = 20_000;
const ALTAR: Block = [-283, 51, -179];
/// The stages of the Broodmother, and the seconds until she comes, at most.
const STAGES: [(&str, u64); 6] = [("Slain", 150), ("Dormant", 120), ("Soon", 90), ("Awakening", 60), ("Imminent", 30), ("Alive", 0)];
/// The orbs and lanterns: the name, how they are written, how far they reach.
const ORBS: [(&str, &str, f64); 11] = [
    ("Radiant", "§aRadiant", 18.0), ("Mana Flux", "§9Mana Flux", 18.0), ("Overflux", "§5Overflux", 18.0), ("Plasmaflux", "§d§lPlasmaflux", 20.0),
    ("Golemheart Lantern", "§fGolemheart Lantern", 30.0), ("Mithril Lantern", "§aMithril Lantern", 30.0), ("Titanium Lantern", "§9Titanium Lantern", 30.0), ("Glacite Lantern", "§5Glacite Lantern", 30.0),
    ("Will-o'-wisp", "§6§lWill-o'-wisp", 30.0), ("Black Hole", "§5Black Hole", 20.0), ("Umberella", "§9Umberella", 30.0),
];
const FLARES: [(&str, &str); 3] = [
    ("22e2bf6c1ec330247927ba63479e5872ac66b06903c86c82b52dac9f1c971458", "§aWarning Flare"),
    ("9d2bf9864720d87fd06b84efa80b795c48ed539b16523c3b1f1990b40c003f6b", "§9Alert Flare"),
    ("c0062cc98ebda72a6a4b89783adcef2815b483a01d73ea87b3df76072a89d13b", "§5SOS Flare"),
];
/// How long a flare burns, and how far it reaches.
const BURNS: u64 = 180_000;
const FLARE_REACH: f64 = 40.0;
/// How long after the player struck someone their death is the player's, in milliseconds.
const STRUCK: u64 = 5000;

/// "[Lv55] Zealot 13,000/13,000❤": the name, the health left and the most there is.
pub fn mob(name: &str) -> Option<(String, f64, f64)> {
    let rest = name.split_once("[Lv")?.1.split_once(']')?.1.trim();
    let (name, health) = rest.rsplit_once(' ')?;
    let (left, most) = health.trim_end_matches(|c: char| !c.is_ascii_alphanumeric()).split_once('/')?;
    let name = name.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '(' && c != ')');
    Some((name.to_owned(), number(left)?, number(most)?)).filter(|m| !m.0.is_empty())
}
/// How much one weighs for the dragon's drops: the eyes placed, the place in the damage, and both
/// damages, one's own and the first's.
pub fn weight(eyes: u32, place: usize, own: f64, first: f64) -> f64 {
    let ranked = match place {
        _ if own <= 0.0 => 10.0,
        1 => 200.0,
        2 => 175.0,
        3 => 150.0,
        4 => 125.0,
        5 => 110.0,
        6..=8 => 100.0,
        9 | 10 => 90.0,
        11 | 12 => 80.0,
        _ => 70.0,
    };
    ranked + 100.0 * (f64::from(eyes) + if first > 0.0 { own / first } else { 0.0 })
}
/// The number in brackets of "You placed a Summoning Eye! (3/8)".
fn eyes(said: &str) -> Option<u32> {
    said.rsplit_once('(')?.1.split_once("/8)")?.0.trim().parse().ok()
}
/// A line of the bestiary: "Zealot 12: 1,204/2,500": the name, how many and how many for the next.
pub fn beast(line: &str) -> Option<(String, String, Option<(f64, f64)>)> {
    let (name, count) = line.trim().split_once(": ")?;
    let (mob, level) = name.rsplit_once(' ')?;
    if !level.chars().all(|c| c.is_ascii_digit() || "IVX".contains(c)) {
        return None;
    }
    let count = if count.trim() == "MAX" { None } else { count.split_once('/').and_then(|(a, b)| Some((number(a)?, number(b)?))).map(Some)? };
    Some((mob.to_owned(), name.to_owned(), count))
}
/// A drop told of in the chat: "RARE DROP! Sorrow (+134% ✯ Magic Find)".
pub fn drop(said: &str) -> Option<(String, i64)> {
    let start = said.find(" DROP! ")?;
    let first = said[..start].split_whitespace().next()?;
    if !["RARE", "VERY", "CRAZY", "INSANE", "PET", "UNCOMMON"].contains(&first) {
        return None;
    }
    let rest = &said[start + 7..];
    let name = rest.split_once(" (+").map_or(rest, |r| r.0).trim();
    let (name, n) = name.rsplit_once(" x").and_then(|(name, n)| Some((name, n.parse().ok()?))).unwrap_or((name, 1));
    Some((crate::haul::bare(name), n)).filter(|d| !d.0.is_empty())
}
/// An ability on an item: its name, how long it rests in seconds, whether it takes mana.
pub fn abilities(lines: &[String]) -> Vec<(String, f64, bool)> {
    let mut out: Vec<(String, f64, bool)> = Vec::new();
    let mut open: Option<(String, bool)> = None;
    for line in lines {
        let line = plain(line);
        let line = line.trim();
        if let Some(name) = line.split_once("Ability: ").map(|l| l.1) {
            let clicks = [" RIGHT CLICK", " LEFT CLICK", " SNEAK", " HOLD", " TOGGLE"].iter().filter_map(|c| name.find(c)).min();
            open = Some((name[..clicks.unwrap_or(name.len())].trim().to_owned(), false));
        } else if line.starts_with("Mana Cost:") {
            open = open.map(|o| (o.0, true));
        } else if let Some(rest) = line.strip_prefix("Cooldown: ")
            && let (Some((name, mana)), Some(seconds)) = (open.take(), rest.trim_end_matches('s').trim().parse::<f64>().ok())
        {
            out.push((name, seconds, mana));
        }
    }
    out
}
/// The ability whose mana the line over the hotbar says was spent: "-150 Mana (Instant Transmission)".
pub fn cast(line: &str) -> Option<String> {
    let line = plain(line);
    let (before, rest) = line.split_once(" Mana (")?;
    before.rsplit(' ').next()?.starts_with('-').then(|| rest.split(')').next().unwrap_or("").trim().to_owned()).filter(|n| !n.is_empty())
}
/// A damage number made short: "✧1,234,567✧" is "§e✧1.2M✧". Nothing where it is none or already short.
pub fn damage(text: &str) -> Option<String> {
    let line = plain(text);
    let line = line.trim();
    let signs = |c: char| !c.is_ascii_digit() && !c.is_ascii_alphanumeric() && c != ',' && !c.is_whitespace();
    let number = line.trim_matches(signs);
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit() || c == ',') || line.contains('/') {
        return None;
    }
    let n: f64 = number.replace(',', "").parse().ok()?;
    let crit = line.contains(['✧', '✯']);
    if n < 1000.0 || !crit && line.chars().any(signs) && !line.contains('❤') && line.len() > number.len() + 6 {
        return None;
    }
    let colour = match n {
        _ if !crit => '7',
        _ if n >= 1e9 => 'd',
        _ if n >= 1e8 => 'c',
        _ if n >= 1e7 => '6',
        _ if n >= 1e6 => 'e',
        _ => 'f',
    };
    let (before, after) = line.split_once(number)?;
    Some(format!("§{colour}{before}{}{after}", brief(n)))
}

struct Hit {
    name: String,
    struck: u64,
    seen: u64,
    dead: bool,
}
/// Portals and sparks around a block: the sides they come from, how many, and since when it is sure.
#[derive(Default)]
struct Node {
    sides: u8,
    many: u32,
    since: u64,
    sure: u64,
}
#[derive(Default)]
struct Dragon {
    placed: u32,
    own: u32,
    kind: String,
    left: Option<f64>,
    damage: f64,
    first: f64,
    place: usize,
    ended: u64,
}
#[derive(Default)]
pub struct Combat {
    hits: HashMap<u32, Hit>,
    bag: Bag,
    dragon: Dragon,
    protector: (u32, usize, u64),
    nodes: HashMap<Block, Node>,
    arachne: Option<(u64, bool)>,
    brood: (String, u64),
    ghosts: Option<f64>,
    beasts: BTreeMap<String, f64>,
    last_beast: Option<(String, u64)>,
    hunted: Option<(String, u64)>,
    flares: HashMap<u32, u64>,
    /// When each ability is ready again, and what the items of the hotbar can do.
    rests: HashMap<String, u64>,
    skills: Vec<(u64, Vec<(String, f64, bool)>)>,
}
impl Combat {
    pub fn leave(&mut self) {
        let rests = std::mem::take(&mut self.rests);
        *self = Self { rests, ..Self::default() };
        self.bag.settle(0);
    }
    pub fn follow(&mut self, s: &Sight, c: &mut Cx) {
        let kills = self.kills(s);
        let gains = self.bag.gains(s.host, s.now);
        for name in &kills {
            if s.area == END && name.contains("Zealot") {
                c.book.put("zealots", c.book.num("zealots") + 1.0);
                c.book.put("eyeless", c.book.num("eyeless") + 1.0);
            }
            if s.shows(zones::HUNTED) {
                if self.hunted.as_ref().is_none_or(|h| h.0 != *name) {
                    c.hauls.forget(Kind::Mobs);
                }
                self.hunted = Some((name.clone(), s.now));
                c.hauls.add(Kind::Mobs, RUNS, 1, s.now);
            }
        }
        if self.hunted.as_ref().is_some_and(|h| s.now - h.1 < 8000) {
            gains.iter().for_each(|(name, n)| c.hauls.add(Kind::Mobs, name, *n, s.now));
        }
        if let Some((name, _)) = &self.hunted && s.shows(zones::HUNTED) {
            c.tracker(s, zones::HUNTED, Kind::Mobs, 300_000);
            if let Some(first) = c.texts[zones::HUNTED].first_mut() {
                *first = format!("§6§l{name}");
            }
        }
        match s.area.as_str() {
            END => self.end(s, c, &gains),
            DEN => self.den(s, c),
            "Dwarven Mines" => self.mist(s, c),
            _ => {}
        }
        self.bestiary(s, c);
        self.orbs(s, c);
        self.arrows(s, c);
        self.learn(s);
        if s.on("mob_bars") {
            for t in s.things().iter().filter(|t| t.kind == "armor_stand" && t.name.contains('❤') && s.far(t.at) < 24.0) {
                if let Some((_, left, most)) = mob(&t.name) && most > 0.0 && s.sees(t.at) {
                    let mut mark = Mark { at: At::Of(t.entity, 0.0), half: 0.0, tall: 0.0, rgb: 0xFF_FFFF, through: false, line: false, label: String::new(), bar: None };
                    mark.bar = Some((left / most).clamp(0.0, 1.0) as f32);
                    c.marks.push(mark);
                }
            }
        }
    }
    /// The names of those the player struck and who died since the last look.
    fn kills(&mut self, s: &Sight) -> Vec<String> {
        if self.hits.is_empty() {
            return Vec::new();
        }
        let named: Vec<&Thing> = s.things().iter().filter(|t| t.name.contains("[Lv")).collect();
        for t in s.things() {
            let Some(hit) = self.hits.get_mut(&t.entity.id()) else { continue };
            hit.seen = s.now;
            let over = named.iter().filter(|n| diana::far([n.at[0], t.at[1], n.at[2]], t.at) < 1.0 && (n.at[1] - t.at[1]).abs() < 5.0).filter_map(|n| mob(&n.name)).next();
            if let Some((name, left, _)) = over {
                hit.name = name;
                hit.dead |= left <= 0.0;
            }
            hit.dead |= s.host.client_living_snapshot(t.entity).is_some_and(|l| l.alive == Some(false) || l.health.is_some_and(|h| h <= 0.0));
        }
        let mut out = Vec::new();
        self.hits.retain(|_, hit| {
            // Gone right after a blow, it died of it.
            let over = hit.dead || hit.seen < s.now && hit.struck + 1500 > hit.seen;
            if over && !hit.name.is_empty() && s.now - hit.struck < STRUCK {
                out.push(std::mem::take(&mut hit.name));
            }
            !over && s.now - hit.struck < 30_000
        });
        out
    }
    pub fn strikes(&mut self, id: u32, now: u64) {
        let hit = self.hits.entry(id).or_insert(Hit { name: String::new(), struck: now, seen: now, dead: false });
        hit.struck = now;
    }

    fn end(&mut self, s: &Sight, c: &mut Cx, gains: &[(String, i64)]) {
        // The dragon.
        let d = &mut self.dragon;
        let row = |start: &str| s.rows.iter().find_map(|r| number(plain(r).trim().strip_prefix(start)?.split_whitespace().next()?.trim_end_matches(|c: char| !c.is_ascii_alphanumeric())));
        d.left = row("Dragon HP:");
        if let Some(own) = row("Your Damage:") {
            d.damage = own;
        }
        if d.left.is_some() {
            let mut all: Vec<(String, f64)> = s.tab.iter().filter_map(|l| {
                let l = plain(l);
                let (name, n) = l.trim().split_once(": ")?;
                Some((name.to_owned(), number(n.strip_suffix('❤')?)?))
            }).collect();
            all.sort_by(|a, b| b.1.total_cmp(&a.1));
            if let Some(first) = all.first() {
                d.first = first.1.max(d.damage);
                d.place = all.iter().filter(|a| a.1 > d.damage).count() + 1;
            }
        }
        let mut lines = Vec::new();
        if d.placed > 0 || !d.kind.is_empty() {
            lines.push(format!("§5§l{}", if d.kind.is_empty() { "Dragon".to_owned() } else { format!("{} Dragon", d.kind) }));
            lines.push(format!("§eEyes§7: §b{}§7/8 §7({}: §d{}§7)", d.placed, s.say("hql.end.own"), d.own));
            if let Some(left) = d.left {
                lines.push(format!("§e{}§7: §c{}", s.say("hql.end.health"), brief(left)));
            }
            if !d.kind.is_empty() {
                lines.push(format!("§e{}§7: §b{}{}", s.say("hql.end.weight"), long(weight(d.own, d.place.max(1), d.damage, d.first)), if d.place > 0 { format!(" §7(#{})", d.place) } else { String::new() }));
            }
        }
        // What comes in after the fight is the dragon's.
        if d.ended > 0 && s.now - d.ended < 60_000 {
            for (name, n) in gains.iter().filter(|g| g.0.contains("Dragon") || g.0.contains("Travel Scroll") || g.0.contains("Aspect of the Dragons") || g.0.contains("Ritual Residue")) {
                c.hauls.add(Kind::Dragon, name, *n, s.now);
            }
        }
        c.tracker(s, zones::DRAGON, Kind::Dragon, 600_000);
        let earned = std::mem::take(&mut c.texts[zones::DRAGON]);
        c.texts[zones::DRAGON] = lines.into_iter().chain(earned).collect();
        self.protects(s, c);
        // The nodes.
        for (name, n) in gains.iter().filter(|g| g.0 == "Mite Gel") {
            c.hauls.add(Kind::Nodes, name, *n, s.now);
        }
        c.tracker(s, zones::NODES, Kind::Nodes, 300_000);
        self.nodes.retain(|_, n| s.now - n.since < 6000);
        if s.on("end_nodes") {
            for (at, _) in self.nodes.iter().filter(|n| n.1.sure > 0 && s.now - n.1.sure < 5000) {
                if s.block(*at).is_some_and(|b| b == "end_stone" || b == "obsidian") {
                    c.marks.push(Mark::block(*at, 0xAA_00FF).told("Ender Node").tested());
                }
            }
        }
    }
    /// The zealots, and the Endstone Protector they bring.
    fn protects(&mut self, s: &Sight, c: &mut Cx) {
        let (all, since) = (c.book.num("zealots"), c.book.num("eyeless"));
        let mut lines = vec!["§5§lZealots".to_owned(), format!("§e{}§7: §b{}", s.say("hql.end.since"), long(since)), format!("§e{}§7: §b{}", s.say("hql.end.kills"), long(all))];
        let eyes = c.book.num("eyes");
        if eyes > 0.0 {
            lines.push(format!("§eSummoning Eyes§7: §d{} §7({}: {})", long(eyes), s.say("hql.end.mean"), long((all / eyes).round())));
        }
        let (stage, at, since) = &mut self.protector;
        if *since == 0 && c.due("protector", 1000, s.now) {
            let head = |n: &usize| (0..5).find(|k| s.block([PROTECTORS[*n].0, 5 + k, PROTECTORS[*n].1]).is_some_and(|b| b.starts_with("player_")));
            if let Some((n, k)) = (0..PROTECTORS.len()).find_map(|n| Some((n, head(&n)?))) {
                (*at, *stage) = (n, k as u32 + 1);
            }
        }
        let place = |n: usize| s.say(&format!("hql.end.spot{n}"));
        if *since > 0 && s.now - *since < RISES {
            let left = (RISES - (s.now - *since)) / 1000;
            lines.push(format!("§eEndstone Protector§7: §c{left}s"));
            c.marks.push(Mark::block([PROTECTORS[*at].0, 6, PROTECTORS[*at].1], 0xFF_5555).told(format!("Endstone Protector §c{left}s")).led(s.on("end_protector")));
        } else if *since > 0 && s.now - *since > 120_000 {
            self.protector = Default::default();
        } else if *since == 0 {
            lines.push(format!("§eEndstone Protector§7: §b{}§7/5{}", stage, if *stage > 0 { format!(" §7({})", place(*at)) } else { String::new() }));
        }
        c.texts[zones::EYES_AT] = lines;
    }
    fn den(&mut self, s: &Sight, c: &mut Cx) {
        let mut lines = Vec::new();
        if let Some((at, sure)) = self.arachne {
            let left = at.saturating_sub(s.now);
            if left > 0 {
                let text = format!("§c{},{}s{}", left / 1000, left % 1000 / 100, if sure { "" } else { " ?" });
                lines.push(format!("§fArachne§7: {text}"));
                c.marks.push(Mark::block(ALTAR, 0xFF_5555).told(format!("Arachne {text}")));
            } else if s.now - at > 5000 {
                self.arachne = None;
            }
        }
        if let Some(stage) = s.listed("Broodmother:") {
            let stage = stage.trim_end_matches('!').to_owned();
            let known = STAGES.iter().find(|k| k.0 == stage);
            if self.brood.0 != stage {
                let first = self.brood.0.is_empty();
                self.brood = (stage.clone(), if first { 0 } else { s.now });
                if !first && (stage == "Alive" || stage == "Imminent") {
                    c.alert("pop_brood", "Broodmother", s.say(if stage == "Alive" { "hql.den.alive" } else { "hql.den.soon" }));
                }
            }
            // Seen on the way in, only how long it takes at most is known.
            let left = known.map_or(0, |k| k.1.saturating_sub(if self.brood.1 > 0 { (s.now - self.brood.1) / 1000 } else { 0 }));
            lines.push(format!("§fBroodmother§7: §e{stage}{}", if left > 0 { format!(" §7({}{})", if self.brood.1 > 0 { "" } else { "< " }, time(left as f64)) } else { String::new() }));
        }
        if !lines.is_empty() {
            lines.insert(0, "§c§lSpider's Den".to_owned());
        }
        c.texts[zones::DEN] = lines;
    }
    fn mist(&mut self, s: &Sight, c: &mut Cx) {
        if s.place != "The Mist" {
            self.ghosts = None;
            return;
        }
        let own = s.tab.iter().filter_map(|l| beast(&plain(l))).find(|b| b.0 == "Ghost").and_then(|b| b.2);
        if let Some((n, _)) = own {
            if let Some(more) = self.ghosts.map(|was| n - was).filter(|m| *m > 0.0 && *m < 500.0) {
                c.hauls.add(Kind::Ghosts, RUNS, more as i64, s.now);
            }
            self.ghosts = Some(n);
        }
        c.tracker(s, zones::GHOSTS, Kind::Ghosts, 300_000);
    }
    /// How far the bestiary is with what one kills now.
    fn bestiary(&mut self, s: &Sight, c: &mut Cx) {
        let Some(start) = s.tab.iter().position(|l| plain(l).trim().starts_with("Bestiary:")) else { return };
        for (name, title, count) in s.tab[start + 1..].iter().map_while(|l| beast(&plain(l))) {
            let Some((n, next)) = count else { continue };
            if self.beasts.insert(name.clone(), n).is_some_and(|was| was != n) {
                self.last_beast = Some((name.clone(), s.now));
            }
            if self.last_beast.as_ref().is_some_and(|b| b.0 == name && s.now - b.1 < 60_000) {
                c.texts[zones::BEASTS] = vec![format!("§2{title}§7: §b{}§7/{} §8(-{})", long(n), long(next), long((next - n).max(0.0)))];
            }
        }
    }
    fn orbs(&mut self, s: &Sight, c: &mut Cx) {
        let mut lines: Vec<String> = Vec::new();
        for t in s.things().iter().filter(|t| t.kind == "armor_stand") {
            let known = ORBS.iter().find_map(|o| Some((o, t.name.strip_prefix(o.0)?.trim().strip_suffix('s')?.parse::<u64>().ok()?)));
            if let Some(((_, shown, reach), left)) = known {
                let far = s.far(t.at);
                let line = if far < *reach { format!("{shown} §b{left}s §a{far:.0}m") } else { format!("§8{} {left}s §c{far:.0}m", plain(shown)) };
                if s.on("orb_range") {
                    c.wires.extend(zones::circle([t.at[0], t.at[1] - 1.0, t.at[2]], *reach, if far < *reach { 0x55_FF55 } else { 0xFF_5555 }));
                }
                lines.push(line);
                if far < *reach && left == 5 {
                    c.remind("pop_orb", 3000, s.now, &plain(shown), s.say("hql.orb.ends"));
                }
            } else if t.name.is_empty() && let Some((_, shown)) = s.skin(t, false).and_then(|k| FLARES.iter().find(|f| f.0 == k)) {
                let left = BURNS.saturating_sub(s.now - *self.flares.entry(t.entity.id()).or_insert(s.now)) / 1000;
                let far = s.far(t.at);
                lines.push(format!("{shown} §b{} {}{far:.0}m", time(left as f64), if far < FLARE_REACH { "§a" } else { "§c" }));
                if left == 10 {
                    c.remind("pop_orb", 3000, s.now, &plain(shown), s.say("hql.orb.ends"));
                }
            }
        }
        c.texts[zones::ORBS] = lines;
    }
    fn arrows(&self, s: &Sight, c: &mut Cx) {
        if !s.shows(zones::ARROWS) && !s.on("pop_arrows") {
            return;
        }
        let game = Game(s.host);
        let inventory = s.host.local_inventory().unwrap_or_default();
        // The quiver is in the last slot of the hotbar while a bow is held.
        let Some(quiver) = inventory.get(8).and_then(|i| i.as_ref()) else { return };
        let active = crate::ui::World::lines(&game, quiver).iter().find_map(|l| {
            let l = plain(l);
            let (name, n) = l.trim().strip_prefix("Active Arrow: ")?.rsplit_once(" (")?;
            Some((name.to_owned(), number(n.trim_end_matches(')'))?))
        });
        if let Some((name, n)) = active {
            let colour = if n < 128.0 { 'c' } else if n < 512.0 { 'e' } else { 'a' };
            c.texts[zones::ARROWS] = vec![format!("§f{name}§7: §{colour}{}", long(n))];
            if n < 128.0 {
                c.remind("pop_arrows", 120_000, s.now, &name, format!("{} {}", long(n), s.say("hql.arrows.left")));
            }
        }
    }
    /// What the items of the hotbar can do, read again when one changes.
    fn learn(&mut self, s: &Sight) {
        if !s.on("cool_items") {
            self.skills.clear();
            return;
        }
        let game = Game(s.host);
        let inventory = s.host.local_inventory().unwrap_or_default();
        self.skills.resize_with(9, Default::default);
        for (n, own) in self.skills.iter_mut().enumerate() {
            let stack: Option<&ItemStack> = inventory.get(n).and_then(|i| i.as_ref());
            let is = stack.map_or(0, |i| {
                use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
                BuildHasherDefault::<DefaultHasher>::default().hash_one((held_id(Some(i)), crate::stack::tag(i).and_then(|t| crate::stack::text(t, "uuid"))))
            });
            if own.0 != is {
                *own = (is, stack.map(|i| abilities(&crate::ui::World::lines(&game, i))).unwrap_or_default());
            }
        }
        self.rests.retain(|_, until| *until > s.now);
    }
    /// The player uses what they hold: what takes no mana tells nothing, and rests from now.
    pub fn uses(&mut self, slot: usize, now: u64) {
        for (name, seconds, _) in self.skills.get(slot).into_iter().flat_map(|k| &k.1).filter(|k| !k.2) {
            self.rests.entry(name.clone()).or_insert(now + (seconds * 1000.0) as u64);
        }
    }
    /// Hears the line over the hotbar.
    pub fn bar(&mut self, line: &str, now: u64) {
        let Some(name) = cast(line) else { return };
        let seconds = self.skills.iter().flat_map(|k| &k.1).find(|k| k.0 == name).map(|k| k.1);
        if let Some(seconds) = seconds {
            // The line stays a while: it tells of the same cast.
            self.rests.entry(name).or_insert(now + (seconds * 1000.0) as u64);
        }
    }
    /// How long the item in slot `n` of the hotbar still rests, in seconds.
    pub fn rest(&self, n: usize, now: u64) -> Option<f64> {
        let left = |k: &(String, f64, bool)| self.rests.get(&k.0).and_then(|at| at.checked_sub(now)).filter(|l| *l > 0);
        self.skills.get(n)?.1.iter().filter_map(left).max().map(|l| l as f64 / 1000.0)
    }

    pub fn hear(&mut self, h: &Heard, said: &str, c: &mut Cx) {
        if h.place == "The Mist" {
            if let Some((name, n)) = drop(said) {
                c.hauls.add(Kind::Ghosts, &name, n, h.now);
            } else if said.starts_with("The ghost's death materialized 1,000,000 coins") {
                c.hauls.add(Kind::Ghosts, "Coins", 1_000_000, h.now);
            }
        }
        if self.hunted.as_ref().is_some_and(|k| h.now - k.1 < 3000) && let Some((name, n)) = drop(said) {
            c.hauls.add(Kind::Mobs, &name, n, h.now);
        }
        if h.area == DEN {
            if said.contains("placed an Arachne's Calling! Something is awakening! (4/4)") {
                self.arachne = Some((h.now + 19_000, true));
            } else if said.contains("placed an Arachne Crystal! Something is awakening!") {
                // The small one comes after 21 seconds, the great one after 37.
                self.arachne = Some((h.now + 37_000, false));
            } else if said.starts_with("[BOSS] Arachne:") {
                self.arachne = None;
            }
        }
        if h.area != END {
            return;
        }
        let d = &mut self.dragon;
        if said.contains("placed a Summoning Eye!") {
            if d.ended > 0 {
                *d = Dragon::default();
            }
            d.placed = eyes(said).unwrap_or(d.placed + 1);
            if said.contains("You placed") {
                d.own += 1;
                c.hauls.spend(Kind::Dragon, "Summoning Eye", h.now);
            }
        } else if said.starts_with("You recovered a Summoning Eye") {
            d.own = d.own.saturating_sub(1);
            d.placed = d.placed.saturating_sub(1);
            c.hauls.add(Kind::Dragon, "-Summoning Eye", -1, h.now);
        } else if let Some(kind) = said.split_once("The ").and_then(|l| l.1.split_once(" Dragon has spawned!")) {
            d.kind = kind.0.to_owned();
            c.alert("pop_dragon", &format!("{} Dragon", kind.0), h.say("hql.end.dragon"));
        } else if said.ends_with(" DRAGON DOWN!") {
            d.ended = h.now;
            if d.damage > 0.0 {
                c.hauls.add(Kind::Dragon, RUNS, 1, h.now);
            }
        } else if let Some(rest) = said.strip_prefix("1st Damager - ").filter(|_| d.ended > 0) {
            d.first = rest.rsplit_once(" - ").and_then(|r| number(r.1)).unwrap_or(d.first);
        } else if let Some(rest) = said.strip_prefix("Your Damage: ").filter(|_| d.ended > 0 && h.now - d.ended < 5000) {
            d.damage = rest.split_whitespace().next().and_then(number).unwrap_or(d.damage);
            d.place = rest.rsplit_once('#').and_then(|p| p.1.trim_end_matches(')').parse().ok()).unwrap_or(d.place);
            if h.on("end_weight") {
                let whole = weight(d.own, d.place.max(1), d.damage, d.first);
                c.tells.push(format!("§e{}§7: §b{}", h.say("hql.end.weight"), long(whole)));
            }
            (d.placed, d.own) = (0, 0);
            d.kind.clear();
        } else if said == "The ground begins to shake as an End Stone Protector rises from below!" || said == "The ground begins to shake as an Endstone Protector rises from below!" {
            self.protector.2 = h.now;
            c.alert("pop_protector", "Endstone Protector", h.say("hql.end.rises"));
        } else if said.starts_with("BEWARE - An End") {
            self.protector = (0, 0, h.now.saturating_sub(RISES));
        } else if said == "A special Zealot has spawned nearby!" {
            c.book.put("eyeless", 0);
            c.book.put("eyes", c.book.num("eyes") + 1.0);
            c.alert("pop_zealot", "Special Zealot", h.say("hql.end.special"));
        } else if let Some(rest) = said.strip_prefix("ENDER NODE! You found ") {
            let rest = rest.trim_end_matches('!').trim();
            let (n, name) = rest.split_once("x ").and_then(|(n, name)| Some((n.parse().ok()?, name))).unwrap_or((1, rest));
            c.hauls.add(Kind::Nodes, RUNS, 1, h.now);
            c.hauls.add(Kind::Nodes, &crate::haul::bare(name), n, h.now);
        }
    }
    /// Portals and sparks come out of the sides of a node, a quarter of a block from each.
    pub fn puff(&mut self, h: &Heard, puff: &diana::Puff) {
        if h.area != END || puff.kind != zones::PORTAL && puff.kind != zones::WITCH {
            return;
        }
        let mut at = puff.at;
        for axis in [1, 0, 2] {
            let part = puff.at[axis].rem_euclid(1.0);
            let by = if (part - 0.25).abs() < 0.001 { -1.0 } else if (part - 0.75).abs() < 0.001 { 1.0 } else { continue };
            at[axis] += by;
            let node = self.nodes.entry(at.map(|n| n.floor() as i32)).or_default();
            if h.now - node.since > 6000 {
                *node = Node::default();
            }
            node.sides |= 1 << (axis * 2 + usize::from(by > 0.0));
            node.many += 1;
            node.since = h.now;
            // From one side alone it may be an enderman's.
            if node.many >= 10 && (node.sides.count_ones() > 1 || node.many >= 24) {
                node.sure = h.now;
            }
            return;
        }
    }
}
