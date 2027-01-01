//! Stat rolls: how good each identification of a Wynncraft item is, from its tooltip lines.
use std::sync::OnceLock;

/// `name<TAB>kind<TAB>tier<TAB>level<TAB>box|<TAB>label:r|p:worst:best:base,...`, sorted by name;
/// made by tools/make_items.py. `box` marks what an unidentified item can be.
static TABLE: &str = crate::table_items::DATA;
/// `name<TAB>stars<TAB>level`, sorted by name.
static INGREDIENTS: &str = crate::table_ingredients::DATA;

/// The roll dial: this glyph is its frame, and the next one its hand, U+E000 (lowest above
/// zero) to U+E023 (best). A dial with no hand is the worst roll.
const DIAL: u32 = 0xE023;
const DIAL_FIRST: u32 = 0xE000;
const DIAL_STEPS: f32 = 36.0;
/// How far the dial may be from the exact roll; captured dials were at most 9 points off.
const DIAL_SLACK: f32 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roll {
    /// The tooltip line it is on.
    pub line: usize,
    /// 0.0 is the worst roll, 1.0 the best.
    pub quality: f32,
    /// None when only the dial is known.
    pub known: Option<Known>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Known {
    /// The value's worst and best.
    pub range: (i32, i32),
    /// Shares of rolls that would be the best, better than this one, and worse.
    pub chances: [f32; 3],
    /// The hidden rolls, in percent of the base value, that show this value.
    pub internal: (i32, i32),
}

pub struct Gear {
    pub name: &'static str,
    pub kind: &'static str,
    pub level: u32,
    tier: &'static str,
    boxed: bool,
    stats: &'static str,
}

#[derive(Debug, PartialEq)]
struct Shown {
    line: usize,
    label: String,
    percent: bool,
    value: i32,
    dial: f32,
}

#[derive(Clone, Copy)]
struct Range<'a> {
    label: &'a str,
    raw: bool,
    worst: i32,
    best: i32,
    base: i32,
}

pub fn clean(text: &str) -> String {
    let ascii: String = text.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').collect();
    ascii.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn rolls(name: &str, lines: &[String]) -> Vec<Roll> {
    let shown: Vec<Shown> =
        lines.iter().enumerate().filter_map(|(line, text)| shown(line, text)).collect();
    if shown.is_empty() {
        return Vec::new();
    }
    // One name can be several items (a Masterwork and its original): the one that explains the
    // most lines is the one held.
    let known = entries(&clean(name))
        .map(|gear| {
            let ranges = parse_ranges(gear.stats);
            shown.iter().map(|s| exact(s, &ranges)).collect::<Vec<_>>()
        })
        .max_by_key(|fits| fits.iter().flatten().count())
        .unwrap_or_else(|| vec![None; shown.len()]);
    shown
        .iter()
        .zip(known)
        .map(|(s, fit)| match fit {
            Some((quality, known)) => Roll { line: s.line, quality, known: Some(known) },
            None => Roll { line: s.line, quality: s.dial, known: None },
        })
        .collect()
}

/// A rolled stat as the tooltip shows it.
pub struct Rolled {
    pub line: usize,
    pub label: String,
    pub raw: bool,
    pub value: i32,
    pub dial: f32,
}

pub fn stats(name: &str, lines: &[String]) -> Vec<Rolled> {
    let shown: Vec<Shown> = lines.iter().enumerate().filter_map(|(line, text)| shown(line, text)).collect();
    let known: Vec<Range<'_>> = entries(name).flat_map(|gear| parse_ranges(gear.stats)).collect();
    let rolled = |s: Shown| {
        let same = || known.iter().filter(|range| range.label == s.label);
        // Life steal and the like have a unit that is neither.
        let raw = same().find(|range| range.raw != s.percent).or_else(|| same().next()).map_or(!s.percent, |range| range.raw);
        Rolled { line: s.line, label: s.label, raw, value: s.value, dial: s.dial }
    };
    shown.into_iter().map(rolled).collect()
}

pub fn rolls_at_all(name: &str) -> bool {
    entries(name).any(|gear| !gear.stats.is_empty())
}

/// How good a stat is, 0.0 to 1.0, when the table's range has it.
pub fn quality(name: &str, label: &str, raw: bool, value: i32) -> Option<f32> {
    let ranges: Vec<Range<'_>> = entries(name).flat_map(|gear| parse_ranges(gear.stats)).collect();
    let quality = |range: &Range<'_>| (value - range.worst) as f32 / (range.best - range.worst) as f32;
    ranges.iter().filter(|range| range.label == label && range.raw == raw).map(quality).find(|quality| (0.0..=1.0).contains(quality))
}

/// The tier and the colour Wynncraft writes it in.
pub fn tier(name: &str) -> Option<(&'static str, &'static str)> {
    let tier = entries(name).next()?.tier;
    let colour = match tier {
        "unique" => "yellow",
        "rare" => "light_purple",
        "legendary" => "aqua",
        "fabled" => "red",
        "mythic" => "dark_purple",
        "set" => "green",
        _ => "white",
    };
    Some((tier, colour))
}

/// The item's average roll, and whether every roll is exact.
pub fn overall(rolls: &[Roll]) -> Option<(f32, bool)> {
    let exact = rolls.iter().all(|r| r.known.is_some());
    (!rolls.is_empty()).then(|| (rolls.iter().map(|r| r.quality).sum::<f32>() / rolls.len() as f32, exact))
}

/// A stat's name in Wynncraft's API as the table spells it.
pub fn api_label(key: &str) -> String {
    let name = key.strip_prefix("raw").unwrap_or(key);
    let name = name.strip_suffix("Raw").unwrap_or(name);
    if let Some(number) = name.strip_suffix("SpellCost").and_then(|n| n.chars().next()) {
        return format!("spellcost{number}");
    }
    match key {
        "lootBonus" => "loot".to_owned(),
        "criticalDamageBonus" => "criticaldamage".to_owned(),
        _ => name.to_lowercase(),
    }
}

/// What one stat counts towards an item's weighted roll.
#[derive(Debug, PartialEq)]
pub struct Share {
    pub stat: String,
    pub weight: f32,
    /// Out of `weight`.
    pub earned: f32,
}

/// Every weighed stat, only when all of them are on the item with an exact roll. A stat that
/// counts below zero is better the lower it rolled.
pub fn shares(name: &str, lines: &[String], weights: &[(String, bool, f32)]) -> Option<Vec<Share>> {
    let shown: Vec<Shown> = lines.iter().enumerate().filter_map(|(line, text)| shown(line, text)).collect();
    let rolls = rolls(name, lines);
    let share = |(label, raw, weight): &(String, bool, f32)| {
        let same = || shown.iter().filter(|s| s.label == *label);
        let line = same().find(|s| s.percent != *raw).or_else(|| same().next())?.line;
        let quality = rolls.iter().find(|roll| roll.line == line && roll.known.is_some())?.quality;
        let stat = clean(lines[line].split(['+', '-']).next().unwrap_or_default());
        let quality = if *weight < 0.0 { 1.0 - quality } else { quality };
        Some(Share { stat, weight: weight.abs(), earned: quality * weight.abs() })
    };
    weights.iter().map(share).collect()
}

/// The stat a line shows, as the table spells it, and whether in percent.
pub fn stat(text: &str) -> Option<(String, bool)> {
    let sign = text.char_indices().zip(text.chars().skip(1)).find(|((_, c), next)| matches!(c, '+' | '-') && next.is_ascii_digit());
    let ((at, _), _) = sign?;
    let value = text[at + 1..].trim_start_matches(|c: char| c.is_ascii_digit() || c == ',');
    Some((label(&clean(&text[..at]))?, value.starts_with('%')))
}

fn exact(shown: &Shown, ranges: &[Range<'_>]) -> Option<(f32, Known)> {
    let same = || ranges.iter().filter(|r| r.label == shown.label);
    // `+15` and `+15%` are different stats where an item can have both.
    let range = same().find(|r| r.raw != shown.percent).or_else(|| same().next())?;
    let quality = (shown.value - range.worst) as f32 / (range.best - range.worst) as f32;
    // The server's dial is the check on this table: a value outside its range, or a dial that
    // disagrees, means the item changed since the table was made.
    ((0.0..=1.0).contains(&quality) && (quality - shown.dial).abs() <= DIAL_SLACK)
        .then(|| (quality, known(range, shown.value)))
}

fn known(range: &Range<'_>, value: i32) -> Known {
    let rolls: Vec<(i32, i32)> = internal_rolls(range).collect();
    let quality = |shown: i32| (shown - range.worst) * (range.best - range.worst).signum();
    let share = |wanted: &dyn Fn(i32) -> bool| {
        rolls.iter().filter(|(_, shown)| wanted(quality(*shown))).count() as f32 / rolls.len() as f32
    };
    let now = quality(value);
    let same = || rolls.iter().filter(|(_, shown)| *shown == value).map(|(roll, _)| *roll);
    Known {
        range: (range.worst, range.best),
        chances: [share(&|q| q == quality(range.best)), share(&|q| q > now), share(&|q| q < now)],
        internal: (same().min().unwrap_or(0), same().max().unwrap_or(0)),
    }
}

/// Every hidden roll with the value it shows. Good stats roll 30 to 130 % of the base value, bad
/// ones 70 to 130 %, halves rounding towards the better value; a spell cost counts as good when
/// it goes down.
fn internal_rolls(range: &Range<'_>) -> impl Iterator<Item = (i32, i32)> {
    let cost = range.label.starts_with("spellcost");
    let good = (range.base > 0) != cost;
    let half = if good != cost { 50 } else { 49 };
    let (size, sign) = (range.base.abs(), range.base.signum());
    (if good { 30..=130 } else { 70..=130 }).map(move |roll| (roll, sign * ((size * roll + half) / 100).max(1)))
}

fn shown(line: usize, text: &str) -> Option<Shown> {
    let chars: Vec<char> = text.chars().collect();
    let sign = (0..chars.len().checked_sub(1)?)
        .find(|&i| matches!(chars[i], '+' | '-') && chars[i + 1].is_ascii_digit())?;
    let label = label(&clean(&chars[..sign].iter().collect::<String>()))?;
    let digits: String = chars[sign + 1..]
        .iter()
        .take_while(|c| c.is_ascii_digit() || **c == ',')
        .filter(|c| **c != ',')
        .collect();
    let size: i32 = digits.parse().ok()?;
    let rest = &chars[sign + 1..];
    let glyphs: Vec<u32> =
        rest.iter().map(|c| *c as u32).filter(|c| (0xE000..=0xF8FF).contains(c)).collect();
    let dial = match glyphs[..] {
        [DIAL] => 0.0,
        [DIAL, hand] if (DIAL_FIRST..=DIAL).contains(&hand) => {
            (hand - DIAL_FIRST + 1) as f32 / DIAL_STEPS
        }
        _ => return None,
    };
    Some(Shown {
        line,
        label,
        percent: rest.iter().find(|c| !c.is_ascii_digit() && **c != ',') == Some(&'%'),
        value: if chars[sign] == '-' { -size } else { size },
        dial,
    })
}

/// A displayed stat name as the table spells it.
fn label(name: &str) -> Option<String> {
    if let Some(spell) = name.strip_suffix(" Cost")
        && let Some(number) = spell_number(spell)
    {
        return Some(format!("spellcost{number}"));
    }
    let label: String =
        name.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    (!label.is_empty()).then_some(label)
}

fn spell_number(spell: &str) -> Option<usize> {
    const SPELLS: [[&str; 5]; 4] = [
        ["Bash", "Heal", "Arrow Storm", "Spin Attack", "Totem"],
        ["Charge", "Teleport", "Escape", "Dash", "Haul"],
        ["Uppercut", "Meteor", "Arrow Bomb", "Multihit", "Aura"],
        ["War Scream", "Ice Snake", "Arrow Shield", "Smoke Bomb", "Uproot"],
    ];
    SPELLS.iter().position(|names| names.contains(&spell)).map(|i| i + 1)
}

fn gear(line: &'static str) -> Option<Gear> {
    let mut parts = line.split('\t');
    Some(Gear {
        name: parts.next()?,
        kind: parts.next()?,
        tier: parts.next()?,
        level: parts.next()?.parse().ok()?,
        boxed: parts.next()? == "box",
        stats: parts.next()?,
    })
}

/// `helmet`, `ring`, `spear` and so on.
pub fn kind(name: &str) -> Option<&'static str> {
    entries(&clean(name)).next().map(|gear| gear.kind)
}

/// Everything an unidentified item of this kind and tier can be.
pub fn boxed(kind: &str, tier: &str) -> impl Iterator<Item = &'static Gear> {
    all().iter().filter(move |gear| gear.boxed && gear.kind == kind && gear.tier == tier)
}

/// An ingredient's stars and level.
pub fn ingredient(name: &str) -> Option<(usize, u32)> {
    static LINES: OnceLock<Vec<(&str, &str)>> = OnceLock::new();
    let lines = LINES.get_or_init(|| INGREDIENTS.lines().filter_map(|line| line.split_once('\t')).collect());
    let (_, rest) = lines[lines.binary_search_by_key(&name, |(name, _)| *name).ok()?];
    let (stars, level) = rest.split_once('\t')?;
    Some((stars.parse().ok().filter(|stars| *stars <= 3)?, level.parse().ok()?))
}

fn all() -> &'static [Gear] {
    static GEAR: OnceLock<Vec<Gear>> = OnceLock::new();
    GEAR.get_or_init(|| TABLE.lines().filter_map(gear).collect())
}

fn entries(name: &str) -> impl Iterator<Item = &'static Gear> {
    let lines = all();
    let start = lines.partition_point(|gear| gear.name < name);
    let end = start + lines[start..].partition_point(|gear| gear.name == name);
    lines[start..end].iter()
}

#[cfg(test)]
pub fn every_stat() -> std::collections::BTreeSet<(&'static str, bool)> {
    let stats = all().iter().flat_map(|gear| gear.stats.split(','));
    stats.filter_map(|stat| Some((stat.split(':').next()?, stat.split(':').nth(1)? == "r"))).collect()
}

fn parse_ranges(stats: &str) -> Vec<Range<'_>> {
    stats
        .split(',')
        .filter_map(|stat| {
            let mut parts = stat.split(':');
            let (label, raw) = (parts.next()?, parts.next()? == "r");
            let (worst, best) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
            let base = parts.next()?.parse().ok()?;
            (worst != best).then_some(Range { label, raw, worst, best, base })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn captured(name: &str) -> (String, Vec<String>) {
        let mut items = include_str!("../tests/data/tooltips.txt").split('@').skip(1);
        let item = items.find(|item| clean(item.lines().next().unwrap()) == name).unwrap();
        let mut lines = item.lines().map(str::to_owned);
        (lines.next().unwrap(), lines.collect())
    }

    fn percents(name: &str) -> Vec<(Option<(i32, i32)>, i32)> {
        let (name, lines) = captured(name);
        rolls(&name, &lines).iter().map(|r| (r.known.map(|k| k.range), (r.quality * 100.0).round() as i32)).collect()
    }

    #[test]
    #[ignore = "upstream captured tests/data fixture was not included in the published .hmod"]
    fn captured_items_roll_exactly() {
        assert_eq!(
            percents("Dragon's Eye Bracelet"),
            [
                (Some((3, 13)), 40),
                (Some((2, 7)), 80),
                (Some((3, 12)), 33),
                (Some((-10, -6)), 0),
                (Some((-1, -3)), 50)
            ]
        );
        assert_eq!(
            percents("Draoi Fair"),
            [(Some((3, 13)), 100), (Some((15, 64)), 0), (Some((-1, -3)), 50)]
        );
        assert_eq!(percents("Detective's Ring"), [(Some((3, 13)), 90), (Some((2, 9)), 14)]);
        assert_eq!(percents("Champion Boots"), [(Some((6, 26)), 55)]);
    }

    #[test]
    #[ignore = "upstream captured tests/data fixture was not included in the published .hmod"]
    fn fixed_items_have_no_rolls() {
        assert!(percents("Bob's Mythic Spear").is_empty());
        assert!(percents("Royal Stormy Amulet").is_empty());
    }

    #[test]
    #[ignore = "upstream captured tests/data fixture was not included in the published .hmod"]
    fn overall_is_the_average_of_exact_rolls() {
        let (name, lines) = captured("Champion Chestplate");
        let (quality, exact) = overall(&rolls(&name, &lines)).unwrap();
        assert!((quality - 0.95).abs() < 0.001 && exact);
        assert_eq!(overall(&[]), None);
    }

    #[test]
    #[ignore = "upstream captured tests/data fixture was not included in the published .hmod"]
    fn an_unknown_or_changed_item_falls_back_to_the_dial() {
        let (_, lines) = captured("Champion Boots");
        let unknown = rolls("No Such Item", &lines);
        assert_eq!(unknown[0].known, None);
        assert!((unknown[0].quality - 19.0 / 36.0).abs() < 0.001);
        assert_eq!(overall(&unknown).map(|(_, exact)| exact), Some(false));
        let changed = vec!["Combat Experience +90% \u{e023}\u{e012}".to_owned()];
        assert_eq!(rolls("Champion Boots", &changed)[0].known, None);
    }

    #[test]
    fn the_table_is_sorted_and_whole() {
        let names: Vec<&str> = TABLE.lines().map(|l| l.split_once('\t').unwrap().0).collect();
        assert!(names.len() > 5000 && names.is_sorted() && all().len() == names.len());
        for gear in all().iter().filter(|gear| !gear.stats.is_empty()) {
            assert_eq!(parse_ranges(gear.stats).len(), gear.stats.split(',').count(), "{}", gear.name);
        }
    }

    #[test]
    fn hidden_rolls_give_the_published_ranges() {
        let mut wrong = 0;
        for range in all().iter().flat_map(|gear| parse_ranges(gear.stats)) {
            let shown: Vec<i32> = internal_rolls(&range).map(|(_, value)| value).collect();
            let ends = (*shown.iter().min().unwrap(), *shown.iter().max().unwrap());
            wrong += i32::from(ends != (range.worst.min(range.best), range.worst.max(range.best)));
        }
        assert!(wrong <= 1, "{wrong}");
    }

    #[test]
    #[ignore = "upstream captured tests/data fixture was not included in the published .hmod"]
    fn chances_count_the_hidden_rolls() {
        // Base 20: +15 shows for hidden rolls 73 to 77, +26 only for 128 to 130.
        let (name, lines) = captured("Champion Boots");
        let boots = rolls(&name, &lines)[0].known.unwrap();
        let part = |n: f32| n / 101.0;
        let range = Range { label: "x", raw: false, worst: 6, best: 26, base: 20 };
        let fifteen = known(&range, 15);
        assert_eq!((boots.range, fifteen.internal), ((6, 26), (73, 77)));
        assert_eq!(fifteen.chances, [part(3.0), part(53.0), part(43.0)]);
        let cost = Range { label: "spellcost1", raw: true, worst: -1, best: -3, base: -2 };
        assert_eq!(known(&cost, -3).chances[1], 0.0);
    }

    #[test]
    fn gear_and_ingredients_are_found_by_name() {
        assert_eq!((kind("Champion Boots"), kind("Draoi Fair"), kind("Nope")), (Some("boots"), Some("ring"), None));
        assert_eq!((ingredient("Accursed Effigy"), ingredient("Nope")), (Some((2, 76)), None));
    }
}
