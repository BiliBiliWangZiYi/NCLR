//! The Crimson Isle and Kuudra: the quests of the day, the minibosses, Ashfang, the Vanquishers,
//! the Matriarch, the volcano, the Dojo, and in the Hollow the supplies, the phases and the chests.
//!
//! What is said there and where things stand are facts gathered by the SkyHanni and Skyblocker
//! projects in their open repositories.

use crate::data::{brief, long, plain, time};
use crate::plots::number;
use crate::zones::{self, Block, Cx, Heard, Mark, Menu, Point, Sheet, Sight, middle};
use crate::{DATA, diana, haul};
use std::collections::HashMap;

pub const ISLE: &str = "Crimson Isle";
pub const HOLLOW: &str = "Kuudra";
/// The minibosses: the name, where they stand, and the box of their ground.
pub const BOSSES: [(&str, Block, [Block; 2]); 5] = [
    ("Bladesoul", [-294, 82, -517], [[-330, 80, -545], [-257, 107, -486]]),
    ("Mage Outlaw", [-180, 106, -859], [[-200, 98, -878], [-162, 116, -843]]),
    ("Barbarian Duke X", [-535, 118, -902], [[-550, 101, -918], [-522, 131, -890]]),
    ("Ashfang", [-484, 136, -1015], [[-507, 131, -1035], [-462, 155, -955]]),
    ("Magma Boss", [-368, 63, -804], [[-442, 59, -851], [-318, 90, -751]]),
];
/// How long one takes to come back, and when its beacon goes, in milliseconds.
const BACK: u64 = 120_000;
const SOON: u64 = 60_000;
const TESTS: [&str; 7] = ["Mastery", "Tenacity", "Stamina", "Swiftness", "Discipline", "Control", "Force"];
const DOJO: Block = [-235, 109, -597];
const GATE: Block = [-372, 114, -1034];
/// The trophy fish asked for that bite in one place only.
const WATERS: [(&str, Block); 4] = [("Volcanic Stonefish", [-366, 120, -780]), ("Steaming-Hot Flounder", [-366, 120, -780]), ("Flyfish", [-366, 120, -780]), ("Moldfin", [-248, 73, -733])];
/// The belts of the Dojo, and the points they take.
pub const BELTS: [(&str, u32); 6] = [("White", 0), ("Yellow", 1000), ("Green", 2000), ("Blue", 4000), ("Brown", 6000), ("Black", 7000)];
const PEARL: &str = "2dbd4e5d3d9c05a036fb62e6e70faf9e6f98d294f9d006781c144c9f15b87715";
const SOUL: &str = "8287b397daf9516a0bd76f5f1b7bf979515df3d5d833e0635fa68b37ee082212";
const ORB: &str = "6de3564d5f2056a7e17e96419218b4213848a2f4d2b5fe035b7460c986e6f48c";
/// Ashfang calls all of his back so often, in milliseconds.
const RECALL: u64 = 46_100;
/// What Elle says when a part of the fight begins, and what to tell of it.
const PHASES: [(&str, Phase, &str); 4] = [
    ("ARGH! All of the supplies fell into the lava!", Phase::Supplies, "hql.kuudra.supplies"),
    ("Phew! The Ballista is finally ready!", Phase::Fight, "hql.kuudra.fight"),
    ("POW! SURELY THAT'S IT!", Phase::None, "hql.kuudra.over"),
    ("What just happened!? Is this Kuudra's real lair?", Phase::Lair, "hql.kuudra.lair"),
];
const SAFE: [Block; 3] = [[-141, 77, -91], [-141, 76, -90], [-90, 77, -128]];
const PEARLS: [Block; 18] = [
    [-43, 120, -149], [-97, 157, -112], [-70, 79, -134], [-110, 155, -106], [-105, 157, -100], [-106, 165, -101], [-134, 77, -138], [-113, 77, -68], [-67, 77, -122],
    [-85, 78, -128], [-95, 161, -105], [-26, 126, -111], [-103, 160, -109], [-65, 76, -87], [-140, 78, -90], [-130, 79, -113], [-45, 135, -138], [-35, 138, -124],
];
/// Kuudra's keys, and what they cost in the shops until one is seen there.
const KEYS: [(&str, f64); 5] = [("KUUDRA_TIER_KEY", 200_000.0), ("KUUDRA_HOT_TIER_KEY", 400_000.0), ("KUUDRA_BURNING_TIER_KEY", 750_000.0), ("KUUDRA_FIERY_TIER_KEY", 1_500_000.0), ("KUUDRA_INFERNAL_TIER_KEY", 3_000_000.0)];
/// The ground one should not stand on, by its colour.
const HOT: [(&str, char); 6] = [("green_terracotta", '2'), ("lime_terracotta", 'a'), ("yellow_terracotta", 'e'), ("orange_terracotta", '6'), ("pink_terracotta", 'd'), ("red_terracotta", 'c')];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    None,
    Supplies,
    Fight,
    Lair,
}
/// A quest of the player list: "✖ Gusher x3": whether it is done, the name, how many.
pub fn quest(line: &str) -> Option<(bool, String, u32)> {
    let line = line.trim();
    let (done, rest) = line.strip_prefix('✔').map(|r| (true, r)).or_else(|| line.strip_prefix('✖').map(|r| (false, r)))?;
    let rest = rest.trim();
    let many = rest.rsplit_once(" x").and_then(|(name, n)| Some((name, n.parse().ok()?)));
    let (name, n) = many.unwrap_or((rest, 1));
    (!name.is_empty()).then(|| (done, name.to_owned(), n))
}
/// Where a quest is done, if there is one place for it.
pub fn place(quest: &str) -> Option<Block> {
    let boss = BOSSES.iter().find(|b| quest == b.0).map(|b| b.1);
    let fish = || WATERS.iter().find(|w| quest == w.0).map(|w| w.1);
    let test = || TESTS.iter().any(|t| quest.contains(&format!("{t} Rank")) || quest.contains(&format!("Test of {t}"))).then_some(DOJO);
    boss.or_else(fish).or_else(test).or_else(|| quest.contains("Kuudra").then_some(GATE))
}
/// The belt for so many points, and the next one with what is missing.
pub fn belt(points: u32) -> (&'static str, Option<(&'static str, u32)>) {
    let now = BELTS.iter().rposition(|b| points >= b.1).unwrap_or(0);
    (BELTS[now].0, BELTS.get(now + 1).map(|b| (b.0, b.1 - points)))
}
/// The day of the quests: they change at midnight in New York.
fn day(unix: u64) -> u64 {
    unix.saturating_sub(5 * 3600) / 86_400
}
/// What a chest gives, line by line: the name of the item and how many.
pub fn loot(lines: &[String]) -> Option<(String, f64)> {
    let first = lines.first()?.trim();
    let name = if first == "Enchanted Book" { format!("Enchanted Book ({})", lines.get(1)?.trim()) } else { first.to_owned() };
    let (name, n) = name.rsplit_once(" x").and_then(|(name, n)| Some((name.to_owned(), number(n)?))).unwrap_or((name, 1.0));
    Some((name, n))
}

/// A test of the Dojo that is on.
#[derive(Default)]
struct Trial {
    in_arena: bool,
    test: Option<usize>,
    /// The blocks lit up, in their order, and when each goes.
    lit: Vec<(Block, u64)>,
    /// Those that came: when they go, where they came from.
    came: HashMap<u32, (u64, Point)>,
    /// Where the skeleton to look at was, look after look.
    trail: Vec<(u64, Point)>,
    base: Option<Block>,
    walls: HashMap<(bool, i32), u64>,
    looked: u64,
    holes: Vec<(Block, u32)>,
}
#[derive(Default)]
pub struct Crimson {
    /// When each miniboss may be back.
    back: [u64; 5],
    waves: u64,
    frozen: u64,
    vanquished: Option<(Point, u64)>,
    trial: Trial,
    pub phase: Phase,
    volcano: String,
    sponge: (Block, Option<Block>),
}
impl Crimson {
    pub fn leave(&mut self) {
        *self = Self::default();
    }
    /// Whether the player should be looked after at each tick.
    pub fn quick(&self) -> bool {
        self.trial.test.is_some()
    }
    pub fn follow(&mut self, s: &Sight, c: &mut Cx) {
        if s.area == HOLLOW || s.place.starts_with("Kuudra's Hollow") {
            return self.hollow(s, c);
        }
        if s.area != ISLE {
            return;
        }
        if self.trial.test.is_some() {
            return self.dojo(s, c);
        }
        self.quests(s, c);
        self.bosses(s, c);
        self.sights(s, c);
    }
    fn quests(&mut self, s: &Sight, c: &mut Cx) {
        let quests: Vec<_> = s.tab.iter().filter_map(|l| quest(&plain(l))).collect();
        let day = day(s.unix);
        if c.book.num("isleday") as u64 != day {
            c.book.put("isleday", day);
            c.book.drop("isledone");
        }
        let mut lines = Vec::new();
        if !quests.is_empty() {
            let done = quests.iter().filter(|q| q.0).count();
            lines.push(format!("§c§l{} §7({done}/{})", s.say("hql.isle.quests"), quests.len()));
            for (done, name, n) in &quests {
                let have = if *done || *n < 2 { String::new() } else { format!("§7{}/", s.count(name).min(*n)) };
                lines.push(if *done { format!("§a✔ §7{name}") } else { format!("§c✖ §f{name}{}", if *n > 1 { format!(" {have}§7{n}") } else { String::new() }) });
                if !done && s.on("isle_marks") && let Some(at) = place(name) && s.far(middle(at)) > 6.0 {
                    c.marks.push(Mark::block(at, 0xFF_FFFF).told(name.clone()));
                }
            }
        }
        let killed = BOSSES.iter().filter(|b| c.book.has("isledone", b.0)).count();
        lines.push(format!("§e{}§7: §b{killed}§7/5", s.say("hql.isle.bosses")));
        let tiers = (1..=5).filter(|n| c.book.has("isledone", &format!("T{n}"))).count();
        lines.push(format!("§eKuudra§7: §b{tiers}§7/5"));
        c.texts[zones::QUESTS] = lines;
    }
    fn bosses(&mut self, s: &Sight, c: &mut Cx) {
        let mut lines = Vec::new();
        for (n, (name, at, _)) in BOSSES.iter().enumerate() {
            if self.back[n] == 0 {
                continue;
            }
            let left = self.back[n].saturating_sub(s.now) / 1000;
            lines.push(format!("§f{name}§7: {}", if left > 0 { format!("§b{}", time(left as f64)) } else { format!("§a{}", s.say("hql.isle.ready")) }));
            if left == 0 && s.now - self.back[n] < 1000 {
                c.remind("pop_miniboss", 1500, s.now, name, s.say("hql.isle.ready"));
            }
            if s.on("isle_bosses") && left > 0 && s.far(middle(*at)) < 60.0 {
                c.marks.push(Mark::block(*at, 0xFF_AA00).told(format!("{name} §b{}", time(left as f64))));
            }
        }
        if !lines.is_empty() {
            lines.insert(0, "§c§lMinibosses".to_owned());
        }
        if s.on("isle_volcano") {
            let state = s.listed("Volcano:").unwrap_or_default();
            if !state.is_empty() {
                lines.push(format!("§6Volcano§7: §f{state}"));
                if !self.volcano.is_empty() && self.volcano != state {
                    c.alert("isle_volcano", "Volcano", state.clone());
                }
                self.volcano = state;
            }
        }
        c.texts[zones::BOSSES] = lines;
    }
    fn sights(&mut self, s: &Sight, c: &mut Cx) {
        if let Some((at, since)) = self.vanquished && s.now - since < SOON {
            c.marks.push(Mark::block(at.map(|n| n.floor() as i32), 0xAA_00AA).told("Vanquisher").led(true));
        }
        let (ashfang, matriarch) = (s.on("isle_ashfang") && s.place.contains("Ashfang") || s.on("isle_ashfang") && s.far(middle(BOSSES[3].1)) < 45.0, s.on("isle_matriarch") && s.place == "Belly of the Beast");
        let (mut pearls, mut fights) = (0, false);
        for t in s.things().iter().filter(|_| ashfang || matriarch) {
            if ashfang {
                fights |= t.name.contains("Ashfang") && t.name.contains('❤');
                let kind = [("Follower", 0x55_5555), ("Underling", 0xFF_5555), ("Acolyte", 0x55_55FF)].into_iter().find(|k| t.name.contains("Ashfang") && t.name.contains(k.0));
                if let Some((name, rgb)) = kind && s.sees(t.at) {
                    c.marks.push(Mark::named(t, 2.0, rgb).told(name));
                }
            }
            if t.kind != "armor_stand" || !t.name.is_empty() {
                continue;
            }
            match s.skin(t, false).as_deref() {
                Some(PEARL) if matriarch => {
                    pearls += 1;
                    if s.sees([t.at[0], t.at[1] + 1.7, t.at[2]]) {
                        c.marks.push(Mark::head(t, 0xFF_55FF).told("Heavy Pearl"));
                    }
                }
                Some(SOUL) if ashfang => c.marks.push(Mark::head(t, 0x55_FFFF).told("Blazing Soul")),
                Some(ORB) if ashfang => {
                    c.marks.push(Mark::head(t, 0xAA_00AA).told("Gravity Orb"));
                    c.wires.extend(zones::circle(t.at, 3.5, 0xAA_00AA));
                }
                _ => {}
            }
        }
        if matriarch {
            c.texts[zones::TASK] = vec![format!("§dHeavy Pearl§7: §b{pearls}§7/3")];
        }
        if fights {
            self.waves = if self.waves == 0 { s.now } else { self.waves };
            let left = RECALL - (s.now - self.waves) % RECALL;
            let mut lines = vec!["§8§lAshfang".to_owned(), format!("§e{}§7: §b{}s", s.say("hql.isle.recall"), left / 1000)];
            if self.frozen > s.now {
                lines.push(format!("§b{}§7: §c{:.1}s", s.say("hql.isle.frozen"), (self.frozen - s.now) as f64 / 1000.0).replace('.', ","));
            }
            c.texts[zones::TASK] = lines;
        } else {
            self.waves = 0;
        }
        self.skitter(s, c);
    }
    /// The sulphur a Sulphur Skitter bites near, while a rod is held.
    fn skitter(&mut self, s: &Sight, c: &mut Cx) {
        if !s.on("isle_skitter") || !s.kind().contains("fishing_rod") {
            return;
        }
        let at = s.feet.map(|n| n.floor() as i32);
        if self.sponge.0 == [0; 3] || diana::far(middle(self.sponge.0), middle(at)) > 5.0 {
            self.sponge = (at, zones::nearest(s, at, [15, 8, 15], "sponge"));
        }
        if let Some(at) = self.sponge.1 {
            let mut mark = Mark::block([at[0], at[1] - 4, at[2]], 0xFF_FF55).told("Sulphur Skitter").tested();
            (mark.half, mark.tall) = (4.5, 9.0);
            c.marks.push(mark);
        }
    }

    /// The tests of the Dojo.
    fn dojo(&mut self, s: &Sight, c: &mut Cx) {
        let Some(test) = self.trial.test else { return };
        let trial = &mut self.trial;
        let mut lines = vec![format!("§6§lDojo§7: §e{}", TESTS[test])];
        if !s.on("dojo_help") {
            c.texts[zones::DOJO] = lines;
            return;
        }
        let seconds = |until: u64| until.saturating_sub(s.now) as f64 / 1000.0;
        match TESTS[test] {
            "Mastery" => {
                for (n, (at, until)) in trial.lit.iter().enumerate() {
                    let left = seconds(*until);
                    // An arrow drawn to its end flies sixty blocks a second.
                    let left = (left - s.far(middle(*at)) / 60.0).max(0.0);
                    c.marks.push(Mark::block(*at, if n == 0 { 0x55_FF55 } else { 0xFF_FF55 }).told(format!("§f{left:.2}").replace('.', ",")).led(n == 0));
                }
                if let [(a, _), (b, _), ..] = trial.lit[..] {
                    c.wires.push((middle(a), middle(b), 0xAA_AAAA));
                }
                lines.push(format!("§7{}", trial.lit.len()));
            }
            "Swiftness" => c.marks.extend(trial.lit.last().map(|l| Mark::block(l.0, 0x55_FF55).led(true))),
            "Discipline" => {
                let sword = [("WOOD_SWORD", "Wood", 0xA5_2A2A), ("IRON_SWORD", "Iron", 0xC0_C0C0), ("GOLD_SWORD", "Gold", 0xFF_D700), ("DIAMOND_SWORD", "Diamond", 0x00_FFFF)];
                if let Some((_, name, rgb)) = sword.into_iter().find(|w| s.held == w.0) {
                    c.marks.extend(s.things().iter().filter(|t| t.name.contains(name)).map(|t| Mark::named(t, 2.0, rgb)));
                }
            }
            "Force" => {
                for t in s.things() {
                    if t.kind == "zombie" {
                        let left = seconds(trial.came.entry(t.entity.id()).or_insert((s.now + 10_100, t.at)).0);
                        let colour = if left > 1.0 { 'a' } else if left > 0.0 { 'e' } else { 'c' };
                        c.marks.push(Mark::mob(t, 2.0, 0xFF_FFFF).told(format!("§{colour}{left:.1}").replace('.', ",")));
                    } else if t.name.contains('-') {
                        // It takes points away.
                        c.marks.push(Mark::named(t, 2.0, 0xFF_5555));
                    }
                }
            }
            "Control" => {
                let one = s.things().iter().filter(|t| t.kind == "wither_skeleton").min_by_key(|t| t.entity.id());
                if let Some(t) = one {
                    trial.trail.push((s.now, t.at));
                    trial.trail.retain(|p| s.now - p.0 < 300);
                    // Where it will be when the server hears where the player looks.
                    let (since, from) = trial.trail[0];
                    let passed = (s.now - since).max(1) as f64;
                    let ahead = 200.0 / passed;
                    let at = [0, 1, 2].map(|n| t.at[n] + (t.at[n] - from[n]) * ahead * if n == 1 { 0.1 } else { 1.0 });
                    let mut mark = Mark::block([0; 3], 0x55_FF55);
                    (mark.at, mark.through) = (zones::At::Spot([at[0], at[1] + 1.6, at[2]]), false);
                    c.marks.push(mark);
                }
            }
            "Tenacity" => {
                for t in s.things().iter().filter(|t| t.kind == "armor_stand") {
                    let from = trial.came.entry(t.entity.id()).or_insert((0, t.at)).1;
                    let far = diana::far(from, t.at);
                    if (0.02..40.0).contains(&far) {
                        let to = [0, 1, 2].map(|n| from[n] + (t.at[n] - from[n]) / far * 40.0);
                        c.wires.push((from, to, 0xFF_5555));
                    }
                }
            }
            _ => {
                if s.now - trial.looked > 140 {
                    trial.looked = s.now;
                    trial.walls(s);
                }
                c.marks.extend(trial.holes.iter().map(|(at, rgb)| Mark::block(*at, *rgb).tested()));
            }
        }
        c.texts[zones::DOJO] = lines;
    }

    /// Kuudra's Hollow.
    fn hollow(&mut self, s: &Sight, c: &mut Cx) {
        let tier = tier(&s.place);
        let mut lines = vec![format!("§c§lKuudra{}", tier.map(|t| format!(" T{t}")).unwrap_or_default())];
        lines.push(format!("§e{}§7: §f{}", s.say("hql.kuudra.phase"), s.say(match self.phase {
            Phase::None => "hql.kuudra.waits",
            Phase::Supplies => "hql.kuudra.supplies",
            Phase::Fight => "hql.kuudra.fight",
            Phase::Lair => "hql.kuudra.lair",
        })));
        let fuel = self.phase == Phase::Fight;
        let yaws = zones::yaws();
        for t in s.things() {
            if t.kind == "giant" && t.at[1] < 67.0 && s.on("kuudra_supplies") {
                // What it carries is held out before it.
                let at = match yaws.get(&t.entity.id()) {
                    Some(yaw) => {
                        let turn = f64::from(yaw + 115.0).to_radians();
                        [t.at[0] + 4.5 * turn.cos(), 75.0, t.at[2] + 4.5 * turn.sin()]
                    }
                    None => [t.at[0], 75.0, t.at[2]],
                };
                if !s.sees([at[0], at[1] + 1.0, at[2]]) {
                    continue;
                }
                c.marks.push(Mark::block(at.map(|n| n.floor() as i32), if fuel { 0xFF_AA00 } else { 0xFF_5555 }).told(s.say(if fuel { "hql.kuudra.fuel" } else { "hql.kuudra.supply" })));
            }
            if t.kind != "armor_stand" || t.name.is_empty() {
                continue;
            }
            if t.name.contains("SNEAK + PUNCH") && s.on("kuudra_piles") {
                c.marks.push(Mark::block(t.at.map(|n| n.floor() as i32), 0x55_FF55).told(s.say("hql.kuudra.build")));
            } else if t.name.starts_with("PROGRESS:") && s.on("kuudra_piles") {
                lines.push(format!("§e{}", t.tag.trim()));
            }
        }
        if self.phase == Phase::Supplies && s.on("kuudra_spots") {
            c.marks.extend(SAFE.map(|at| Mark::block(at, 0xFF_55FF).tested()));
            c.marks.extend(PEARLS.iter().filter(|at| s.far(middle(**at)) < 60.0).map(|at| Mark::block(*at, 0x39_757D).tested()));
        }
        let feet = s.feet.map(|n| n.floor() as i32);
        let under = (1..=5).find_map(|n| s.block([feet[0], feet[1] - n, feet[2]]).and_then(|b| HOT.iter().find(|h| b == h.0)));
        if let Some((_, colour)) = under {
            c.remind("pop_danger", 1500, s.now, "Kuudra", format!("§{colour}{}", s.say("hql.kuudra.danger")));
        }
        if matches!(self.phase, Phase::Fight | Phase::Lair) && s.kind().ends_with(":bow") {
            let own: u32 = s.host.local_inventory().unwrap_or_default().iter().flatten().filter(|i| crate::digs::held_id(Some(i)) == "TOXIC_ARROW_POISON").map(|i| i.count() as u32).sum();
            if own < 32 {
                c.remind("pop_poison", 30_000, s.now, "Toxic Arrow Poison", s.say(if own == 0 { "hql.kuudra.nopoison" } else { "hql.kuudra.lowpoison" }));
            }
        }
        c.texts[zones::KUUDRA] = lines;
    }

    pub fn hear(&mut self, h: &Heard, said: &str, c: &mut Cx) {
        if h.area == HOLLOW || h.place.starts_with("Kuudra's Hollow") {
            if let Some((_, phase, word)) = said.strip_prefix("[NPC] Elle: ").and_then(|l| PHASES.iter().find(|p| l.starts_with(p.0))) {
                self.phase = *phase;
                c.alert("pop_kuudra", "Kuudra", h.say(word));
            }
            if said == "KUUDRA DOWN!" && let Some(n) = tier(h.place) {
                self.phase = Phase::None;
                c.book.tick("isledone", &format!("T{n}"), true);
            }
            return;
        }
        if h.area != ISLE {
            return;
        }
        for (n, (name, ..)) in BOSSES.iter().enumerate() {
            if said.strip_suffix(" DOWN!").is_some_and(|b| b.eq_ignore_ascii_case(name)) {
                self.back[n] = h.now + BACK;
                c.book.tick("isledone", name, true);
            } else if said.strip_prefix("BEWARE - ").is_some_and(|l| l.starts_with(name)) {
                self.back[n] = 0;
                c.alert("pop_miniboss", name, h.say("hql.isle.comes"));
            }
        }
        if said.starts_with("Ashfang Follower's Cryogenic Blast hit you for") {
            self.frozen = h.now + 3000;
        } else if said.starts_with("A Vanquisher is spawning nearby") {
            self.vanquished = Some((h.feet, h.now));
            c.alert("pop_vanquisher", "Vanquisher", h.say("hql.isle.vanquisher"));
            if h.on("isle_vanqshare") {
                let [x, y, z] = h.feet.map(|n| n.floor() as i32);
                c.sends.push(format!("pc x: {x}, y: {y}, z: {z} | Vanquisher"));
            }
        }
        // The Dojo.
        if said.starts_with("[NPC] Master Tao: Ahhh, here we go!") {
            self.trial = Trial { in_arena: true, ..Trial::default() };
        } else if said.starts_with("CHALLENGE COMPLETED") || said.starts_with("CHALLENGE FAILED") {
            self.trial = Trial::default();
        } else if self.trial.in_arena && self.trial.test.is_none() && let Some(test) = said.strip_prefix("Test of ").and_then(|l| l.strip_suffix(" OBJECTIVES")) {
            self.trial.test = TESTS.iter().position(|t| *t == test);
        }
    }
    /// The player strikes someone: the time of a zombie starts again.
    pub fn strikes(&mut self, id: u32, now: u64) {
        if self.trial.test.is_some_and(|t| TESTS[t] == "Force") && let Some(one) = self.trial.came.get_mut(&id) {
            one.0 = now + 10_100;
        }
    }
    pub fn changed(&mut self, h: &Heard, at: Block, old: &str, new: &str) {
        if h.area != ISLE {
            return;
        }
        let (was, is) = (crate::trees::block(old), crate::trees::block(new));
        if self.trial.test.is_some() {
            if is == "lime_wool" {
                self.trial.lit.push((at, h.now + 6550));
            } else if is == "air" {
                self.trial.lit.retain(|l| l.0 != at);
            }
        } else if (is == "beacon") != (was == "beacon")
            && let Some(n) = BOSSES.iter().position(|b| (0..3).all(|k| (b.2[0][k]..=b.2[1][k]).contains(&at[k])))
        {
            // It stands there until a minute before.
            self.back[n] = h.now + if is == "beacon" { BACK } else { SOON };
        }
    }
    pub fn menu(&mut self, m: &Menu, c: &mut Cx, sheet: &mut Sheet) {
        if m.area == ISLE && m.title == "Challenges" {
            let mut lines = Vec::new();
            let mut whole = 0;
            for (_, item) in m.filled() {
                let Some(name) = item[0].strip_prefix("Test of ") else { continue };
                let Some(rank) = item.iter().find_map(|l| l.strip_prefix("Your Rank: ")) else { continue };
                let points = rank.split_once('(').and_then(|r| number(r.1.trim_end_matches(')'))).unwrap_or(0.0) as u32;
                whole += points;
                lines.push((name.to_owned(), format!("§{}{points}", if points < 100 { 'c' } else { 'a' })));
            }
            if !lines.is_empty() && m.on("dojo_points") {
                let (now, next) = belt(whole);
                lines.push((m.say("hql.isle.points"), format!("§6{} §7({now})", long(f64::from(whole)))));
                lines.extend(next.map(|(name, left)| (format!("{} {name}", m.say("hql.isle.belt")), format!("§b{}", long(f64::from(left))))));
                sheet.panel = Some(("Dojo".to_owned(), lines));
            }
        }
        if m.title.ends_with(" Shop") {
            for stack in m.stacks.iter().flatten() {
                let id = crate::digs::held_id(Some(stack));
                if KEYS.iter().any(|k| k.0 == id) {
                    let lines = crate::ui::World::lines(&crate::Game(m.host), stack);
                    if let Some(cost) = lines.iter().find_map(|l| number(plain(l).trim().strip_suffix(" Coins")?)) {
                        c.book.put(&format!("key.{id}"), cost);
                    }
                }
            }
        }
        let paid = m.title.starts_with("Paid Chest");
        if m.on("kuudra_chest") && (paid || m.title.starts_with("Free Chest")) {
            let mut lines = Vec::new();
            let mut worth = 0.0;
            for (_, item) in m.filled().filter(|(n, _)| (9..18).contains(n)) {
                let Some((name, many)) = loot(item) else { continue };
                let value = haul::price(&DATA, &m.ui.prices, &name) * many;
                if value > 0.0 {
                    worth += value;
                    lines.push((name, value));
                }
            }
            lines.sort_by(|a, b| b.1.total_cmp(&a.1));
            let mut lines: Vec<_> = lines.into_iter().map(|(name, value)| (name, format!("§6{}", brief(value)))).collect();
            let key = tier(m.place).filter(|_| paid).map(|t| KEYS[t as usize - 1]);
            let cost = key.map_or(0.0, |(id, cost)| Some(c.book.num(&format!("key.{id}"))).filter(|n| *n > 0.0).unwrap_or(cost));
            if cost > 0.0 {
                lines.push((m.say("hql.kuudra.key"), format!("§c-{}", brief(cost))));
            }
            let left = worth - cost;
            lines.push(("Profit".to_owned(), format!("§{}{}", if left < 0.0 { "c-" } else { "a" }, brief(left.abs()))));
            sheet.panel = Some((m.title.to_owned(), lines));
        }
    }
}
/// The tier in "Kuudra's Hollow (T3)".
pub fn tier(place: &str) -> Option<u32> {
    place.split_once("(T")?.1.split(')').next()?.parse().ok().filter(|t| (1..=5).contains(t))
}
impl Trial {
    /// Looks for the walls that come and the holes in them.
    fn walls(&mut self, s: &Sight) {
        self.holes.clear();
        let feet = s.feet.map(|n| n.floor() as i32);
        let Some(base) = self.base else {
            self.base = zones::nearest(s, [feet[0], feet[1] - 3, feet[2]], [10, 3, 10], "chiseled_stone_bricks");
            return;
        };
        let full = zones::filled(s, [base[0] - 15, base[1] + 1, base[2] - 15], [base[0] + 15, base[1] + 5, base[2] + 15]);
        let has = |at: Block| full.contains(&at);
        for (along, n) in [false, true].into_iter().flat_map(|a| (-15..=15).map(move |n| (a, n))) {
            // `along`: the wall runs along x.
            let at = |u: i32, y: i32| if along { [base[0] + u, base[1] + y, base[2] + n] } else { [base[0] + n, base[1] + y, base[2] + u] };
            let row: Vec<i32> = (-15..=15).filter(|u| has(at(*u, 1))).collect();
            if row.len() < 13 {
                self.walls.remove(&(along, n));
                continue;
            }
            let since = *self.walls.entry((along, n)).or_insert(s.now);
            let own = if along { feet[2] - base[2] } else { feet[0] - base[0] };
            // It moves on: the one that stood a step nearer to the middle came later.
            let away = [n - 1, n + 1].iter().any(|k| self.walls.get(&(along, *k)).is_some_and(|w| *w > since)) && (n - own).abs() > 1;
            let rgb = if away { 0xFF_AA00 } else { 0x55_FF55 };
            for u in row[0]..=row[row.len() - 1] {
                for y in (1..=5).filter(|y| !has(at(u, *y))) {
                    self.holes.push((at(u, y), rgb));
                }
            }
        }
    }
}
