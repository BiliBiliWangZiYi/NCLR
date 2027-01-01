//! The Rift: the time and the Motes, the Enigma Souls, the ways over the lava, the dance, the
//! living metal and the snakes, the vermin, the berberis, the hidden buttons and the terminals,
//! the volts, the shy and the larvae, the Sun Gecko and Ubik's Cube.
//!
//! Where the souls, the ways and the buttons are, and what the Rift says, are facts gathered by
//! the SkyHanni project in its open repository.

use crate::data::{long, plain, time};
use crate::hollows::Fate;
use crate::plots::{number, seconds};
use crate::zones::{self, Block, Book, Cx, Heard, Mark, Menu, Point, Sheet, Sight, middle};
use crate::{diana, on, stack};
use mod_api::{ClientHost, ItemStack};
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub const AREA: &str = "The Rift";
static TABLE: &str = include_str!("../assets/hql/rift.txt");
fn table(name: &'static str) -> impl Iterator<Item = &'static str> {
    TABLE.lines().filter_map(move |l| l.strip_prefix(name))
}

/// The Enigma Souls: the zone, the name, the place.
pub static SOULS: LazyLock<Vec<(&str, &str, Block)>> = LazyLock::new(|| {
    table("@").flat_map(|l| {
        let first = l.char_indices().find(|(n, c)| (c.is_ascii_digit() || *c == '-') && l[..*n].ends_with(' ')).map_or(0, |c| c.0);
        l[first..].split('|').filter_map(move |s| s.split_once('=').and_then(|(at, name)| Some((l[..first].trim(), name.trim(), zones::block(at)?))))
    }).collect()
});
/// A way from block to block, with its short cuts.
pub struct Way {
    pub points: Vec<Block>,
    pub cuts: Vec<(usize, usize)>,
    /// How near one counts as there, and how much wider than a block each is.
    reach: f64,
    wide: f64,
}
fn way(name: &'static str, reach: f64, wide: f64, by: i32) -> Way {
    let line = table(name).next().unwrap_or("").trim();
    let (points, cuts) = line.split_once(';').unwrap_or((line, ""));
    Way {
        points: points.split(' ').filter_map(zones::block).map(|p| p.map(|n| n + by)).collect(),
        cuts: cuts.split(' ').filter_map(|c| c.split_once('>').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).collect(),
        reach, wide,
    }
}
/// The lava maze, Upside Down, the Tubulator and the race.
pub static WAYS: LazyLock<[Way; 4]> = LazyLock::new(|| [way("lava ", 1.6, 0.0, 0), way("down ", 2.4, 0.5, -1), way("tube ", 2.2, 0.0, 0), way("race ", 5.0, 0.0, 0)]);
const RACE: usize = 3;
const COURSES: [&str; 4] = ["hql.rift.lava", "hql.rift.down", "hql.rift.tube", "hql.rift.race"];
impl Way {
    /// The place on the way of who stands at `feet`, who was at `was`: never far back, as ways cross.
    pub fn at(&self, feet: Point, was: Option<usize>) -> Option<usize> {
        let far = |n: usize| diana::far(top(self.points[n]), feet);
        let near = |n: &usize| far(*n) < self.reach;
        let anew = || (0..self.points.len()).find(near);
        let Some(was) = was else { return anew() };
        let cut = self.cuts.iter().filter(|c| c.0 == was).map(|c| c.1);
        let ahead = (was + 1..(was + 4).min(self.points.len())).chain(cut).filter(near).max();
        ahead.or_else(|| near(&was).then_some(was)).or_else(anew).or(Some(was)).filter(|n| far(*n) < 25.0)
    }
}
/// On the top of a block.
fn top(at: Block) -> Point {
    [f64::from(at[0]) + 0.5, f64::from(at[1]) + 1.0, f64::from(at[2]) + 0.5]
}

/// The steps of the dance, one each second.
pub static DANCE: LazyLock<Vec<&str>> = LazyLock::new(|| table("dance ").next().unwrap_or("").split('|').collect());
const FLOOR: [Point; 2] = [[-267.0, 32.0, -110.0], [-260.0, 40.0, -102.0]];
fn dances(feet: Point) -> bool {
    (0..3).all(|n| (FLOOR[0][n]..=FLOOR[1][n]).contains(&feet[n]))
}
/// The hidden buttons: where to stand, and those one hits from there.
pub static BUTTONS: LazyLock<Vec<(Block, Vec<Block>)>> = LazyLock::new(|| {
    let spots = table("keys ").flat_map(|l| l.split(" | "));
    spots.filter_map(|s| s.split_once('>').and_then(|(from, all)| Some((zones::block(from)?, all.split(' ').filter_map(zones::block).collect())))).collect()
});
/// What an item sells for, in Motes.
static MOTES: LazyLock<BTreeMap<&str, f64>> = LazyLock::new(|| {
    let lines = include_str!("../assets/hql/motes.txt").lines().filter_map(|l| l.split_once(' '));
    lines.flat_map(|(n, ids)| ids.split(' ').map(move |id| (id, n.parse().unwrap_or(0.0)))).collect()
});
pub fn motes(id: &str) -> Option<f64> {
    MOTES.get(id).copied()
}
/// Kloon's terminals: the colour and the place.
const TERMINALS: [(&str, u32, Block); 8] = [
    ("Red", 0xFF_5555, [-69, 65, -63]), ("Orange", 0xFF_AA00, [-44, 71, -62]), ("Yellow", 0xFF_FF55, [-39, 71, -95]), ("Green", 0x55_FF55, [-62, 71, -83]),
    ("Aqua", 0x55_FFFF, [-33, 70, -135]), ("Blue", 0x55_55FF, [-67, 72, -119]), ("Purple", 0xAA_00AA, [-89, 73, -115]), ("Pink", 0xFF_55FF, [-110, 73, -107]),
];
const FLY: &str = "7eefcb90c1030cbaff62790e690158fd18639cca5fe1f72442bd9efd5aaf422a";
const SPIDER: &str = "8fdf62d4e03ca594c8cd21dd175327f1cf77c4bc057a0959603d83a68ba27008";
/// The bolt of a volt, the volts, and the larva: the skin, the switch, the colour and what to say.
const BOLT: &str = "e1b1bfb536b6416b26a283d2d8ad4b1771bbe5b76896e2727d5e833bc894982d";
const LARVA: &str = "4ceb0ed8fc2272b3d3d820676d52a38e7b2e8da8c687a233e0dabaa16c0e96df";
const HEADS: [(&str, &str, u32, &str); 4] = [
    (BOLT, "rift_volts", 0xFF_5555, "hql.rift.bolt"),
    ("7aea6251e58e3d20552a035d424561eaee083feacd1e6cb3c2a5cf945ce6d76e", "rift_volts", 0x55_FF55, "Volt"),
    ("8f9ede970d40c5b245cbd651349ee166f695d250345f8f0e63fcb10cfb5a2b78", "rift_volts", 0xFF_AA00, "Volt"),
    (LARVA, "rift_larvae", 0xFF_FF55, "Larva"),
];
const ODONATA: &str = "9fd806defdfdf59b1f2609c8ee364666de66127a623415b5430c9358c601ef7c";
const SHY: [&str; 4] = ["I'm ugly! :(", "Eek!", "Don't look at me!", "Look away!"];
const ARMOURS: [&str; 5] = ["Autonull", "Autocap", "Autochest", "Autopants", "Autoboots"];
const BIN: [&str; 3] = ["silverfish", "spiders", "flies"];

/// How many the combo of the Sun Gecko has, in the line over the hotbar.
pub fn combo(line: &str) -> Option<u32> {
    let line = Some(plain(line)).filter(|l| l.contains('⬛'))?;
    line.split_whitespace().find_map(|w| w.trim_end_matches(']').strip_prefix('x')?.parse().ok())
}
/// The seconds left of "12m30sф".
pub fn left(line: &str) -> Option<u64> {
    let line = plain(line);
    let before = line.split_once('ф')?.0;
    let start = before.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, 'h' | 'm' | 's' | ' ')).len();
    seconds(before[start..].trim())
}
/// How long Ubik makes one wait: "SPLIT! You need to wait 2h before you can play again.".
pub fn cube(said: &str) -> Option<u64> {
    seconds(said.strip_prefix("SPLIT! You need to wait ")?.split_once(" before")?.0)
}
/// Which vermin a message says was caught.
pub fn vermin(said: &str) -> Option<usize> {
    let rest = said.strip_prefix("You vacuumed a")?;
    ["Silverfish", "Spider", "Fly"].iter().position(|v| rest.contains(v))
}
/// What to do in "Hacking": the slots of the rows that show the name wanted, the middle one apart.
pub fn hacking(items: &[Vec<String>]) -> Vec<(usize, u32)> {
    let name = |n: usize| items.get(n).and_then(|l| l.first()).map_or("", |l| l.trim());
    let mut out = Vec::new();
    for row in 0..5 {
        let wanted = name(2 + row);
        for n in 9 * row + 9..9 * row + 18 {
            if wanted.is_empty() {
                continue;
            }
            let same = name(n) == wanted;
            if n == 11 + 10 * row {
                out.push((n, if same { 0x55_FF55 } else { 0xFF_5555 }));
            } else if same {
                out.push((n, 0xFF_FF55));
            }
        }
    }
    out
}

/// The blocks of a snake, its head last, and when it moved.
pub struct Snake {
    pub body: Vec<Block>,
    moved: u64,
}
/// The snakes, as blocks of lapis come and go.
#[derive(Default)]
pub struct Snakes(pub Vec<Snake>);
impl Snakes {
    pub fn comes(&mut self, at: Block, now: u64) {
        let near = |k: &Snake| k.body.last().is_some_and(|b| diana::far(middle(*b), middle(at)) < 1.8);
        match self.0.iter_mut().find(|k| near(k)) {
            Some(snake) => {
                snake.body.push(at);
                snake.moved = now;
            }
            None => self.0.push(Snake { body: vec![at], moved: now }),
        }
    }
    pub fn goes(&mut self, at: Block) {
        self.0.iter_mut().for_each(|k| k.body.retain(|b| *b != at));
        self.0.retain(|k| !k.body.is_empty());
    }
}
/// One bush of berberis: where its sparks are, where they were, and since when they stay there.
struct Bush {
    at: Point,
    was: Point,
    since: u64,
    seen: u64,
}
#[derive(Default)]
pub struct Rift {
    /// The time left when it was last told, and when.
    left: Option<(u64, u64)>,
    motes: Option<f64>,
    gained: f64,
    began: u64,
    /// The way one is on, and where on it.
    on: Option<(usize, usize)>,
    races: bool,
    /// The dance: the step, and when it began.
    step: Option<(usize, u64)>,
    /// The living metal: what was struck, where it went, and when.
    struck: Option<(Block, u64)>,
    metal: Option<(Block, u64)>,
    snakes: Snakes,
    shields: Vec<(Block, u64)>,
    bushes: Vec<Bush>,
    order: Vec<Block>,
    ordered: u64,
    pressed: Vec<Block>,
    hacked: Vec<usize>,
    combo: Option<(u32, u64)>,
    lasts: f64,
}
fn tenths(n: f64) -> String {
    format!("{n:.1}").replace('.', ",")
}
impl Rift {
    pub fn leave(&mut self) {
        let (gained, began, lasts) = (self.gained, self.began, self.lasts);
        *self = Self { gained, began, lasts, ..Self::default() };
    }
    /// At each tick, with the sounds that came.
    pub fn tick(&mut self, area: &str, feet: Point, now: u64, notes: &[(String, f32, f32)]) {
        if area != AREA || !dances(feet) {
            self.step = None;
            return;
        }
        for (sound, pitch, volume) in notes {
            let near = |a: f32, b: f32| (a - b).abs() < 0.001;
            match sound.as_str() {
                "block.note_block.bass" if near(*pitch, 0.698_412_7) || near(*pitch, 0.523_809_55) => {
                    // Two of them come at once.
                    self.step = Some(self.step.map_or((0, now), |(n, at)| if now - at > 400 { (n + 1, now) } else { (n, at) }));
                }
                "entity.player.burp" if near(*volume, 0.8) => self.step = None,
                "entity.player.levelup" if near(*pitch, 1.841_269_9) => self.step = None,
                _ => {}
            }
        }
    }
    /// Hears the line over the hotbar.
    pub fn bar(&mut self, line: &str, now: u64) {
        if let Some(left) = left(line) {
            self.left = Some((left, now));
        }
        if let Some(n) = combo(line) && self.combo.is_none_or(|c| c.0 != n) {
            self.combo = Some((n, now));
        }
    }
    pub fn follow(&mut self, s: &Sight, c: &mut Cx) {
        let cube = c.book.num("ubik") as u64;
        if cube > 0 && s.unix >= cube {
            c.book.drop("ubik");
            c.alert("pop_ubik", "Ubik's Cube", s.say("hql.rift.cube"));
        }
        if s.area != AREA {
            self.motes = None;
            return;
        }
        self.time(s, c);
        self.souls(s, c);
        self.ways(s, c);
        self.dance(s, c);
        self.metal(s, c);
        self.mobs(s, c);
        self.farm(s, c);
        self.buttons(s, c);
        self.gecko(s, c);
    }
    fn time(&mut self, s: &Sight, c: &mut Cx) {
        let mut lines = Vec::new();
        let left = self.left.filter(|l| s.now - l.1 < 10_000).map(|(left, at)| left.saturating_sub((s.now - at) / 1000));
        if let Some(left) = left {
            let colour = if left <= 60 { 'c' } else if left <= 300 { 'e' } else { 'a' };
            lines.push(format!("§5§l{}§7: §{colour}{}", s.say("hql.rift.time"), time(left as f64)));
            if (1..=60).contains(&left) {
                c.remind("pop_rifttime", 120_000, s.now, &s.say("hql.rift.time"), s.say("hql.rift.soon"));
            }
        }
        let own = s.rows.iter().find_map(|r| number(plain(r).trim().strip_prefix("Motes:")?.split_whitespace().next()?));
        if let Some(own) = own {
            // What is spent is no loss of the session.
            if let Some(more) = self.motes.map(|was| own - was).filter(|m| *m > 0.0) {
                self.gained += more;
                self.began = if self.began == 0 { s.now } else { self.began };
            }
            self.motes = Some(own);
            lines.push(format!("§eMotes§7: §d{}", long(own)));
        }
        if self.gained > 0.0 {
            let hours = (s.now - self.began) as f64 / 3_600_000.0;
            let rate = if hours > 0.02 { format!(" §7({}/h)", crate::data::brief(self.gained / hours)) } else { String::new() };
            lines.push(format!("§e{}§7: §d+{}{rate}", s.say("hql.rift.session"), long(self.gained)));
        }
        if let Some(all) = s.listed("Lifetime Motes:") {
            lines.push(format!("§e{}§7: §d{all}", s.say("hql.rift.lifetime")));
        }
        c.texts[zones::RIFT] = lines;
        if s.life().is_some_and(|l| l > 0.0 && l <= 0.35) {
            let melon = s.carries(&|id| id.contains("HEALING_MELON"));
            c.remind("pop_riftlife", 8000, s.now, &s.say("hql.rift.low"), s.say(if melon { "hql.rift.melon" } else { "hql.rift.run" }));
        }
    }
    fn souls(&self, s: &Sight, c: &mut Cx) {
        if !s.on("rift_souls") {
            return;
        }
        let mut open: Vec<_> = SOULS.iter().filter(|o| !c.book.has("enigma", &soul(o))).map(|o| (s.far(middle(o.2)), o)).filter(|o| o.0 < 90.0).collect();
        open.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (n, (_, (_, name, at))) in open.into_iter().take(6).enumerate() {
            c.marks.push(Mark::block(*at, 0xAA_55FF).told(*name).led(n == 0 && s.on("rift_soulline")));
        }
    }
    fn ways(&mut self, s: &Sight, c: &mut Cx) {
        if !s.on("rift_ways") {
            self.on = None;
            return;
        }
        self.on = match self.on {
            Some((n, at)) => WAYS[n].at(s.feet, Some(at)).map(|at| (n, at)),
            None => (0..WAYS.len()).filter(|n| *n != RACE || self.races).find_map(|n| Some((n, WAYS[n].at(s.feet, None)?))),
        };
        let Some((n, at)) = self.on else { return };
        let way = &WAYS[n];
        if at + 1 >= way.points.len() {
            (self.on, self.races) = (None, false);
            return;
        }
        let mut show = |from: usize, to: usize, rgb: u32| {
            let mut mark = Mark::block(way.points[to], rgb);
            mark.half += way.wide;
            mark.through = n == RACE;
            c.marks.push(mark);
            c.wires.push((top(way.points[from]), top(way.points[to]), rgb));
        };
        for next in at + 1..(at + 5).min(way.points.len()) {
            show(next - 1, next, if next == at + 1 { 0x55_FF55 } else { 0xFF_FF55 });
        }
        way.cuts.iter().filter(|cut| cut.0 == at).for_each(|(from, to)| show(*from, *to, 0x55_FFFF));
        c.texts[zones::TASK] = vec![format!("§e{}§7: §b{}§7/{}", s.say(COURSES[n]), at + 1, way.points.len())];
    }
    fn dance(&self, s: &Sight, c: &mut Cx) {
        if !s.on("rift_dance") || !dances(s.feet) {
            return;
        }
        let (step, since) = self.step.map_or((0, 0), |(n, at)| (n + 1, at));
        let mut lines = vec![format!("§d§l{}", s.say("hql.rift.dance"))];
        if since > 0 {
            lines.push(format!("§7{} : §b{}s", s.say("hql.rift.next"), tenths(1000_u64.saturating_sub(s.now - since) as f64 / 1000.0)));
        }
        for (n, what) in DANCE.iter().skip(step).take(4).enumerate() {
            let words: Vec<_> = what.split(' ').map(|w| s.say(&format!("hql.dance.{w}"))).collect();
            lines.push(if n == 0 { format!("§a§l➜ {}", words.join(" + ")) } else { format!("§7   {}", words.join(" + ")) });
        }
        c.texts[zones::TASK] = lines;
    }
    fn metal(&mut self, s: &Sight, c: &mut Cx) {
        if !s.place.starts_with("Living") {
            self.snakes.0.clear();
            self.shields.clear();
            return;
        }
        if let Some((at, since)) = self.metal && s.now - since < 4000 && s.on("rift_metal") {
            c.marks.push(Mark::block(at, 0x55_FFFF).told("Living Metal").led(true));
        }
        if s.on("rift_snakes") {
            self.snakes.0.retain(|k| s.now - k.moved < 60_000);
            let calms = s.held == "FROZEN_WATER_PUNGI";
            for snake in self.snakes.0.iter().filter(|k| k.body.len() > 1) {
                let rgb = if s.now - snake.moved > 200 { 0x55_FF55 } else { 0xFF_FF55 };
                c.marks.extend(snake.body.iter().map(|at| Mark::block(*at, rgb).tested()));
                // The pungi serves on the head, the pickaxes on the tail.
                let (at, label) = if calms { (snake.body[snake.body.len() - 1], "hql.rift.head") } else { (snake.body[0], "hql.rift.tail") };
                c.marks.push(Mark::block(at, 0xFF_AA00).told(s.say(label)).tested());
            }
        }
        if s.on("rift_shields") {
            self.shields.retain(|(at, since)| s.now - since < 30_000 && s.block(*at).is_some_and(|b| shield(&b)));
            let near = |at: Point| s.things().iter().any(|t| ARMOURS.iter().any(|n| t.name.contains(n)) && diana::far(t.at, at) < 6.0);
            for (at, _) in self.shields.iter().filter(|b| near(middle(b.0))) {
                c.marks.push(Mark::block(*at, 0x55_FFFF).told(s.say("hql.rift.break")).tested());
            }
        }
    }
    /// The vermin, the volts, the shy, the larvae and the dragonflies.
    fn mobs(&self, s: &Sight, c: &mut Cx) {
        let hunts = s.held == "TURBOMAX_VACUUM";
        if hunts {
            let mut lines = vec!["§6§lVermin Bin".to_owned()];
            lines.extend(["§7Silverfish", "§cSpiders", "§eFlies"].iter().zip(BIN).map(|(name, key)| format!("{name}§7: §f{}", long(c.book.num(&format!("bin.{key}"))))));
            c.texts[zones::VERMIN] = lines;
        }
        let hunts = hunts && s.on("rift_vermin");
        let flies = s.held == "EMPTY_ODONATA_BOTTLE" && s.on("rift_odonata");
        for t in s.things() {
            let up = |by: f64| [t.at[0], t.at[1] + by, t.at[2]];
            if t.kind == "silverfish" && hunts && s.sees(up(0.2)) {
                c.marks.push(Mark::mob(t, 0.4, 0x55_FF55).told("Silverfish"));
            }
            if SHY.contains(&t.name.as_str()) && s.far(t.at) < 8.0 && s.on("rift_shy") {
                c.marks.push(Mark::named(t, 2.0, 0xFF_5555).told(s.say("hql.rift.shy")));
                c.remind("pop_shy", 4000, s.now, "Shy Crux", s.say("hql.rift.shy"));
            }
            if t.kind != "armor_stand" || !t.name.is_empty() {
                continue;
            }
            if flies && s.skin(t, true).as_deref() == Some(ODONATA) && s.sees(up(1.0)) {
                c.marks.push(Mark::mob(t, 1.6, 0x55_FFFF).told("Odonata"));
            }
            let Some(skin) = s.skin(t, false) else { continue };
            if hunts && (skin == FLY || skin == SPIDER) && s.sees(up(1.7)) {
                c.marks.push(Mark::head(t, 0x55_FF55).told(if skin == FLY { "Fly" } else { "Spider" }));
            }
            let Some((_, key, rgb, label)) = HEADS.iter().find(|h| h.0 == skin) else { continue };
            if !s.on(key) || skin == LARVA && s.held != "LARVA_HOOK" || !s.sees(up(1.7)) {
                continue;
            }
            c.marks.push(Mark::head(t, *rgb).told(s.say(label)));
            if skin == BOLT {
                // It strikes all within seven blocks.
                c.wires.extend(zones::circle(t.at, 7.0, *rgb));

                if s.far(t.at) < 7.5 {
                    c.remind("pop_volt", 12_000, s.now, "Volt", s.say("hql.rift.bolt"));
                }
            }
        }
    }
    fn farm(&mut self, s: &Sight, c: &mut Cx) {
        self.bushes.retain(|b| s.now - b.seen < 1200);
        if s.now - self.ordered > 15_000 {
            self.order.clear();
        }
        if s.held != "FARMING_WAND" || !s.on("rift_berberis") {
            return;
        }
        for b in &self.bushes {
            let at = [b.at[0].floor() as i32, b.at[1].floor() as i32 - 1, b.at[2].floor() as i32];
            if s.now - b.since > 400 {
                c.marks.push(Mark::block(at, 0xFF_FF55).told("Wilted Berberis").tested());
            } else {
                c.marks.push(Mark::block(at, 0xFF_FFFF).tested());
                c.wires.push((b.was, b.at, 0xFF_FFFF));
            }
        }
        for (n, at) in self.order.iter().take(4).enumerate() {
            c.marks.push(Mark::block(*at, if n == 0 { 0x55_FF55 } else { 0xAA_AAAA }).told((n + 1).to_string()).tested());
        }
        if let Some(at) = zones::aimed(s.host).filter(|at| s.block(*at).as_deref() == Some("red_mushroom")) {
            c.marks.push(Mark::block(at, 0xFF_5555).told(s.say("hql.rift.click")).tested());
        }
    }
    fn buttons(&self, s: &Sight, c: &mut Cx) {
        if s.held == "BERBERIS_BLOWGUN" && s.on("rift_buttons") && c.book.num("buttons") == 0.0 {
            for (from, all) in BUTTONS.iter().filter(|b| s.far(middle(b.0)) < 40.0) {
                let left: Vec<_> = all.iter().filter(|b| !self.pressed.contains(b)).collect();
                if left.is_empty() {
                    continue;
                }
                c.marks.push(Mark::block([from[0], from[1] - 1, from[2]], 0xFF_AA00).told(format!("{} §7({})", s.say("hql.rift.stand"), left.len())));
                c.marks.extend(left.into_iter().map(|at| Mark::block(*at, 0x55_FF55)));
            }
        }
        if s.on("rift_kloon") && s.wears("RETRO_ENCABULATING_VISOR") {
            let open = TERMINALS.iter().enumerate().filter(|t| !self.hacked.contains(&t.0));
            c.marks.extend(open.map(|(_, (name, rgb, at))| Mark::block(*at, *rgb).told(*name)));
        }
    }
    fn gecko(&mut self, s: &Sight, c: &mut Cx) {
        let Some((n, since)) = self.combo.filter(|_| s.place == "Time Chamber" && s.on("rift_gecko")) else {
            self.combo = None;
            return;
        };
        let own = if s.carries(&|id| id == "COMBO_MANIA_TALISMAN") { 0.5 } else { 0.0 };
        let left = 4.7 + self.lasts + own - (s.now - since) as f64 / 1000.0;
        if left <= 0.0 {
            self.combo = None;
            return;
        }
        let colour = if left < 1.5 { 'c' } else if left < 3.0 { 'e' } else { 'a' };
        c.texts[zones::TASK] = vec![format!("§6§lSun Gecko§7: §d{n}x"), format!("§eCombo§7: §{colour}{}s", tenths(left))];
    }

    pub fn hear(&mut self, h: &Heard, said: &str, c: &mut Cx) -> Fate {
        if let Some(wait) = cube(said) {
            c.book.put("ubik", h.unix + wait);
        }
        if h.area != AREA {
            return Fate::Stays;
        }
        if said.starts_with("SOUL! You unlocked an Enigma Soul!") || said.starts_with("You have already found that Enigma Soul!") {
            let near = SOULS.iter().map(|o| (diana::far(middle(o.2), h.feet), o)).min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, found)) = near.filter(|n| n.0 < 8.0) {
                c.book.tick("enigma", &soul(found), true);
            }
        } else if said.starts_with("RIFT RACING Race started!") {
            (self.races, self.on) = (true, Some((RACE, 0)));
        } else if said.starts_with("RIFT RACING Race ") || said.contains("THE LAVA OOFED YOU") {
            (self.races, self.on) = (false, None);
        } else if let Some(n) = vermin(said) {
            let key = format!("bin.{}", BIN[n]);
            c.book.put(&key, c.book.num(&key) + 1.0);
        } else if said.contains("all 56 wooden buttons") {
            c.book.put("buttons", 1);
        } else if let Some(rest) = said.strip_prefix("You've set the color of this terminal to ") {
            self.hacked.extend(TERMINALS.iter().position(|t| rest.trim_end_matches('!').eq_ignore_ascii_case(t.0)));
        }
        Fate::Stays
    }
    pub fn acts(&mut self, h: &Heard, packet: &str) {
        if h.area == AREA && packet == "player_action" && h.place.starts_with("Living") && let Some(at) = zones::aimed(h.host) {
            self.struck = Some((at, h.now));
        }
    }
    pub fn changed(&mut self, h: &Heard, at: Block, old: &str, new: &str) {
        if h.area != AREA {
            return;
        }
        let (was, is) = (crate::trees::block(old), crate::trees::block(new));
        if new.contains("button") && new.contains("powered=true") && !self.pressed.contains(&at) && BUTTONS.iter().any(|b| b.1.contains(&at)) {
            self.pressed.push(at);
        }
        if was == "dead_bush" {
            self.order.retain(|b| *b != at);
        }
        if !h.place.starts_with("Living") {
            return;
        }
        if is == "lapis_ore" && let Some((from, since)) = self.struck && h.now - since < 3000 && from != at && diana::far(middle(from), middle(at)) < 2.0 {
            (self.metal, self.struck) = (Some((at, h.now)), Some((at, h.now)));
        }
        if is == "lapis_block" {
            self.snakes.comes(at, h.now);
        } else if was == "lapis_block" {
            self.snakes.goes(at);
        }
        if shield(is) && !shield(was) {
            self.shields.push((at, h.now));
        }
    }
    pub fn puff(&mut self, h: &Heard, puff: &diana::Puff) {
        if h.area != AREA || h.held != "FARMING_WAND" || diana::far(puff.at, h.feet) > 40.0 {
            return;
        }
        if puff.kind == zones::FIREWORK {
            let far = |b: &Bush| diana::far(b.at, puff.at);
            match self.bushes.iter_mut().filter(|b| far(b) < 4.0).min_by(|a, b| far(a).total_cmp(&far(b))) {
                Some(b) => {
                    if far(b) > 0.1 {
                        (b.was, b.at, b.since) = (b.at, puff.at, h.now);
                    }
                    b.seen = h.now;
                }
                None => self.bushes.push(Bush { at: puff.at, was: puff.at, since: h.now, seen: h.now }),
            }
        } else if puff.kind == zones::HAPPY {
            let at = puff.at.map(|n| n.floor() as i32);
            if h.now - self.ordered > 3000 {
                self.order.clear();
            }
            self.ordered = h.now;
            if !self.order.contains(&at) && self.order.len() < 40 {
                self.order.push(at);
            }
        }
    }
    pub fn menu(&mut self, m: &Menu, c: &mut Cx, sheet: &mut Sheet) {
        if m.title.ends_with("Enigma Souls") {
            // The zone is on the button that leads back.
            let zone = m.items.get(39).and_then(|l| l.iter().find_map(|l| l.split_once('➜'))).map(|z| z.1.trim().to_owned()).unwrap_or_default();
            for (_, lines) in m.filled() {
                let Some(name) = lines[0].split_once("Enigma: ").map(|n| n.1.trim()) else { continue };
                let same: Vec<_> = SOULS.iter().filter(|o| o.1 == name).collect();
                let Some(known) = same.iter().find(|o| same.len() == 1 || zone.contains(o.0)) else { continue };
                c.book.tick("enigma", &soul(known), !lines.iter().any(|l| l.contains("Not completed yet")));
            }
        } else if m.title.starts_with("Hacking") && m.on("rift_kloon") {
            sheet.frames = hacking(&m.items);
        } else if m.title == "Hacked Terminal Color Picker" && m.on("rift_kloon") {
            let Some(at) = m.host.local_player().and_then(|p| p.entity().position(m.host)) else { return };
            let near = TERMINALS.iter().min_by(|a, b| diana::far(middle(a.2), at).total_cmp(&diana::far(middle(b.2), at)));
            if let Some((name, ..)) = near {
                sheet.frames = m.filled().filter(|(_, l)| l.iter().any(|l| l.contains(name))).map(|(n, _)| (n, 0x55_FF55)).collect();
            }
        } else if m.title == "Vermin Bin" {
            for line in m.items.get(13).into_iter().flatten() {
                if let Some((n, what)) = line.trim().strip_prefix("Vermin Bin: ").and_then(|l| l.split_once(' ')) && let Some(n) = number(n) {
                    c.book.put(&format!("bin.{}", what.trim()), n);
                }
            }
        } else if m.title == "Modifiers" {
            let lit = |n: usize| m.stacks.get(n).and_then(|s| s.as_ref()).is_some_and(|s| s.item().id(m.host).to_string().contains("lime"));
            // Collective makes each of them count.
            self.lasts = if lit(23) { 0.2 * (19..=25).filter(|n| lit(*n)).count() as f64 } else { 0.0 };
        } else if m.area == AREA && let Some(n) = m.items.iter().flatten().find_map(|l| number(l.strip_prefix("You have ")?.split_once(" Grubber Stack")?.0)) {
            c.book.put("burger", n);
        }
    }
    pub fn tip(&self, host: &dyn ClientHost, area: &str, book: &Book, held: &ItemStack) -> Vec<String> {
        if area != AREA || !on(host, "rift_motes") {
            return Vec::new();
        }
        let Some(each) = stack::tag(held).and_then(|t| stack::text(t, "id")).and_then(|id| motes(&id)) else { return Vec::new() };
        let (burger, count) = (book.num("burger"), f64::from(held.count()));
        let each = each * (1.0 + burger * 0.05);
        let more = if burger > 0.0 { format!(" §8(+{}%)", burger * 5.0) } else { String::new() };
        vec![if count > 1.0 { format!("§6Motes§7: §d{} §7({} x{count}){more}", long(each * count), long(each)) } else { format!("§6Motes§7: §d{}{more}", long(each)) }]
    }
}
fn soul((zone, name, _): &(&str, &str, Block)) -> String {
    format!("{zone}:{name}")
}
fn shield(block: &str) -> bool {
    block == "glass" || block == "diamond_block"
}
