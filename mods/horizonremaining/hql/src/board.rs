//! The scoreboard of the player's own, in the look of the mod Custom Scoreboard: its lines in the
//! order they choose, on a round-cornered panel at the right of the screen. What they say comes from
//! Hypixel's own scoreboard (`mixins/scoreboard.rs` hands it over and keeps it from showing), the
//! player list, and Hypixel's public page of the mayor.

use crate::calendar::EVENTS;
use crate::data::{brief, long, plain};
use crate::json::{Json, quoted};
use crate::paint::{self, Painter};
use crate::ui::{Action, World};
use mod_api::{DrawContext, Text, text::{TextContent, TextRelation}};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};
use crate::clock::Instant;

const FILE: &str = "scoreboard.json";
/// An empty line in the order.
const GAP: &str = "-";
/// What the scoreboard can show, and whether it does from the start; as Custom Scoreboard has them.
const LINES: [(&str, bool); 33] = [
    ("title", true),
    ("lobby", true),
    ("date", true),
    ("time", true),
    ("island", true),
    ("area", true),
    ("profile", true),
    ("purse", true),
    ("motes", true),
    ("bank", true),
    ("bits", true),
    ("copper", true),
    ("sowdust", true),
    ("gems", true),
    ("heat", true),
    ("cold", true),
    ("north_stars", true),
    ("soulflow", true),
    ("objective", true),
    ("slayer", true),
    ("events", true),
    ("powder", true),
    ("mithril", false),
    ("gemstone", false),
    ("glacite", false),
    ("essence", false),
    ("mayor", true),
    ("pet", true),
    ("level", false),
    ("forest", false),
    ("players", false),
    ("cookie", false),
    ("footer", true),
];
/// The lines an empty one comes before, from the start.
const APART: [&str; 4] = ["date", "purse", "objective", "footer"];

/// Hypixel's scoreboard as the game has it: its title and its lines from the top, with `§` codes.
#[derive(Clone, Debug, Default)]
pub struct Raw {
    pub title: String,
    pub rows: Vec<String>,
}
static RAW: Mutex<(Option<Instant>, Raw)> = Mutex::new((None, Raw { title: String::new(), rows: Vec::new() }));
/// Whether ours shows in its place.
static REPLACES: AtomicBool = AtomicBool::new(false);
/// What the menus said the player has, of powders and essences: the player list tells only of
/// those Hypixel's /widgets shows.
static WALLET: Mutex<std::collections::BTreeMap<String, u32>> = Mutex::new(std::collections::BTreeMap::new());
fn wallet() -> MutexGuard<'static, std::collections::BTreeMap<String, u32>> {
    WALLET.lock().unwrap_or_else(PoisonError::into_inner)
}
/// A menu said the player has `count` of `name`: "Mithril Powder", "Wither Essence".
pub fn holds(name: &str, count: u32) {
    wallet().insert(name.to_owned(), count);
}
fn raw() -> MutexGuard<'static, (Option<Instant>, Raw)> {
    RAW.lock().unwrap_or_else(PoisonError::into_inner)
}
pub fn replace(on: bool) {
    REPLACES.store(on, Relaxed);
}
pub fn replaces() -> bool {
    REPLACES.load(Relaxed)
}
/// Whether the player is in a run of the Catacombs, by the player list's `area` or a row of Hypixel's
/// scoreboard, which comes first: there it tells of the run itself, and stays as it is.
pub fn in_run(area: &str, rows: &[String]) -> bool {
    area.contains("Catacombs") || rows.iter().map(|r| plain(r)).any(|r| r.contains("The Catacombs (") && !r.contains("Queue"))
}
/// Whether it is time to hand the scoreboard over again.
pub fn due() -> bool {
    raw().0.is_none_or(|at| at.elapsed().as_millis() >= 100)
}
pub fn feed(title: String, rows: Vec<String>) {
    *raw() = (Some(Instant::now()), Raw { title, rows });
}
/// The last one, unless it has gone.
pub fn latest() -> Raw {
    let raw = raw();
    if raw.0.is_some_and(|at| at.elapsed().as_secs() < 2) { raw.1.clone() } else { Raw::default() }
}

/// Characters with their colour and whether they are bold, as text with `§` codes.
pub fn coded(chars: impl Iterator<Item = (char, Option<u32>, bool)>) -> String {
    let (mut out, mut last) = (String::new(), (None, false));
    for (c, colour, bold) in chars {
        if (colour, bold) != last {
            out.extend(['§', colour.map_or('f', |rgb| paint::code(rgb & 0xFF_FFFF))]);
            if bold {
                out.push_str("§l");
            }
            last = (colour, bold);
        }
        out.push(c);
    }
    out
}
/// A text of the game's as one line with `§` codes.
pub fn flat(text: &Text) -> String {
    fn walk(text: &Text, colour: char, out: &mut String) {
        const NAMES: [&str; 16] = [
            "black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray", "dark_gray", "blue", "green", "aqua", "red", "light_purple", "yellow", "white",
        ];
        let own = text.style.color.as_deref().and_then(|name| match name.strip_prefix('#') {
            Some(hex) => u32::from_str_radix(hex, 16).ok().map(paint::code),
            None => char::from_digit(NAMES.iter().position(|n| *n == name)? as u32, 16),
        });
        let colour = own.unwrap_or(colour);
        if let TextContent::Literal(line) = &text.content && !line.is_empty() {
            out.extend(['§', colour]);
            out.push_str(line);
        }
        text.visit_children(|child, of| {
            // What shows under the pointer isn't of the line.
            if !matches!(of, TextRelation::HoverText | TextRelation::HoverEntityName) {
                walk(child, colour, out);
            }
        });
    }
    let mut out = String::new();
    walk(text, 'f', &mut out);
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mayor {
    pub name: String,
    pub perks: Vec<String>,
    pub minister: Option<(String, String)>,
}
/// Hypixel's page of the elections, which needs no key.
pub const ELECTION: &str = "https://api.hypixel.net/v2/resources/skyblock/election";
pub fn mayor(body: &str) -> Option<Mayor> {
    let json = Json::parse(body)?;
    let mayor = json.get("mayor")?;
    let name = |json: &Json| json.get("name").and_then(Json::text).map(str::to_owned);
    let minister = mayor.get("minister").and_then(|m| Some((name(m)?, name(m.get("perk")?)?)));
    Some(Mayor { name: name(mayor)?, perks: mayor.get("perks").and_then(Json::list).unwrap_or_default().iter().filter_map(name).collect(), minister })
}
fn mayor_colour(name: &str) -> char {
    match name {
        "Aatrox" => '3',
        "Cole" | "Finnegan" => 'e',
        "Diana" => '2',
        "Diaz" => '6',
        "Foxy" | "Derpy" | "Jerry" => 'd',
        "Marina" => 'b',
        "Paul" => 'c',
        "Scorpius" => '5',
        "Aura" => 'b',
        _ => 'e',
    }
}
/// "3d, 13h", "2h, 5m"
fn lasts(seconds: u64) -> String {
    match (seconds / 86_400, seconds / 3600 % 24, seconds / 60 % 60) {
        (0, 0, m) => format!("{m}m"),
        (0, h, m) => format!("{h}h, {m}m"),
        (d, h, _) => format!("{d}d, {h}h"),
    }
}

/// All the lines are made of.
pub struct Facts<'a> {
    pub raw: &'a Raw,
    /// The player list, with `§` codes, and what is under it.
    pub tab: &'a [String],
    pub foot: &'a str,
    pub area: &'a str,
    pub mayor: Option<&'a Mayor>,
    pub unix: u64,
    /// The time to 24, numbers cut to "1.5M", the mayor's perks.
    pub day24: bool,
    pub small: bool,
    pub perks: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub centred: bool,
}

/// Which of ours a line of Hypixel's is.
fn kind(line: &str) -> &'static str {
    const STARTS: [(&str, &str); 14] = [
        ("⏣", "area"), ("ф", "area"), ("♲", "profile"), ("Ⓑ", "profile"), ("Purse:", "purse"), ("Piggy:", "purse"), ("Motes:", "motes"),
        ("Bits:", "bits"), ("Copper:", "copper"), ("Brass:", "copper"), ("Sowdust:", "sowdust"), ("North Stars:", "north_stars"), ("Heat:", "heat"), ("Cold:", "cold"),
    ];
    if line.ends_with("hypixel.net") {
        return "footer";
    }
    if let Some(start) = STARTS.iter().find(|s| line.starts_with(s.0)) {
        return start.1;
    }
    let mut words = line.split_whitespace();
    let first = words.next().unwrap_or("");
    if first.split('/').count() == 3 && first.split('/').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
        return "lobby";
    }
    if first.as_bytes().first().is_some_and(u8::is_ascii_digit) && first.contains(':') && (first.ends_with("am") || first.ends_with("pm")) {
        return "time";
    }
    let season = if matches!(first, "Early" | "Late") { words.next().unwrap_or("") } else { first };
    if matches!(season, "Spring" | "Summer" | "Autumn" | "Winter") && words.next().is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit())) {
        return "date";
    }
    if first == "☀" && line.contains("Stranded") {
        return "profile";
    }
    match line {
        "Objective" | "Quest" => "objective",
        "Slayer Quest" => "slayer",
        _ => "events",
    }
}
/// "1,234,567" as it is or as "1.2M".
fn amount(text: &str, small: bool) -> String {
    let text = text.trim();
    let n: Option<f64> = text.replace(',', "").parse().ok();
    match n {
        Some(n) if small && n >= 1000.0 => brief(n),
        _ => text.to_owned(),
    }
}
/// The rest of the line of the player list that starts with `key`.
fn listed(tab: &[String], key: &str) -> Option<String> {
    tab.iter().find_map(|line| plain(line).trim().strip_prefix(key).map(|rest| rest.trim().to_owned())).filter(|rest| !rest.is_empty())
}
/// The lines under the heading `key` of the player list, which are set in.
pub fn under<'a>(tab: &'a [String], key: &str) -> Vec<&'a str> {
    let after = tab.iter().skip_while(|line| plain(line).trim() != key).skip(1);
    after.take_while(|line| plain(line).starts_with(' ') && !plain(line).trim().is_empty()).map(|line| line.trim()).collect()
}

impl Facts<'_> {
    /// The lines of Hypixel's that are `wanted`; those under a heading go with it.
    fn rows(&self, wanted: &str) -> Vec<&str> {
        let (mut out, mut heading) = (Vec::new(), None);
        for row in &self.raw.rows {
            let clean = plain(row);
            let clean = clean.trim();
            if clean.is_empty() {
                heading = None;
                continue;
            }
            let mut kind = kind(clean);
            match (kind, heading) {
                ("objective" | "slayer", _) => heading = Some(kind),
                ("events", Some(over)) => kind = over,
                _ => heading = None,
            }
            if kind == wanted {
                out.push(row.trim());
            }
        }
        out
    }
    /// A number with its name before it.
    fn counted(&self, id: &str, colour: char) -> Vec<String> {
        self.rows(id).first().and_then(|row| {
            let row = plain(row);
            let (name, rest) = row.trim().split_once(':').map(|(n, r)| (n.to_owned(), r.trim().to_owned()))?;
            // "1,234 (+12)"
            let (n, gain) = rest.split_once(' ').unwrap_or((&rest, ""));
            let gain = if gain.is_empty() { String::new() } else { format!(" §e{}", gain.trim()) };
            Some(format!("§f{name}: §{colour}{}{gain}", amount(n, self.small)))
        }).into_iter().collect()
    }
    fn of_list(&self, name: &str, key: &str, colour: char) -> Vec<String> {
        let parts = |rest: String| rest.split('/').map(|n| format!("§{colour}{}", amount(n, self.small))).collect::<Vec<_>>().join("§7/");
        listed(self.tab, key).map(|rest| format!("§f{name}: {}", parts(rest))).into_iter().collect()
    }
    fn line(&self, id: &str) -> Vec<String> {
        let as_is = |id: &str| self.rows(id).into_iter().map(str::to_owned).collect::<Vec<_>>();
        match id {
            "title" => Some(self.raw.title.trim().to_owned()).filter(|t| !plain(t).trim().is_empty()).into_iter().collect(),
            "footer" => as_is("footer").into_iter().map(|line| format!("§e{}", plain(&line))).collect(),
            "lobby" => as_is("lobby").iter().map(|line| {
                let line = plain(line);
                let (date, code) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
                // "12/23/26" with its whole year.
                let year = date.rfind('/').filter(|at| date.len() - at == 3);
                let date = year.map_or(date.to_owned(), |at| format!("{}/20{}", &date[..at], &date[at + 1..]));
                format!("§7{date} §8{}", code.trim())
            }).collect(),
            "date" => as_is("date").iter().map(|line| {
                let line = plain(line);
                let colour = [("Spring", 'a'), ("Summer", 'e'), ("Autumn", '6')].iter().find(|s| line.contains(s.0)).map_or('b', |s| s.1);
                format!("§{colour}{}", line.trim())
            }).collect(),
            "time" => as_is("time").iter().map(|line| self.time(&plain(line))).collect(),
            "island" => Some(self.area).filter(|a| !a.is_empty()).map(|a| format!("§7㋖ §a{a}")).into_iter().collect(),
            "profile" => {
                let own = as_is("profile");
                if own.is_empty() && !self.raw.rows.is_empty() { vec!["§eNormal".into()] } else { own }
            }
            "purse" => self.counted("purse", '6'),
            "motes" => self.counted("motes", 'd'),
            "bits" => self.counted("bits", 'b'),
            "copper" => self.counted("copper", 'c'),
            "sowdust" => self.counted("sowdust", '2'),
            "heat" => self.counted("heat", 'c'),
            "cold" => self.counted("cold", 'b'),
            "north_stars" => self.counted("north_stars", 'd'),
            "bank" => self.of_list("Bank", "Bank:", '6'),
            "gems" => self.of_list("Gems", "Gems:", 'a'),
            "soulflow" => self.of_list("Soulflow", "Soulflow:", '3'),
            "level" => self.of_list("SB Level", "SB Level:", 'b'),
            "players" => {
                let count = self.tab.iter().find_map(|line| plain(line).trim().strip_prefix("Players (")?.strip_suffix(')').map(str::to_owned));
                count.map(|n| format!("§fPlayers: §a{n}")).into_iter().collect()
            }
            "cookie" => {
                let foot = plain(self.foot);
                let left = foot.split_once("Cookie Buff").and_then(|f| f.1.trim_start().lines().next().map(|l| l.trim().to_owned()));
                left.filter(|l| !l.is_empty()).map(|left| {
                    let on = !left.to_lowercase().starts_with("not active");
                    format!("§dCookie Buff: {}", if on { format!("§f{left}") } else { "§cNot active".into() })
                }).into_iter().collect()
            }
            "forest" => {
                // The player list tells of the whispers where they are gained, their menu everywhere.
                let (whispers, level) = crate::woods::heart();
                let whispers = listed(self.tab, "Forest Whispers:").or(whispers.map(|n| n.to_string()));
                let whispers = whispers.map(|n| format!("§fForest Whispers: §3{}", amount(&n, self.small)));
                whispers.into_iter().chain(level.map(|n| format!("§fHotF: §2{n}"))).collect()
            }
            "powder" => self.powder(),
            "mithril" => self.dust("Mithril", '2'),
            "gemstone" => self.dust("Gemstone", 'd'),
            "glacite" => self.dust("Glacite", 'b'),
            "essence" => self.essence(),
            "pet" => self.pet(),
            "mayor" => self.mayor(),
            _ => as_is(id),
        }
    }
    fn time(&self, line: &str) -> String {
        let mut words = line.split_whitespace();
        let clock = words.next().unwrap_or("");
        let (digits, half) = clock.split_at(clock.len().saturating_sub(2));
        let (hour, minute) = digits.split_once(':').unwrap_or((digits, "00"));
        let hour: u32 = hour.parse().unwrap_or(0);
        let real = hour % 12 + if half == "pm" { 12 } else { 0 };
        let said = if self.day24 { format!("{real:02}:{minute}") } else { format!("{hour:02}:{minute}{half}") };
        // SkyBlock's day goes from six to seven in the evening.
        let sign = if (6..19).contains(&real) { "§e☀" } else { "§b☽" };
        format!("§7{said} {sign}")
    }
    fn powder(&self) -> Vec<String> {
        const KINDS: [(&str, char); 5] = [("Mithril", '2'), ("Gemstone", 'd'), ("Glacite", 'b'), ("Forest", '3'), ("Desert", '6')];
        for (heading, title) in [("Powders:", "Powder"), ("Whispers:", "Whispers"), ("Forest Whispers:", "Whispers")] {
            let found: Vec<_> = under(self.tab, heading).iter().filter_map(|line| {
                let line = plain(line);
                let (name, n) = line.trim().split_once(':')?;
                let (name, colour) = KINDS.iter().find(|k| name.starts_with(k.0))?;
                Some(format!("§7 - §{colour}{name}: {}", amount(n, self.small)))
            }).collect();
            if !found.is_empty() {
                return std::iter::once(format!("§9{title}")).chain(found).collect();
            }
        }
        Vec::new()
    }
    /// One of the powders: as the player list has it, else as the Heart of the Mountain last did.
    fn dust(&self, name: &str, colour: char) -> Vec<String> {
        let list = under(self.tab, "Powders:");
        let told = list.iter().find_map(|line| plain(line).trim().strip_prefix(name)?.split_once(':').map(|n| n.1.trim().to_owned()));
        let label = format!("{name} Powder");
        let count = told.or_else(|| wallet().get(&label).map(|n| long(f64::from(*n))));
        count.map(|n| format!("§f{label}: §{colour}{}", amount(&n, self.small))).into_iter().collect()
    }
    /// The essences: those of the player list, else those the shops told of.
    fn essence(&self) -> Vec<String> {
        let mut all: Vec<_> = under(self.tab, "Essence:").iter().filter_map(|line| {
            let line = plain(line);
            let (name, n) = line.trim().split_once(':')?;
            n.trim().starts_with(|c: char| c.is_ascii_digit()).then(|| (name.trim().to_owned(), n.trim().to_owned()))
        }).collect();
        if all.is_empty() {
            all = wallet().iter().filter_map(|(name, n)| Some((name.strip_suffix(" Essence")?.to_owned(), long(f64::from(*n))))).collect();
        }
        if all.is_empty() {
            return Vec::new();
        }
        std::iter::once("§dEssence".to_owned()).chain(all.into_iter().map(|(name, n)| format!("§7 - §d{name}: {}", amount(&n, self.small)))).collect()
    }
    fn pet(&self) -> Vec<String> {
        let lines = under(self.tab, "Pet:");
        let Some(first) = lines.first() else { return Vec::new() };
        // "§7[Lvl 87] §6Golden Dragon"
        let (level, name) = first.split_once("] ").map_or(("", *first), |(l, n)| (l, n));
        let level = plain(level).trim().trim_start_matches("[Lvl ").to_owned();
        let rest = lines.get(1).map(|l| plain(l)).unwrap_or_default();
        let mut out = vec![format!("§fPet: {}", name.trim())];
        if rest.contains("MAX LEVEL") {
            out.push("§a MAX".into());
        } else if !level.is_empty() {
            let part = rest.split_once('(').and_then(|r| r.1.split(')').next()).map(|p| format!(" ({p})")).unwrap_or_default();
            out.push(format!("§e Lvl. {level}{part}"));
        }
        out
    }
    fn mayor(&self) -> Vec<String> {
        let Some(mayor) = self.mayor.filter(|_| self.area != crate::places::RIFT) else { return Vec::new() };
        let left = EVENTS.iter().find(|e| e.key == "pop_mayor").map_or(0, |e| e.left(self.unix));
        let colour = mayor_colour(&mayor.name);
        let mut out = vec![format!("§{colour}{} §7(§e{}§7)", mayor.name, lasts(left))];
        if self.perks {
            out.extend(mayor.perks.iter().map(|perk| format!("§7 - §{colour}{perk}")));
        }
        if let Some((name, perk)) = &mayor.minister {
            let colour = mayor_colour(name);
            out.push(format!("§{colour}{name}"));
            if self.perks {
                out.push(format!("§7 - §{colour}{perk}"));
            }
        }
        out
    }
}
/// The scoreboard of `order`, whose empty lines never follow each other nor start or end it.
fn compose(facts: &Facts<'_>, order: &[Entry]) -> Vec<Line> {
    if facts.raw.rows.is_empty() {
        return Vec::new();
    }
    let (mut out, mut gap) = (Vec::<Line>::new(), false);
    for entry in order.iter().filter(|e| e.on) {
        if entry.id == GAP {
            gap = true;
            continue;
        }
        let centred = matches!(entry.id, "title" | "footer");
        for text in facts.line(entry.id) {
            if std::mem::take(&mut gap) && !out.is_empty() {
                out.push(Line { text: String::new(), centred: false });
            }
            out.push(Line { text, centred });
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Entry {
    id: &'static str,
    on: bool,
}
fn home() -> Vec<Entry> {
    LINES.iter().flat_map(|&(id, on)| {
        let gap = APART.contains(&id).then_some(Entry { id: GAP, on: true });
        gap.into_iter().chain([Entry { id, on }])
    }).collect()
}
/// What the controls of the list do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Up(usize),
    Down(usize),
    /// Takes a line, which then follows the pointer.
    Hold(usize),
    /// Shows or hides a line; takes an empty one away.
    Flip(usize),
    Gap,
    Reset,
}
pub struct Board {
    order: Vec<Entry>,
    read: bool,
    pub lines: Vec<Line>,
    pub mayor: Option<Mayor>,
    /// The panel.
    pub back: bool,
    /// The line that follows the pointer, and where the list of them starts.
    held: Option<usize>,
    top: std::cell::Cell<f32>,
}
impl Default for Board {
    fn default() -> Self {
        Self { order: home(), read: false, lines: Vec::new(), mayor: None, back: true, held: None, top: Default::default() }
    }
}
/// How far the text is from the edge, and how round the corners are.
const PAD: f32 = 5.0;
const ROUND: f32 = 5.0;
const BACK: u32 = 0x5500_0000;
/// How far a round corner takes row `y` in, on a box `h` high.
fn inset(y: f32, h: f32) -> f32 {
    let from = y.min(h - 1.0 - y);
    if from >= ROUND { 0.0 } else { (ROUND - (ROUND * ROUND - (ROUND - from - 0.5).powi(2)).max(0.0).sqrt()).round() }
}
/// How wide a line is drawn: a bold letter takes one pixel more.
fn wide(line: &str, width: &dyn Fn(&str) -> f32) -> f32 {
    paint::spans(line).iter().map(|s| width(&s.text) + if s.marks[0] { s.text.chars().count() as f32 } else { 0.0 }).sum()
}
fn write(draw: &mut dyn DrawContext, line: &str, [mut x, y]: [f32; 2]) {
    for span in paint::spans(line) {
        let colour = 0xFF00_0000 | span.rgb;
        if !span.marks[0] {
            draw.text(&span.text, [x, y], colour, true);
            x += draw.text_width(&span.text);
            continue;
        }
        // As the game makes its bold: each letter twice, a pixel apart.
        for c in span.text.chars() {
            let c = c.to_string();
            draw.text(&c, [x, y], colour, true);
            draw.text(&c, [x + 1.0, y], colour, true);
            x += draw.text_width(&c) + 1.0;
        }
    }
}
impl Board {
    pub fn load(&mut self, world: &dyn World) {
        if std::mem::replace(&mut self.read, true) {
            return;
        }
        let kept = world.load(FILE).and_then(|text| Json::parse(&text));
        let Some(list) = kept.as_ref().and_then(Json::list) else { return };
        let mut order: Vec<Entry> = list.iter().filter_map(Json::text).filter_map(|word| {
            let (id, on) = word.strip_prefix('!').map_or((word, true), |id| (id, false));
            let id = if id == GAP { GAP } else { LINES.iter().find(|l| l.0 == id)?.0 };
            Some(Entry { id, on })
        }).collect();
        // Those a later version brought: over the server's name, where it was the last to show.
        let footer = order.iter().rposition(|e| e.on).filter(|n| order[*n].id == "footer");
        let at = footer.map_or(order.len(), |n| if n > 0 && order[n - 1].id == GAP { n - 1 } else { n });
        let more: Vec<_> = LINES.iter().filter(|l| !list.iter().filter_map(Json::text).any(|w| w.trim_start_matches('!') == l.0)).map(|&(id, on)| Entry { id, on }).collect();
        order.splice(at..at, more);
        self.order = order;
    }
    pub fn change(&mut self, world: &dyn World, what: Change) {
        self.load(world);
        let last = self.order.len().saturating_sub(1);
        match what {
            Change::Hold(n) => {
                self.held = Some(n.min(last));
                return;
            }
            // Past the next one that shows.
            Change::Up(n) if n <= last => {
                if let Some(to) = (0..n).rfind(|m| self.order[*m].on) {
                    self.shift(n, to);
                }
            }
            Change::Down(n) if n < last => {
                if let Some(to) = (n + 1..=last).find(|m| self.order[*m].on) {
                    self.shift(n, to);
                }
            }
            Change::Flip(n) if n <= last => {
                if self.order[n].id == GAP {
                    self.order.remove(n);
                } else {
                    self.order[n].on = !self.order[n].on;
                }
            }
            Change::Gap => self.order.insert(0, Entry { id: GAP, on: true }),
            Change::Reset => self.order = home(),
            _ => {}
        }
        self.save(world);
    }
    fn shift(&mut self, from: usize, to: usize) {
        let entry = self.order.remove(from);
        self.order.insert(to, entry);
    }
    pub fn holds(&self) -> bool {
        self.held.is_some()
    }
    pub fn release(&mut self) {
        self.held = None;
    }
    /// The line held goes where the pointer is, and the others make room.
    pub fn drag(&mut self, world: &dyn World, y: f32) {
        let Some(from) = self.held else { return };
        // Those left out are not on the list.
        let shown: Vec<_> = (0..self.order.len()).filter(|n| self.order[*n].on).collect();
        let at = (((y - self.top.get()) / STEP).max(0.0) as usize).min(shown.len().saturating_sub(1));
        let Some(&to) = shown.get(at) else { return };
        if from != to && from < self.order.len() {
            self.shift(from, to);
            self.held = Some(to);
            self.save(world);
        }
    }
    fn save(&self, world: &dyn World) {
        let words: Vec<_> = self.order.iter().map(|e| quoted(&format!("{}{}", if e.on { "" } else { "!" }, e.id))).collect();
        world.keep(FILE, &format!("[{}]", words.join(",")));
    }
    /// The lines there are, in their order: which it is, "" for an empty one, and whether it shows.
    pub fn entries(&self) -> impl Iterator<Item = (&'static str, bool)> {
        self.order.iter().map(|e| (if e.id == GAP { "" } else { e.id }, e.on))
    }
    pub fn compose(&mut self, world: &dyn World, facts: &Facts<'_>) {
        self.load(world);
        self.lines = compose(facts, &self.order);
    }
    fn margin(&self) -> f32 {
        if self.back { PAD } else { 1.0 }
    }
    pub fn size(&self, lines: &[Line], width: &dyn Fn(&str) -> f32) -> [f32; 2] {
        if lines.is_empty() {
            return [0.0; 2];
        }
        let most = lines.iter().map(|l| wide(&l.text, width)).fold(0.0, f32::max);
        [most.ceil() + 2.0 * self.margin(), lines.len() as f32 * 9.0 + 2.0 * self.margin()]
    }
    /// `lines` in a panel at `x`, `y`, as wide and high as `size` said.
    pub fn draw(&self, lines: &[Line], draw: &mut dyn DrawContext, [x, y]: [f32; 2], [w, h]: [f32; 2]) {
        if lines.is_empty() {
            return;
        }
        if self.back {
            panel(draw, [x, y], [w, h]);
        }
        let pad = self.margin();
        for (n, line) in lines.iter().enumerate() {
            let left = if line.centred { ((w - 2.0 * pad - wide(&line.text, &|t| draw.text_width(t))) / 2.0).floor() } else { 0.0 };
            write(draw, &line.text, [x + pad + left, y + pad + n as f32 * 9.0]);
        }
    }
    /// What it may look like, for the editor.
    pub fn sample() -> Vec<Line> {
        let raw = Raw {
            title: "§e§lSKYBLOCK".into(),
            rows: ["§712/23/26 §8m1024F", "", "§fEarly Autumn 19th", "§712:00pm §e☀", "§7⏣ §aYour Island", "", "§fPurse: §68,152,071", "§fBits: §b234,470", "", "§fObjective", "§eTalk to Jerry", "", "§ewww.hypixel.net"].map(str::to_owned).into(),
        };
        let tab = ["Bank: 197M", "Gems: 160", "Soulflow: 155,645"].map(str::to_owned);
        compose(&Facts { raw: &raw, tab: &tab, foot: "", area: "Private Island", mayor: None, unix: 0, day24: false, small: false, perks: true }, &home())
    }
}
fn panel(draw: &mut dyn DrawContext, [x, y]: [f32; 2], [w, h]: [f32; 2]) {
    // Rows that are alike go in one box.
    let mut row = 0.0;
    while row < h {
        let tall = if row == ROUND && h > 2.0 * ROUND { h - 2.0 * ROUND } else { 1.0 };
        let side = inset(row, h);
        draw.fill([x + side, y + row, w - 2.0 * side, tall], BACK);
        row += tall;
    }
}
/// How far apart the lines of the list are.
const STEP: f32 = 18.0;
/// The list of the lines that show, each with its controls, in the settings at `x`, `y`; where it ends.
pub fn draw_list(p: &mut Painter<'_, Action>, world: &dyn World, board: &Board, [x, y, w]: [f32; 3], button: &dyn Fn(&mut Painter<'_, Action>, paint::Rect, &str, bool, Action), grip: &dyn Fn(&mut Painter<'_, Action>, paint::Rect, Action), shows: &dyn Fn(f32) -> bool) -> f32 {
    board.top.set(y);
    let mut top = y;
    for (n, (id, _)) in board.entries().enumerate().filter(|(_, e)| e.1) {
        if shows(top) {
            let (held, handle) = (board.held == Some(n), [x, top, w - 57.0, 16.0]);
            if held {
                p.framed([x, top, w, 16.0], paint::ORANGE, paint::RAISED);
            } else {
                p.fill([x, top, w, 16.0], 0x4000_0000);
            }
            // Two rows of dots: it can be taken.
            let ink = if held || (!board.holds() && p.hover(handle)) { paint::ORANGE } else { paint::FAINT };
            for dot in 0..6 {
                p.fill([x + 5.0 + (dot % 2) as f32 * 3.0, top + 4.0 + (dot / 2) as f32 * 3.0, 2.0, 2.0], ink);
            }
            grip(p, handle, Action::Board(Change::Hold(n)));
            let label = if id.is_empty() { world.say("hql.board.gap") } else { world.say(&format!("hql.board.{id}")) };
            let label = p.fit(&label, w - 73.0);
            p.text(&label, x + 16.0, top + 4.0, if id.is_empty() { paint::FAINT } else { paint::WHITE });
            button(p, [x + w - 53.0, top + 1.0, 15.0, 14.0], "▲", false, Action::Board(Change::Up(n)));
            button(p, [x + w - 37.0, top + 1.0, 15.0, 14.0], "▼", false, Action::Board(Change::Down(n)));
            button(p, [x + w - 19.0, top + 1.0, 15.0, 14.0], "x", false, Action::Board(Change::Flip(n)));
        }
        top += STEP;
    }
    top
}

#[cfg(test)]
pub fn order(facts: &Facts<'_>) -> Vec<Line> {
    compose(facts, &home())
}
