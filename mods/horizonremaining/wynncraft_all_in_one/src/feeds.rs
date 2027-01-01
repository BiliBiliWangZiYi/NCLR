//! What the tab list, boss bars, chat and floating labels say, in plain Rust. The wordings are
//! those Wynntils' models know.
use crate::items;
use crate::quest::Body;

const MINUTE: u64 = 60_000;

/// A class resource Wynncraft shows as a boss bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Gauge {
    pub name: &'static str,
    pub value: String,
    /// None where the boss bar's own progress says how full it is.
    pub share: Option<f32>,
    pub colour: u32,
}

const GAUGES: [(&str, u32); 9] = [
    ("Blood Pool", 0xFFFF_0000),
    ("Commander", 0xFF50_B050),
    ("Corrupted", 0xFFB2_00FF),
    ("Distortion", 0xFFB0_80E0),
    ("Focus", 0xFFFF_FF00),
    ("Holy Power", 0xFF00_CCCC),
    ("Mana Bank", 0xFF00_E9FF),
    ("Mirror Image", 0xFFB2_00FF),
    ("On the Brink", 0xFFFF_0000),
];

impl Gauge {
    /// What stands over the bar, with Wynntils' sign for the ability between the two numbers.
    pub fn label(&self) -> String {
        const SIGNS: [(&str, &str); 5] =
            [("Blood Pool", "⚕"), ("Corrupted", "☠"), ("Focus", "➶"), ("Holy Power", "🗲"), ("Mana Bank", "☄")];
        let sign = SIGNS.iter().find(|(name, _)| *name == self.name).map(|(_, sign)| sign);
        let numbers = self.value.split_once('/').or_else(|| self.value.strip_suffix('%').map(|now| (now, "100")));
        match (sign, numbers) {
            (Some(sign), Some((now, most))) => format!("{now} {sign} {most}"),
            _ if self.value.contains(self.name) || self.name == "Mantra" => self.value.clone(),
            _ => format!("{} {}", self.name, self.value).trim_end().to_owned(),
        }
    }
}

/// `coded` is the bar's title with its colour codes, which tell a spent clone from a ready one.
pub fn gauge(coded: &str) -> Option<Gauge> {
    let line = clean(coded);
    let make = |name, value: &str, share, colour| Some(Gauge { name, value: value.to_owned(), share, colour });
    if let Some(count) = before(&line, " Nightcloak Knives").and_then(|n| n.parse::<u32>().ok()) {
        return make("Nightcloak Knives", &count.to_string(), None, 0xFFB0_60D0);
    }
    if let Some(count) = before(&line, " Momentum").and_then(|n| n.parse::<u32>().ok()) {
        let full = line.ends_with("[MAX]");
        return make("Momentum", &if full { format!("{count} max") } else { count.to_string() }, full.then_some(1.0), 0xFFE0_E0E0);
    }
    if let Some(rest) = line.strip_prefix("10s Healed: ") {
        let healed = rest.split(' ').next()?;
        let orbs = coded.matches('⏺').count();
        let lit = lit(coded, '⏺', '7');
        return make("Ophanim", &format!("{healed}  {lit}/{orbs}"), share(lit as f32, orbs as f32), 0xFF60_D0D0);
    }
    if line.contains("Lunatic +") && line.contains("Fanatic +") {
        return make("Mantra", &line, None, 0xFFF0_70A0);
    }
    if line == "Forming a New Sun..." {
        return make("New Sun", "", None, 0xFFE8_6030);
    }
    let (name, colour) = GAUGES.iter().find(|(name, _)| line.starts_with(name))?;
    let value = line[name.len()..].trim_matches(|c: char| ": []".contains(c));
    if *name == "Mirror Image" {
        let all = coded.matches('\u{E040}').count();
        let lit = lit(coded, '\u{E040}', '7');
        return make(name, &format!("{lit}/{all}"), share(lit as f32, all as f32), *colour);
    }
    let part = if let Some(percent) = value.strip_suffix('%') {
        share(percent.parse().ok()?, 100.0)
    } else if let Some((now, max)) = value.split_once('/') {
        share(now.parse().ok()?, max.parse().ok()?)
    } else {
        value.trim_end_matches('s').parse::<u32>().ok()?;
        None
    };
    make(name, value, part, *colour)
}

fn share(now: f32, max: f32) -> Option<f32> {
    (max > 0.0).then(|| (now / max).clamp(0.0, 1.0))
}

/// How many of `mark` are in another colour than `spent`.
fn lit(coded: &str, mark: char, spent: char) -> usize {
    let mut colour = 'r';
    let mut count = 0;
    let mut chars = coded.chars();
    while let Some(c) = chars.next() {
        match c {
            '§' => colour = chars.next().unwrap_or('r'),
            c if c == mark && colour != spent => count += 1,
            _ => {}
        }
    }
    count
}

fn before<'a>(line: &'a str, end: &str) -> Option<&'a str> {
    line.find(end).map(|at| &line[..at])
}

/// `1.5m` and the like.
pub fn amount(text: &str) -> Option<f64> {
    let (digits, times) = match text.chars().last()? {
        'k' => (&text[..text.len() - 1], 1e3),
        'm' => (&text[..text.len() - 1], 1e6),
        'b' => (&text[..text.len() - 1], 1e9),
        _ => (text, 1.0),
    };
    let digits = digits.replace(',', "");
    digits.starts_with(|c: char| c.is_ascii_digit()).then(|| digits.parse::<f64>().ok())?.map(|v| v * times)
}

/// What one of the player's trades sells: how many are gone, of how many, and the price of each.
pub fn sale(lore: &[String]) -> Option<[u64; 3]> {
    let first = clean(lore.first()?);
    let (state, rest) = first.split_once(" - Sold ")?;
    if !["Pending", "Fulfilled"].iter().any(|word| state.ends_with(word)) {
        return None;
    }
    let (gone, all) = rest.split(' ').next()?.split_once('/')?;
    // `clean` drops the currency signs, so only the colour codes go here.
    let line = lore.iter().map(|line| bare(line)).find(|line| line.contains("each") && line.contains('('))?;
    let (_, inner) = line.split_once('(')?;
    let mut each = 0.0;
    for part in inner.split_once(')')?.0.split_whitespace() {
        let end = part.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(part.len());
        let unit = match &part[end..] {
            "stx" => 262_144.0,
            "¼" | "¼²" => 4096.0,
            "²½" => 64.0,
            "²" => 1.0,
            _ => continue,
        };
        each += part[..end].parse::<f64>().ok()? * unit;
    }
    Some([gone.parse().ok()?, all.parse().ok()?, each as u64])
}

/// Experience from each level to the next, as Wynntils' CombatXpModel lists it.
const LEVEL_NEEDS: [u32; 119] = [
    150, 320, 520, 730, 950, 1_060, 1_260, 1_300, 1_500, 1_850, 2_110, 2_400,
    2_760, 3_010, 3_380, 3_810, 4_200, 4_790, 5_490, 5_730, 6_310, 6_820, 7_750, 8_450,
    9_700, 10_500, 12_000, 13_700, 15_400, 16_600, 18_800, 21_200, 24_000, 25_200, 28_400, 30_000,
    33_500, 35_000, 39_000, 43_000, 48_000, 57_300, 63_500, 75_000, 83_000, 92_000, 101_000, 119_000,
    131_000, 145_000, 160_000, 185_000, 205_000, 225_000, 246_000, 285_000, 313_000, 340_000, 375_000, 432_200,
    472_300, 515_800, 562_800, 613_700, 668_600, 728_000, 792_000, 860_000, 935_000, 1_040_400, 1_154_400, 1_282_600,
    1_414_800, 1_567_500, 1_730_400, 1_837_000, 1_954_800, 2_077_600, 2_194_400, 2_325_600, 2_455_000, 2_645_000, 2_845_000, 3_141_100,
    3_404_710, 3_782_160, 4_151_400, 4_604_100, 5_057_300, 5_533_840, 6_087_120, 6_685_120, 7_352_800, 8_080_800, 8_725_600, 9_578_400,
    10_545_600, 11_585_600, 12_740_000, 14_418_250, 16_280_000, 21_196_500, 23_315_500, 25_649_000, 28_213_900, 31_035_290, 34_138_820, 37_552_700,
    41_307_970, 45_438_770, 49_982_640, 54_980_910, 60_479_000, 66_526_900, 73_179_590, 80_497_550, 88_547_300, 97_402_030, 107_142_240,
];

pub fn level_needs(level: u32) -> Option<f64> {
    LEVEL_NEEDS.get(level.checked_sub(1)? as usize).map(|need| f64::from(*need))
}

pub fn short(value: f64) -> String {
    match value {
        v if v >= 1e9 => format!("{:.2}b", v / 1e9),
        v if v >= 1e6 => format!("{:.2}m", v / 1e6),
        v if v >= 1e4 => format!("{:.1}k", v / 1e3),
        v => format!("{v:.0}"),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mob {
    pub name: String,
    pub health: f64,
}

/// `Name - 1234❤ - …`, the bar of the mob last hit.
pub fn mob(coded: &str) -> Option<Mob> {
    let bare = bare(coded);
    let (left, _) = bare.split_once('❤')?;
    let (name, health) = left.rsplit_once(" - ")?;
    let name = clean(name);
    Some(Mob { health: amount(health.trim())?, name: (!name.is_empty() && !name.contains('[')).then_some(name)? })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tower {
    pub place: String,
    /// Health with the defence counted in.
    pub health: f64,
    pub hits: [f64; 2],
}

/// `[TAG] Place Tower - ❤ 100000 (50%) - ☠ 1000-1500 (0.5x)`
pub fn tower(coded: &str) -> Option<Tower> {
    let line = bare(coded);
    let (head, rest) = line.trim().split_once(" Tower - ")?;
    let place = head.strip_prefix('[')?.split_once("] ")?.1.to_owned();
    let (guard, attack) = rest.split_once(" - ")?;
    let (health, defence) = guard.split_once(" (")?;
    let health = amount(health.split_whitespace().last()?)?;
    let defence: f64 = defence.trim_end_matches(')').trim_end_matches('%').parse().ok()?;
    let (range, speed) = attack.split_once(" (")?;
    let (low, high) = range.split_whitespace().last()?.split_once('-')?;
    let speed: f64 = speed.trim_end_matches(')').trim_end_matches('x').parse().ok()?;
    let left = (1.0 - defence / 100.0).max(0.0001);
    Some(Tower { place, health: health / left, hits: [amount(low)? * speed, amount(high)? * speed] })
}

pub fn clean(coded: &str) -> String {
    items::clean(&bare(coded))
}

/// The text without colour codes, signs kept. Wynncraft writes codes into texts that have styles too.
pub fn bare(coded: &str) -> String {
    let mut out = String::new();
    let mut chars = coded.chars();
    while let Some(c) = chars.next() {
        if c != '§' {
            out.push(c);
        } else if chars.next() == Some('#') {
            chars.by_ref().nth(7);
        }
    }
    out
}

/// The boss bar behind Wynncraft's death screen: three signs and nothing else.
pub fn is_death(coded: &str) -> bool {
    bare(coded) == "\u{E000}\u{E002}\u{E000}"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    CombatXp,
    Dungeon,
    Loot,
    ProfessionSpeed,
    ProfessionXp,
    LootChest,
}

impl Kind {
    fn named(name: &str) -> Option<Self> {
        Some(match name.strip_prefix("Double ").unwrap_or(name) {
            "Combat Experience" | "Combat XP" => Self::CombatXp,
            "Dungeon" | "Free Dungeon Entry" => Self::Dungeon,
            "Loot" => Self::Loot,
            "Profession Speed" => Self::ProfessionSpeed,
            "Profession Experience" | "Profession XP" => Self::ProfessionXp,
            "Loot Chest" | "More Chest Loot" => Self::LootChest,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::CombatXp => "Combat XP",
            Self::Dungeon => "Dungeon",
            Self::Loot => "Loot",
            Self::ProfessionSpeed => "Profession Speed",
            Self::ProfessionXp => "Profession XP",
            Self::LootChest => "Loot Chest",
        }
    }
    fn lasts(self) -> u64 {
        match self {
            Self::Dungeon | Self::ProfessionSpeed => 10 * MINUTE,
            _ => 20 * MINUTE,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bomb {
    pub kind: Kind,
    pub world: String,
    pub until: u64,
    pub heard: u64,
}

#[derive(Default)]
pub struct Bombs(pub Vec<Bomb>);

impl Bombs {
    /// Reads a chat line. A player's own words follow a name and a colon, which no bell has.
    pub fn hear(&mut self, message: &str, world: &str, now: u64) -> bool {
        let line = clean(message);
        if line.contains(':') {
            return false;
        }
        if let Some(kind) = before(&line, " Bomb has expired!").and_then(Kind::named) {
            self.0.retain(|b| b.kind != kind || b.world != world);
            return false;
        }
        if let Some((_, thrown)) = line.split_once(" has thrown a") {
            let Some((name, place)) = thrown.trim_start_matches('n').trim_start().split_once(" Bomb on ") else {
                return false;
            };
            let Some(kind) = Kind::named(name) else { return false };
            self.add(Bomb { kind, world: place.trim().to_owned(), until: now + kind.lasts(), heard: now });
            return true;
        }
        if let Some(kind) = line.strip_suffix(" Bomb").and_then(Kind::named) {
            self.add(Bomb { kind, world: world.to_owned(), until: now + kind.lasts(), heard: now });
        }
        false
    }

    /// `Combat XP from Name [12m]`, the boss bar of a bomb on this world.
    pub fn see(&mut self, title: &str, world: &str, now: u64) {
        let line = clean(title);
        let Some((name, rest)) = line.split_once(" from ") else { return };
        let Some((_, left)) = rest.rsplit_once('[') else { return };
        let left = left.trim_end_matches(']');
        let Some(kind) = Kind::named(name) else { return };
        let (number, unit) = left.split_at(left.len().saturating_sub(1));
        let Ok(number) = number.parse::<u64>() else { return };
        let lasts = if unit == "m" { number * MINUTE } else { number * 1000 };
        // The bar repeats what a bell already told.
        let heard = self.0.iter().find(|b| b.kind == kind && b.world == world).map_or(now, |b| b.heard);
        self.add(Bomb { kind, world: world.to_owned(), until: now + lasts.min(60 * MINUTE), heard });
    }

    /// The bomb last heard of with time left, as told to others.
    pub fn relay(&self, now: u64) -> Option<String> {
        let bomb = self.0.iter().filter(|b| b.until > now).max_by_key(|b| b.heard)?;
        let left = (bomb.until - now) / 1000;
        Some(format!("{} bomb on {} with {}m {}s remaining", bomb.kind.name(), bomb.world, left / 60, left % 60))
    }

    fn add(&mut self, bomb: Bomb) {
        self.0.retain(|b| b.kind != bomb.kind || b.world != bomb.world);
        self.0.push(bomb);
        self.0.sort_by_key(|b| b.until);
    }

    pub fn forget_old(&mut self, now: u64) {
        self.0.retain(|b| b.until > now);
    }
}

/// `EU22` out of the tab list's `Global [EU22]`.
pub fn world(entry: &str) -> Option<String> {
    let line = clean(entry);
    let name = line.strip_prefix("Global [")?.strip_suffix(']')?;
    Some(name.to_owned())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Label {
    /// The player's own shaman totem, or anyone's gathering or mob totem.
    Totem { name: String, seconds: u32 },
    Kill { xp: u64 },
}

pub fn label(text: &str, own: &str) -> Option<Label> {
    let line = clean(&text.replace('\n', " \u{0} ")).replace('\u{0}', " ");
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((_, rest)) = line.split_once("[+")
        && let Some(xp) = before(rest, " Combat XP]")
    {
        return Some(Label::Kill { xp: xp.replace(',', "").parse().ok()? });
    }
    let (owner, rest) = line.split_once(" Totem ")?;
    let time = rest.split(' ').rev().take_while(|t| duration(t).is_some());
    let seconds = time.filter_map(duration).sum();
    if owner.ends_with("Mob") || owner.ends_with("Gathering") {
        return Some(Label::Totem { name: format!("{owner} Totem"), seconds });
    }
    let owner = owner.strip_suffix("'s").or_else(|| owner.strip_suffix('\''))?;
    (owner == own).then(|| Label::Totem { name: "Totem".to_owned(), seconds })
}

fn duration(text: &str) -> Option<u32> {
    if let Some(minutes) = text.strip_suffix('m') {
        return minutes.parse::<u32>().ok()?.checked_mul(60);
    }
    text.strip_suffix('s')?.parse().ok()
}

/// The text of a floating label, out of an entity data packet. The values before it differ in
/// shape, so its place is found by its number, its type and the shape of what follows.
pub fn label_text(body: &[u8]) -> Option<(i32, String)> {
    const TEXT: u8 = 23;
    const COMPONENT: u8 = 5;
    let mut rest = Body(body);
    let entity = rest.varint()?;
    let data = rest.0;
    (0..data.len().saturating_sub(3)).filter(|i| data[*i] == TEXT && data[i + 1] == COMPONENT).find_map(|i| {
        let mut out = String::new();
        Nbt(&data[i + 3..]).value(data[i + 2], "", &mut out, 0)?;
        (!out.is_empty()).then_some((entity, out))
    })
}

/// The game's own UTF-8 writes a sign beyond the basic plane as two halves of three bytes each.
fn modified(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some(&first) = rest.first() {
        let low = |i: usize| u16::from(rest.get(i).copied().unwrap_or(0) & 0x3F);
        let (unit, length) = match first {
            0..=0x7F => (u16::from(first), 1),
            0xC0..=0xDF => (u16::from(first & 0x1F) << 6 | low(1), 2),
            _ => (u16::from(first & 0x0F) << 12 | low(1) << 6 | low(2), 3),
        };
        units.push(unit);
        rest = rest.get(length..).unwrap_or_default();
    }
    String::from_utf16_lossy(&units).replace('\u{FFFD}', "")
}

struct Nbt<'a>(&'a [u8]);

impl Nbt<'_> {
    fn take(&mut self, count: usize) -> Option<&[u8]> {
        let (head, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(head)
    }
    fn number(&mut self, bytes: usize) -> Option<usize> {
        Some(self.take(bytes)?.iter().fold(0, |sum, b| sum << 8 | usize::from(*b)))
    }
    fn string(&mut self) -> Option<String> {
        let length = self.number(2)?;
        Some(modified(self.take(length)?))
    }
    fn value(&mut self, kind: u8, key: &str, out: &mut String, depth: u8) -> Option<()> {
        if depth > 24 {
            return None;
        }
        match kind {
            1 => self.take(1).map(drop),
            2 => self.take(2).map(drop),
            3 | 5 => self.take(4).map(drop),
            4 | 6 => self.take(8).map(drop),
            7 | 11 | 12 => {
                let size = match kind { 7 => 1, 11 => 4, _ => 8 };
                let count = self.number(4)?;
                self.take(count.checked_mul(size)?).map(drop)
            }
            8 => {
                let text = self.string()?;
                if matches!(key, "" | "text" | "extra") {
                    out.push_str(&text);
                }
                Some(())
            }
            9 => {
                let of = self.number(1)? as u8;
                let count = self.number(4)?;
                for _ in 0..count.min(4096) {
                    self.value(of, key, out, depth + 1)?;
                }
                Some(())
            }
            10 => {
                // A component's own text comes before its children's, however they are sent.
                let (mut own, mut children) = (String::new(), String::new());
                loop {
                    let kind = self.number(1)? as u8;
                    if kind == 0 {
                        break;
                    }
                    let name = self.string()?;
                    match name.as_str() {
                        "text" | "" => self.value(kind, "text", &mut own, depth + 1)?,
                        "extra" => self.value(kind, "extra", &mut children, depth + 1)?,
                        _ => self.value(kind, "other", &mut String::new(), depth + 1)?,
                    }
                }
                out.push_str(&own);
                out.push_str(&children);
                Some(())
            }
            _ => None,
        }
    }
}

/// `05:23 Detlas`, a war the sidebar announces with `- ` in front.
pub fn war(line: &str) -> Option<(u32, String)> {
    let (time, place) = line.strip_prefix("- ")?.split_once(' ')?;
    let (minutes, seconds) = time.split_once(':')?;
    let place = place.trim();
    let both = [minutes, seconds].map(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit()));
    (both == [true; 2] && !place.is_empty()).then(|| Some((minutes.parse::<u32>().ok()? * 60 + seconds.parse::<u32>().ok()?, place.to_owned())))?
}

/// The seconds a curse on a mob has left, out of the mob's label.
pub fn curse(label: &str) -> Option<f32> {
    let bare = bare(label);
    let (_, rest) = bare.split_once('❉')?;
    let rest = rest.trim_start();
    let number: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    rest[number.len()..].trim_start().starts_with('s').then(|| number.parse().ok())?
}

/// Turns `2stx 5le 3eb 10` into emeralds. None for a plain number, for words, and for
/// anything with a part it doesn't know.
pub fn price(text: &str) -> Option<u64> {
    const UNITS: [(&str, f64); 6] = [("stx", 262_144.0), ("le", 4096.0), ("eb", 64.0), ("k", 1e3), ("m", 1e6), ("e", 1.0)];
    let text = text.trim().to_ascii_lowercase();
    if text.is_empty() || text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut total = 0.0;
    let mut rest = text.as_str();
    while !rest.is_empty() {
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
        let number: f64 = rest[..end].parse().ok()?;
        rest = &rest[end..];
        let unit = UNITS.iter().find(|(unit, _)| rest.starts_with(unit));
        rest = rest[unit.map_or(0, |(unit, _)| unit.len())..].trim_start();
        total += (number * unit.map_or(1.0, |(_, times)| *times)).floor();
    }
    (total >= 1.0 && total < 1e15).then_some(total as u64)
}

/// Token collectors, from the labels near the player: `Get [40 Rat Tails]` over `12/40`, one above
/// the other. What is asked for, how many are in and how many it takes.
pub fn tokens(labels: &[([f64; 3], String)]) -> Vec<(String, u32, u32)> {
    const APART: f64 = 0.3;
    const ABOVE: f64 = 3.0;
    let mut out = Vec::new();
    for (at, label) in labels {
        let label = clean(label);
        let Some(asked) = label.strip_prefix("Get [").and_then(|rest| rest.strip_suffix(']')) else { continue };
        let what = asked.split_once(' ').filter(|(n, _)| n.parse::<u32>().is_ok()).map_or(asked, |(_, what)| what);
        let mates = labels.iter().filter(|(other, _)| {
            (other[0] - at[0]).abs() < APART && (other[2] - at[2]).abs() < APART && (other[1] - at[1]).abs() < ABOVE
        });
        let count = mates.into_iter().find_map(|(_, text)| {
            let text = clean(text);
            let (have, want) = text.split_once('/')?;
            Some((have.trim().parse().ok()?, want.trim().parse().ok()?))
        });
        if let Some((have, want)) = count {
            out.push((what.to_owned(), have, want));
        }
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_collectors_are_read_from_two_labels() {
        let labels = [([1.5, 64.0, 2.5], "Get [40 Rat Tails]"), ([1.5, 63.7, 2.5], "12/40"), ([9.5, 63.7, 2.5], "1/2"), ([5.0, 64.0, 2.5], "Get [Key]")];
        assert_eq!(tokens(&labels.map(|(at, text)| (at, text.to_owned()))), [("Rat Tails".to_owned(), 12, 40)]);
    }

    #[test]
    fn signs_in_two_halves_are_joined() {
        assert_eq!(modified(b"2k\xED\xAC\x80\xED\xB0\x8A3k"), "2k\u{D000A}3k");
        assert_eq!(modified("é❤\u{E024}".as_bytes()), "é❤\u{E024}");
        assert_eq!(modified(&[0xE2]), " ".replace(' ', "\u{2000}"));
    }

    #[test]
    fn a_trade_tells_its_price() {
        let lore = |lines: &[&str]| lines.iter().map(|l| (*l).to_owned()).collect::<Vec<_>>();
        assert_eq!(sale(&lore(&["§ePending - Sold §f2/§f5 items", "", "§a4,160² §7(1¼ 1²½) each"])), Some([2, 5, 4160]));
        assert_eq!(sale(&lore(&["Pending - Bought 2/5 items", "1² (1²) each"])), None);
    }

    #[test]
    fn class_bars_are_read() {
        let of = |title: &str| gauge(title).map(|g| (g.name, g.value, g.share));
        assert_eq!(of("§cBlood Pool §4[§c45%§4]"), Some(("Blood Pool", "45%".into(), Some(0.45))));
        assert_eq!(of("§eFocus §6[§e3/5§6]"), Some(("Focus", "3/5".into(), Some(0.6))));
        assert_eq!(of("§aCommander: 12s"), Some(("Commander", "12s".into(), None)));
        assert_eq!(of("§f120§7 Momentum §8[§fMAX§8]"), Some(("Momentum", "120 max".into(), Some(1.0))));
        assert_eq!(of("§dMirror Image: §a\u{E040}\u{E040}§7\u{E040}"), Some(("Mirror Image", "2/3".into(), Some(2.0 / 3.0))));
        assert_eq!(of("§710s Healed: §f20% §3[§b⏺§7⏺§3]").map(|g| g.1), Some("20%  1/2".into()));
        let label = |title: &str| gauge(title).map(|g| g.label()).unwrap_or_default();
        assert_eq!(label("§4Corrupted §8[§445%§8]"), "45 ☠ 100");
        assert_eq!(label("§eFocus §6[§e3/5§6]"), "3 ➶ 5");
        assert_eq!(label("§aCommander: 12s"), "Commander 12s");
        assert_eq!(of("§aSome quest text"), None);
        assert_eq!(of("Focus on the task"), None);
    }

    #[test]
    fn mobs_and_towers_are_told_apart() {
        assert_eq!(mob("§cAngry Zombie§r - §c12.5k§4❤"), Some(Mob { name: "Angry Zombie".into(), health: 12_500.0 }));
        let tower = tower("§3[ABC] §bRagni Tower§7 - §4❤ 100000§7 (§650%§7) - §c☠ 1000-1500§7 (§b0.5x§7)").unwrap();
        assert_eq!((tower.place.as_str(), tower.health, tower.hits), ("Ragni", 200_000.0, [500.0, 750.0]));
        assert_eq!(mob("§3[ABC] §bRagni Tower§7 - §4❤ 100000§7 (§650%§7)"), None);
    }

    #[test]
    fn bombs_are_kept_until_they_end() {
        let mut bombs = Bombs::default();
        assert!(bombs.hear("\u{E01E}\u{E002} Someone has thrown a Combat XP Bomb on EU5", "EU1", 0));
        assert!(!bombs.hear("Someone: x has thrown a Loot Bomb on EU5", "EU1", 0));
        bombs.see("Double Profession Speed from Someone [3m]", "EU1", 0);
        assert_eq!(bombs.0.iter().map(|b| (b.kind, b.world.as_str(), b.until)).collect::<Vec<_>>(), [
            (Kind::ProfessionSpeed, "EU1", 3 * MINUTE),
            (Kind::CombatXp, "EU5", 20 * MINUTE),
        ]);
        bombs.hear("Someone's Profession Speed Bomb has expired!", "EU1", 0);
        bombs.forget_old(5 * MINUTE);
        assert_eq!(bombs.0.len(), 1);
    }

    #[test]
    fn labels_give_totems_and_kills() {
        let totem = |name: &str, seconds| Some(Label::Totem { name: name.into(), seconds });
        assert_eq!(label("§bMe's §7Totem\n §c+120❤§7/s §d\u{E01F} §718s", "Me"), totem("Totem", 18));
        assert_eq!(label("§bOther's §7Totem\n§d\u{E01F} §718s", "Me"), None);
        assert_eq!(label("§#ffd750ffMe's§#a0c84bff Mob Totem\n§d\u{E01F} §74m 30s", "Me"), totem("Me's Mob Totem", 270));
        assert_eq!(label("§7[§f+1234§f Combat XP§7]\n[Me]", "Me"), Some(Label::Kill { xp: 1234 }));
    }

    #[test]
    fn a_label_is_found_in_its_packet() {
        let mut body = vec![0x81, 0x01, 15, 0, 3, 23, 5, 10];
        let mut string = |name: &str, text: &str| {
            body.push(8);
            for s in [name, text] {
                body.extend((s.len() as u16).to_be_bytes());
                body.extend(s.as_bytes());
            }
        };
        string("color", "red");
        string("text", "Hello");
        body.extend([9, 0, 5]);
        body.extend(b"extra");
        body.extend([8, 0, 0, 0, 1, 0, 6]);
        body.extend(b" there");
        body.extend([0, 0xFF]);
        assert_eq!(label_text(&body), Some((129, "Hello there".into())));
        for end in 0..body.len() - 2 {
            label_text(&body[..end]);
        }
    }

    #[test]
    fn wars_and_curses_are_read() {
        assert_eq!(war("- 05:23 Detlas Suburbs"), Some((323, "Detlas Suburbs".into())));
        assert_eq!(war("- Craft Items: 0/5"), None);
        assert_eq!(curse("§c❉ §74.5s §b✤ 2"), Some(4.5));
        assert_eq!(curse("§c❉ §7none"), None);
    }

    #[test]
    fn prices_become_emeralds() {
        assert_eq!(price("1stx 2le 3eb 4"), Some(262_144 + 8192 + 192 + 4));
        assert_eq!(price("1.5le"), Some(6144));
        for not in ["500", "cancel", "2le please", ""] {
            assert_eq!(price(not), None);
        }
    }
}
