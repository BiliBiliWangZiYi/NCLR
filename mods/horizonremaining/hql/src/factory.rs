//! The Chocolate Factory: what to raise next, how long until it is full, the Time Tower, the
//! rabbits that stray, those that are missing, what the shop is worth, the Hitman; and the places
//! of the eggs of Hoppity's Hunt in the lobbies.

use crate::data::{brief, long, plain, time};
use crate::plots::{number, seconds};
use crate::zones::{self, Book, Cx, Heard, Mark, Menu, Sheet, Sight, middle};
use crate::{DATA, diana, haul, years};
use std::collections::HashMap;

type Block = [i32; 3];
type Point = [f64; 3];
/// The employees, and the chocolate a second one more level brings.
const EMPLOYEES: [&str; 7] = ["Rabbit Bro", "Rabbit Cousin", "Rabbit Sis", "Rabbit Daddy", "Rabbit Granny", "Rabbit Uncle", "Rabbit Dog"];
/// A charge of the Time Tower lasts an hour and takes eight to come back.
const CHARGE: u64 = 8 * 3600;
const RARITIES: [(char, &str); 7] = [('f', "Common"), ('a', "Uncommon"), ('9', "Rare"), ('5', "Epic"), ('6', "Legendary"), ('d', "Mythic"), ('b', "Divine")];
/// How long the block shows after the factory was open, in seconds.
const LASTS: u64 = 600;
const PINK: u32 = 0xFF_55FF;
/// How far an egg is looked for, and how near one that is no more there is forgotten.
const SEEN: f64 = 128.0;
const GONE: f64 = 16.0;

/// An egg of the hunt that was seen.
#[derive(Clone, Debug, PartialEq)]
pub struct Egg {
    pub at: Block,
    /// Which of the three looks it has.
    pub look: usize,
    /// When it was last seen.
    pub unix: u64,
}
/// The eggs that are there, on the island the player is on.
#[derive(Default)]
pub struct Eggs {
    pub there: Vec<Egg>,
    /// Those the player has taken: they still show.
    taken: Vec<Egg>,
}
impl Eggs {
    /// `seen`: those that show now. The others are kept until the player comes near, or new ones came.
    pub fn look(&mut self, seen: Vec<Egg>, feet: Point, unix: u64) {
        let old = |e: &Egg| years::egg_came(e.look, unix) > e.unix;
        self.taken.retain(|e| !old(e));
        self.there.retain(|e| !old(e) && diana::far(middle(e.at), feet) > GONE && !seen.iter().any(|s| s.at == e.at));
        self.there.extend(seen.into_iter().filter(|s| !self.taken.iter().any(|t| (t.at, t.look) == (s.at, s.look))));
    }
    /// The player took the one of that look beside them, or had already.
    pub fn take(&mut self, look: usize, feet: Point, unix: u64) {
        let near = |e: &Egg| diana::far(middle(e.at), feet);
        let one = self.there.iter().enumerate().filter(|(_, e)| e.look == look && near(e) < 10.0).min_by(|a, b| near(a.1).total_cmp(&near(b.1))).map(|e| e.0);
        if let Some(n) = one {
            let egg = self.there.remove(n);
            self.taken.push(Egg { unix, ..egg });
        }
    }
}

/// Something the factory can be given.
#[derive(Clone, Debug, PartialEq)]
pub struct Raise {
    pub slot: usize,
    pub name: String,
    pub cost: f64,
    /// The chocolate a second it adds, on average.
    pub gain: f64,
}
/// What the factory's menu says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Works {
    pub has: f64,
    pub rate: f64,
    pub times: f64,
    pub most: f64,
    pub this: f64,
    /// The chocolate the next prestige takes; 0 at the last.
    pub next: f64,
    pub tower: f64,
    pub charges: Option<(u32, u32)>,
    /// Seconds until the next charge, and until the tower stops.
    pub charge: Option<u64>,
    pub burns: Option<u64>,
    pub barn: Option<(u32, u32)>,
    /// The Hitman: eggs to take, slots bought, seconds until one is ready and until all are.
    pub eggs: Option<u32>,
    pub slots: Option<u32>,
    pub ready: Option<u64>,
    pub all: Option<u64>,
    pub raises: Vec<Raise>,
}
/// What something costs in chocolate: the lines under "Cost".
pub fn cost(lines: &[String]) -> Option<f64> {
    let at = lines.iter().position(|l| l.trim() == "Cost")?;
    lines[at + 1..].iter().take_while(|l| !l.trim().is_empty()).find_map(|l| number(l.trim().strip_suffix(" Chocolate")?))
}
fn pair(text: &str) -> Option<(u32, u32)> {
    let (a, b) = text.split_once('/')?;
    let number = |t: &str| t.split_whitespace().next()?.replace(',', "").parse().ok();
    Some((number(a)?, number(b)?))
}
fn tier(name: &str, of: &str) -> Option<f64> {
    let rest = name.trim().strip_prefix(of)?.trim();
    Some(if rest.is_empty() { 0.0 } else { crate::essence::unroman(rest)? as f64 })
}
/// Reads the menu, slot by slot.
pub fn read(items: &[Vec<String>]) -> Option<Works> {
    let mut w = Works { times: 1.0, ..Works::default() };
    let mut raises = Vec::new();
    let mut seen = false;
    for (slot, lines) in items.iter().enumerate() {
        let Some(name) = lines.first().map(|n| n.trim()) else { continue };
        let after = |start: &str| lines.iter().find_map(|l| l.trim().strip_prefix(start)).map(str::trim);
        if let Some(n) = name.strip_suffix(" Chocolate").and_then(number)
            && let Some(rate) = lines.iter().find_map(|l| number(l.trim().strip_suffix(" per second")?))
        {
            (w.has, w.rate, seen) = (n, rate, true);
        } else if name.starts_with("Chocolate Factory ") {
            w.this = after("Chocolate this Prestige:").and_then(number).unwrap_or(0.0);
            w.most = after("Max Chocolate:").and_then(number).unwrap_or(0.0);
            w.next = after("Requires ").and_then(|l| number(l.split(' ').next()?)).unwrap_or(0.0);
        } else if name.starts_with("Time Tower") {
            w.tower = tier(name, "Time Tower").unwrap_or(0.0);
            w.charges = after("Charges:").and_then(pair);
            w.charge = after("Next Charge:").and_then(seconds);
            w.burns = after("Status: ACTIVE").and_then(seconds);
        } else if name == "Rabbit Hitman" {
            w.eggs = after("Available eggs:").and_then(|n| n.parse().ok());
            w.slots = after("Purchased slots:").and_then(pair).map(|p| p.0);
            w.ready = after("Slot cooldown:").and_then(seconds);
            w.all = after("All slots in:").and_then(seconds);
        }
        if let Some(times) = after("Total Multiplier:").and_then(|n| number(n.trim_end_matches('x'))) {
            w.times = times;
        }
        if let Some(barn) = after("Your Barn:").and_then(pair) {
            w.barn = Some(barn);
        }
        if let Some(cost) = cost(lines) {
            raises.push((slot, name.to_owned(), cost));
        }
    }
    if !seen {
        return None;
    }
    let raw = w.rate / w.times.max(0.01);
    for (slot, name, cost) in raises {
        let gain = if let Some(n) = EMPLOYEES.iter().position(|e| name.starts_with(e)) {
            (n + 1) as f64 * (w.times - if w.burns.is_some() { w.tower * 0.1 } else { 0.0 } + w.tower * 0.1 / 8.0)
        } else if name.starts_with("Coach Jackrabbit") {
            raw * 0.01
        } else if name.starts_with("Time Tower") {
            raw * 0.1 / 8.0
        } else {
            continue;
        };
        let name = name.split(" - ").next().unwrap_or("").to_owned();
        w.raises.push(Raise { slot, name, cost, gain });
    }
    // What pays itself back the soonest comes first.
    w.raises.sort_by(|a, b| (a.cost / a.gain).total_cmp(&(b.cost / b.gain)));
    Some(w)
}
/// How many charges the tower has by now, and the seconds until the next.
pub fn charged(had: u32, most: u32, next: u64, unix: u64) -> (u32, Option<u64>) {
    if had >= most || next == 0 {
        return (had.min(most), None);
    }
    let came = if unix >= next { 1 + (unix - next) / CHARGE } else { 0 };
    let has = (u64::from(had) + came).min(u64::from(most)) as u32;
    (has, (has < most).then(|| next + came * CHARGE - unix))
}
/// A stray that was caught, from the coloured line that says so: its rarity, whether it is golden,
/// and the chocolate it gave.
pub fn stray(line: &str) -> Option<(usize, bool, f64)> {
    let said = plain(line);
    let said = said.trim();
    said.strip_prefix("You caught a stray ")?;
    let golden = said.contains("Golden Rabbit") || said.contains("El Dorado");
    // The colour right before the name.
    let at = line.find("a stray ")? + "a stray ".len();
    let colour = line[at..].split('§').skip(1).filter_map(|p| p.chars().next()).find(|c| !"lkmnor".contains(*c));
    let rank = if golden { 4 } else { colour.and_then(|c| RARITIES.iter().position(|r| r.0 == c)).unwrap_or(0) };
    let gave = said.split_once('+').and_then(|(_, rest)| number(rest.split(' ').next()?)).or_else(|| {
        let before = said.split(" Chocolate").next()?;
        number(before.rsplit(' ').next()?)
    });
    Some((rank, golden, gave.unwrap_or(0.0)))
}
/// Why a rabbit of the collection is missing: the colour of its frame and the key of the reason.
/// `None` when it was found, or when this is no rabbit.
pub fn missing(lines: &[String]) -> Option<(u32, &'static str)> {
    let has = |what: &str| lines.iter().any(|l| l.contains(what));
    if !has("You have not found this rabbit yet!") && !has("You cannot find this rabbit until you") {
        return None;
    }
    Some(if has("Factory Milestones") {
        (0xFF_FF55, "hql.choc.milestone")
    } else if has("Shop Milestones") {
        (0xFF_AA00, "hql.choc.shopped")
    } else if has("finding a Golden Stray") {
        (0x00_AAAA, "hql.choc.golden")
    } else if has("✖ Requirement") {
        (0xFF_5555, "hql.choc.locked")
    } else if has("Resident") || has("Current Hotspot") {
        (0x55_FFFF, "hql.choc.resident")
    } else {
        (0x55_FF55, "hql.choc.any")
    })
}
/// What an offer of the Chocolate Shop brings for a million chocolate.
pub fn per_million(worth: f64, other: f64, chocolate: f64) -> f64 {
    (worth - other) / chocolate.max(1.0) * 1e6
}

#[derive(Default)]
pub struct Factory {
    /// The strays seen caught, slot by slot, so that each counts once.
    caught: HashMap<usize, String>,
    /// The strays to click, seen already.
    strays: Vec<usize>,
    ticked: u64,
    waits: usize,
    eggs: Eggs,
}
/// The chocolate there is by now.
fn now(b: &Book, unix: u64) -> f64 {
    let since = unix.saturating_sub(b.num("choc.at") as u64) as f64;
    let most = b.num("choc.most");
    let has = b.num("choc.has") + b.num("choc.rate") * since;
    if most > 0.0 { has.min(most) } else { has }
}
fn tower(b: &Book, unix: u64) -> Option<(u32, u32, Option<u64>)> {
    let most = b.num("tower.most") as u32;
    let (has, next) = charged(b.num("tower.has") as u32, most, b.num("tower.next") as u64, unix);
    (most > 0).then_some((has, most, next))
}
/// What is told of the factory, by what was read of it.
pub fn lines(b: &Book, unix: u64, say: &dyn Fn(&str) -> String) -> Vec<String> {
    let rate = b.num("choc.rate");
    if rate <= 0.0 {
        return Vec::new();
    }
    let has = now(b, unix);
    let until = |goal: f64| if goal <= has { format!("§a{}", say("hql.choc.now")) } else { format!("§b{}", time(((goal - has) / rate).ceil())) };
    let mut out = vec![format!("§6§lChocolate Factory"), format!("§e{}§7: §6{} §8(+{}/s)", say("hql.choc.has"), brief(has), brief(rate))];
    if b.num("choc.most") > 0.0 {
        out.push(format!("§e{}§7: {}", say("hql.choc.full"), until(b.num("choc.most"))));
    }
    let (this, next) = (b.num("choc.this") + rate * unix.saturating_sub(b.num("choc.at") as u64) as f64, b.num("choc.next"));
    if next > 0.0 {
        let left = if this >= next { format!("§a{}", say("hql.choc.now")) } else { format!("§b{}", time(((next - this) / rate).ceil())) };
        out.push(format!("§e{}§7: {left}", say("hql.choc.prestige")));
    }
    if !b.text("choc.best").is_empty() {
        out.push(format!("§e{}§7: §f{} {}", say("hql.choc.best"), b.text("choc.best"), until(b.num("choc.costs"))));
    }
    if let Some((has, most, next)) = tower(b, unix) {
        let burns = (b.num("tower.ends") as u64).checked_sub(unix).filter(|n| *n > 0);
        let rest = match (burns, next) {
            (Some(left), _) => format!(" §a{} {}", say("hql.choc.burns"), time(left as f64)),
            (None, Some(left)) => format!(" §8+1 {}", time(left as f64)),
            _ => String::new(),
        };
        out.push(format!("§dTime Tower§7: §{}{has}§7/{most}{rest}", if has == most { 'c' } else { 'a' }));
    }
    if b.num("hitman.slots") > 0.0 {
        let all = (b.num("hitman.all") as u64).checked_sub(unix).filter(|n| *n > 0);
        let one = (b.num("hitman.one") as u64).checked_sub(unix).filter(|n| *n > 0);
        let slots = match (one, all) {
            (Some(one), Some(all)) => format!("§b{} §7({} §b{}§7)", time(one as f64), say("hql.choc.all"), time(all as f64)),
            (Some(left), None) | (None, Some(left)) => format!("§b{}", time(left as f64)),
            _ => format!("§a{}", say("hql.choc.ready")),
        };
        out.push(format!("§cHitman§7: §f{} {}§7, {slots}", b.num("hitman.eggs"), say("hql.choc.eggs")));
    }
    out
}

impl Factory {
    pub fn leave(&mut self) {
        self.caught.clear();
        self.strays.clear();
        self.eggs = Eggs::default();
        self.ticked = 0;
    }
    pub fn follow(&mut self, s: &Sight, c: &mut Cx) {
        let hunt = years::hunt(s.unix).is_some();
        if hunt || s.unix < c.book.num("choc.seen") as u64 + LASTS {
            c.texts[zones::CHOCO] = lines(&c.book, s.unix, &|k| s.say(k));
            c.texts[zones::STRAYS] = strays(&c.book, &|k| s.say(k));
        }
        if s.unix != self.ticked {
            self.ticked = s.unix;
            self.waits = if hunt { years::waiting(s.unix) } else { 0 };
            self.remind(s, c);
            if self.waits > 0 && s.on("egg_beacons") {
                let spots = years::spots(&s.area);
                let seen = s.stands(SEEN).iter().filter_map(|t| {
                    let look = years::egg_look(&s.skin(t, false)?)?;
                    Some(Egg { at: years::egg_block(t.at, &spots), look, unix: s.unix })
                }).collect();
                self.eggs.look(seen, s.feet, s.unix);
            }
        }
        if self.waits > 0 && s.on("egg_beacons") {
            let looks = years::egg_looks(s.unix);
            let mut beam = |at: Point| c.wires.push(([at[0], at[1] + 0.5, at[2]], [at[0], at[1] + 120.0, at[2]], PINK));
            for egg in self.eggs.there.iter().filter(|e| looks[e.look] && s.sees(middle(e.at))) {
                beam(middle(egg.at));
                c.marks.push(Mark::block(egg.at, PINK).told("§dEgg"));
            }
            // The one the Egglocator points to, too far to be seen yet: it has its own box.
            if let Some(at) = years::egg_pointed(s.now).filter(|at| !self.eggs.there.iter().any(|e| diana::far(middle(e.at), *at) < 6.0)) {
                beam(at);
            }
        }
    }
    fn remind(&mut self, s: &Sight, c: &mut Cx) {
        if let Some((has, most, _)) = tower(&c.book, s.unix) {
            let told = c.book.num("tower.told") as u32;
            if has != told {
                c.book.put("tower.told", has);
            }
            let ends = c.book.num("tower.ends") as u64;
            if ends > 0 && s.unix >= ends {
                c.book.put("tower.ends", 0);
                if has > 0 {
                    c.alert("pop_tower", "Time Tower", format!("{} ({has}/{most})", s.say("hql.choc.ended")));
                }
            } else if has > told {
                c.alert("pop_tower", "Time Tower", format!("{} ({has}/{most})", s.say(if has == most { "hql.choc.brim" } else { "hql.choc.charge" })));
            }
        }
        let b = &c.book;
        let full = b.num("choc.most") > 0.0 && now(b, s.unix) >= b.num("choc.most");
        if full != (b.num("choc.brim") > 0.0) {
            c.book.put("choc.brim", u8::from(full));
            if full {
                c.alert("pop_choc", "Chocolate Factory", s.say("hql.choc.filled"));
            }
        }
    }
    pub fn hear(&mut self, h: &Heard, said: &str, c: &mut Cx) {
        if (said.contains("You found a Chocolate") || said.contains("already collected")) && let Some(meal) = years::meal(said) {
            self.eggs.take(meal % 3, h.feet, h.unix);
            self.ticked = 0;
        } else if let Some(name) = said.strip_prefix("HOPPITY'S HUNT You found ") {
            let name = name.trim_end_matches('!').rsplit_once(" (").map_or(name, |n| n.0);
            c.book.tick("rabbits", name.trim(), false);
        }
    }
    pub fn menu(&mut self, m: &Menu, c: &mut Cx, sheet: &mut Sheet) {
        match m.title {
            "Chocolate Factory" => self.works(m, c, sheet),
            "Chocolate Shop" if m.on("choc_shop") => shop(m, sheet),
            title if title.ends_with("Hoppity's Collection") => collection(m, c, sheet),
            _ => {}
        }
    }
    fn works(&mut self, m: &Menu, c: &mut Cx, sheet: &mut Sheet) {
        self.catch(m, c, sheet);
        let Some(w) = read(&m.items) else { return };
        let b = &mut c.book;
        for (key, n) in [("has", w.has), ("rate", w.rate), ("most", w.most), ("this", w.this), ("next", w.next)] {
            b.put(&format!("choc.{key}"), n);
        }
        b.put("choc.at", m.unix);
        b.put("choc.seen", m.unix);
        let (has, most) = w.charges.unwrap_or_default();
        b.put("tower.has", has);
        b.put("tower.told", has);
        b.put("tower.most", most);
        b.put("tower.next", w.charge.map_or(0, |n| m.unix + n));
        b.put("tower.ends", w.burns.map_or(0, |n| m.unix + n));
        b.put("hitman.slots", w.slots.unwrap_or(0));
        b.put("hitman.eggs", w.eggs.unwrap_or(0));
        b.put("hitman.one", w.ready.map_or(0, |n| m.unix + n));
        b.put("hitman.all", w.all.map_or(0, |n| m.unix + n));
        if let Some(best) = w.raises.first() {
            b.put("choc.best", &best.name);
            b.put("choc.costs", best.cost);
        } else {
            b.drop("choc.best");
        }
        if !m.on("choc_best") {
            return;
        }
        if let Some(can) = w.raises.iter().find(|r| r.cost <= w.has) {
            sheet.frames.push((can.slot, 0x55_FF55));
        }
        if let Some(best) = w.raises.first().filter(|r| r.cost > w.has) {
            sheet.frames.push((best.slot, 0xFF_AA00));
        }
        let mut lines: Vec<_> = w.raises.iter().map(|r| {
            let left = if r.cost <= w.has { "§a✔".to_owned() } else { format!("§b{}", time(((r.cost - w.has) / w.rate.max(0.01)).ceil())) };
            (r.name.clone(), format!("§7{} {left}", time((r.cost / r.gain).ceil())))
        }).collect();
        if let Some((rabbits, most)) = w.barn {
            lines.push((m.say("hql.choc.barn"), format!("§{}{rabbits}§7/{most}", if rabbits + 5 >= most { 'c' } else { 'a' })));
        }
        sheet.panel = Some((m.say("hql.choc.pays"), lines));
    }
    /// The strays to click, and those that were.
    fn catch(&mut self, m: &Menu, c: &mut Cx, sheet: &mut Sheet) {
        let mut here = Vec::new();
        for (slot, lines) in m.items.iter().enumerate().take(27).filter(|i| !i.1.is_empty()) {
            let name = lines[0].trim();
            let golden = name.starts_with("Golden Rabbit - ") || name == "Golden Rabbit";
            if name == "CLICK ME!" || golden {
                here.push(slot);
                if m.on("stray_marks") {
                    sheet.frames.push((slot, if golden { 0xFF_AA00 } else { 0xFF_5555 }));
                    sheet.words.push((slot, if golden { "§6§l!!".into() } else { "§c§l!".into() }));
                }
                if !self.strays.contains(&slot) {
                    c.alert("pop_stray", &m.say("hql.choc.stray"), if golden { "Golden Rabbit".into() } else { m.say("hql.choc.click") });
                }
                continue;
            }
            // The description comes in pieces: put together, it says who was caught.
            let whole = m.coloured[slot][1..].join(" ");
            let Some(at) = whole.find("You caught a stray ") else {
                self.caught.remove(&slot);
                continue;
            };
            if self.caught.get(&slot) == Some(&whole) {
                continue;
            }
            if let Some((rank, golden, gave)) = stray(&whole[at..]) {
                let b = &mut c.book;
                let key = if golden { "stray.golden".to_owned() } else { format!("stray.{rank}") };
                b.put(&key, b.num(&key) + 1.0);
                b.put("stray.gave", b.num("stray.gave") + gave);
            }
            self.caught.insert(slot, whole);
        }
        self.strays = here;
    }
}
/// The strays caught so far.
fn strays(b: &Book, say: &dyn Fn(&str) -> String) -> Vec<String> {
    let mut out = Vec::new();
    let golden = b.num("stray.golden");
    out.extend((golden > 0.0).then(|| format!("§6Golden§7: §f{}", long(golden))));
    out.extend(RARITIES.iter().enumerate().rev().filter_map(|(n, (colour, name))| {
        let many = b.num(&format!("stray.{n}"));
        (many > 0.0).then(|| format!("§{colour}{name}§7: §f{}", long(many)))
    }));
    if !out.is_empty() {
        out.insert(0, format!("§6§l{}", say("hql.choc.strays")));
        out.push(format!("§6+{} Chocolate", brief(b.num("stray.gave"))));
    }
    out
}
/// What the offers of the shop bring for the chocolate they take.
fn shop(m: &Menu, sheet: &mut Sheet) {
    let mut all = Vec::new();
    for (slot, lines) in m.filled().filter(|i| i.0 < 54) {
        let Some(takes) = cost(lines) else { continue };
        let Some((name, many)) = crate::crimson::loot(lines) else { continue };
        let at = lines.iter().position(|l| l.trim() == "Cost").unwrap_or(0);
        let other: f64 = lines[at + 1..].iter().map(|l| l.trim()).take_while(|l| !l.is_empty()).filter(|l| !l.ends_with(" Chocolate")).map(|line| {
            if let Some(coins) = line.strip_suffix(" Coins").and_then(number) {
                return coins;
            }
            let (name, n) = line.rsplit_once(" x").and_then(|(name, n)| Some((name, number(n)?))).unwrap_or((line, 1.0));
            haul::price(&DATA, &m.ui.prices, name) * n
        }).sum();
        let worth = haul::price(&DATA, &m.ui.prices, &name) * many;
        if worth > 0.0 {
            all.push((slot, name, per_million(worth, other, takes)));
        }
    }
    all.sort_by(|a, b| b.2.total_cmp(&a.2));
    if let Some(best) = all.first().filter(|a| a.2 > 0.0) {
        sheet.frames.push((best.0, 0x55_FF55));
    }
    if !all.is_empty() {
        let lines = all.into_iter().take(16).map(|(_, name, n)| (name, format!("§{}{}", if n < 0.0 { "c-" } else { "6" }, brief(n.abs())))).collect();
        sheet.panel = Some((m.say("hql.choc.million"), lines));
    }
}
/// The rabbits of the page that are missing, and why.
fn collection(m: &Menu, c: &mut Cx, sheet: &mut Sheet) {
    let mut lines = Vec::new();
    for (slot, item) in m.filled().filter(|i| i.0 < 54) {
        let name = item[0].trim();
        if let Some((rgb, why)) = missing(item) {
            c.book.tick("rabbits", name, true);
            if m.on("rabbit_marks") {
                sheet.frames.push((slot, rgb));
                lines.push((name.to_owned(), format!("§7{}", m.say(why))));
            }
        } else if item.iter().any(|l| l.contains("Duplicates Found") || l.contains("You have found this rabbit")) {
            c.book.tick("rabbits", name, false);
        }
    }
    if m.on("rabbit_marks") {
        let known = c.book.text("rabbits").split('|').filter(|n| !n.is_empty()).count();
        lines.push((m.say("hql.choc.missing"), format!("§c{known}")));
        sheet.panel = Some((m.say("hql.choc.rabbits"), lines));
    }
}
