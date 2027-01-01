//! Items in chat, in the form Wynntils shares them (its docs/ENCODING_STANDARD.md, version 4), so
//! players of either mod can read each other's.
use crate::items;
use crate::styled::Piece;
use mod_api::Text;
use mod_api::text::{TextHover, TextStyle};
use std::ops::Range;

/// Wynntils' stat keys in the order of their numbers, from its Static-Storage (MIT).
const KEYS: [&str; 124] = [
    "1stSpellCost", "2ndSpellCost", "3rdSpellCost", "4thSpellCost", "airDamage", "airDefence",
    "airMainAttackDamage", "airSpellDamage", "damageFromMobs", "earthDamage", "earthDefence",
    "earthMainAttackDamage", "earthSpellDamage", "elementalDamage", "elementalDefence", "elementalDefense",
    "elementalSpellDamage", "exploding", "fireDamage", "fireDefence", "fireSpellDamage", "gatherSpeed",
    "gatherXpBonus", "healingEfficiency", "healthRegen", "healthRegenRaw", "jumpHeight", "knockback",
    "leveledLootBonus", "leveledXpBonus", "lifeSteal", "lootBonus", "lootQuality", "mainAttackDamage",
    "manaRegen", "manaSteal", "poison", "raw1stSpellCost", "raw2ndSpellCost", "raw3rdSpellCost",
    "raw4thSpellCost", "rawAgility", "rawAirDamage", "rawAirMainAttackDamage", "rawAirSpellDamage",
    "rawAttackSpeed", "rawDefence", "rawDexterity", "rawEarthDamage", "rawEarthSpellDamage",
    "rawElementalDamage", "rawElementalMainAttackDamage", "rawElementalSpellDamage", "rawFireDamage",
    "rawFireMainAttackDamage", "rawFireSpellDamage", "rawHealth", "rawIntelligence", "rawMainAttackDamage",
    "rawNeutralDamage", "rawNeutralSpellDamage", "rawSpellDamage", "rawStrength", "rawThunderDamage",
    "rawThunderMainAttackDamage", "rawThunderSpellDamage", "rawWaterDamage", "rawWaterMainAttackDamage",
    "rawWaterSpellDamage", "reflection", "slowEnemy", "soulPointRegen", "spellDamage", "sprint",
    "sprintRegen", "stealing", "thorns", "thunderDamage", "thunderDefence", "thunderMainAttackDamage",
    "thunderSpellDamage", "walkSpeed", "waterDamage", "waterDefence", "waterSpellDamage", "weakenEnemy",
    "xpBonus", "healing", "rawEarthMainAttackDamage", "agility", "baseAirDamage", "baseAirDefence",
    "baseDamage", "baseEarthDamage", "baseEarthDefence", "baseFireDamage", "baseFireDefence", "baseHealth",
    "baseThunderDamage", "baseThunderDefence", "baseWaterDamage", "baseWaterDefence", "damage", "defence",
    "dexterity", "elementalMainAttackDamage", "fireMainAttackDamage", "intelligence", "neutralDamage",
    "neutralMainAttackDamage", "rawDamage", "rawNeutralMainAttackDamage", "strength", "fireSpellDamageBonus",
    "thunderMeleeDamageBonusRaw", "maxMana", "neutralSpellDamage", "rawMaxMana", "mainAttackRange",
    "criticalDamageBonus", "mainAttackFireDamage", "combatExperience", "gatheringExperience",
    "waterMainAttackDamage",
];
const VERSION: u8 = 3;
const FIRST: u32 = 0xF_0000;
const SECOND: u32 = 0x10_0000;
/// Marks the one character that holds a single byte.
const LONE: u32 = 0xEE;
const NO_METER: u8 = 0xFF;
const ELEMENTS: [(&str, &str); 5] =
    [("Earth", "dark_green"), ("Thunder", "yellow"), ("Water", "aqua"), ("Fire", "red"), ("Air", "white")];
/// The most a chat message holds, in UTF-16 units.
pub const MOST: usize = 256;

#[derive(Clone, Debug, PartialEq)]
pub struct Stat {
    /// Its place in `KEYS`.
    pub id: u8,
    pub value: i64,
    /// How far the item's own dial is turned, of 36.
    pub meter: Option<u8>,
    pub perfect: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// 0 gear, 1 tome, 2 charm; more for what is made by players.
    pub kind: u8,
    pub name: String,
    pub stats: Vec<Stat>,
    pub slots: u8,
    /// Element and tier.
    pub powders: Vec<(u8, u8)>,
}

fn is_cost(id: u8) -> bool {
    KEYS[usize::from(id)].ends_with("SpellCost")
}

/// The number of a stat as the item table spells it.
fn id(label: &str, raw: bool) -> Option<u8> {
    let is_raw = |key: &str| key.starts_with("raw") || key.ends_with("Raw");
    let same = |key: &&str| items::api_label(key) == label && **key != *"elementalDefense";
    let at = KEYS.iter().position(|key| same(&key) && is_raw(key) == raw).or_else(|| KEYS.iter().position(|key| same(&key)))?;
    u8::try_from(at).ok()
}

fn put_number(out: &mut Vec<u8>, n: i64) {
    let mut rest = ((n << 1) ^ (n >> 63)) as u64;
    while rest >= 0x80 {
        out.push(rest as u8 | 0x80);
        rest >>= 7;
    }
    out.push(rest as u8);
}

/// The item on a tooltip. None for what isn't identified gear, a tome or a charm the table knows.
pub fn of(name: &str, lines: &[String], perfect: &[usize]) -> Option<Item> {
    let name = items::clean(name);
    let name = name.strip_prefix("Shiny ").filter(|plain| items::kind(plain).is_some()).unwrap_or(&name);
    let kind = match items::kind(name)? {
        "tome" => 1,
        "charm" => 2,
        _ => 0,
    };
    let stats: Vec<Stat> = items::stats(name, lines)
        .into_iter()
        .filter_map(|stat| {
            Some(Stat { id: id(&stat.label, stat.raw)?, value: stat.value.into(), meter: Some((stat.dial * 36.0).round() as u8), perfect: perfect.contains(&stat.line) })
        })
        .collect();
    if stats.is_empty() && items::rolls_at_all(name) {
        return None;
    }
    let powders: Vec<(u8, u8)> = if kind == 0 { lines.iter().flat_map(|line| powders(line)).collect() } else { Vec::new() };
    let slots = crate::gear::all().iter().find(|gear| gear.name == name).map_or(0, |gear| gear.slots());
    Some(Item { kind, name: name.to_owned(), stats, slots: slots.max(powders.len() as u8), powders })
}

/// `Earth VI Water IV`, as a tooltip names the powders in an item.
fn powders(line: &str) -> Vec<(u8, u8)> {
    const TIERS: [&str; 7] = ["I", "II", "III", "IV", "V", "VI", "VII"];
    let line = items::clean(line);
    let words: Vec<&str> = line.split(' ').collect();
    let pairs = words.chunks(2).map(|pair| {
        let element = ELEMENTS.iter().position(|(name, _)| pair[0] == *name)?;
        let tier = TIERS.iter().position(|tier| pair.get(1) == Some(tier))?;
        Some((element as u8, tier as u8 + 1))
    });
    pairs.collect::<Option<_>>().unwrap_or_default()
}

pub fn encode(item: &Item) -> String {
    let mut out = vec![0, VERSION, 1, item.kind, 2];
    out.extend(item.name.bytes());
    out.push(0);
    if !item.stats.is_empty() {
        out.extend([3, item.stats.len() as u8, 0]);
        for stat in &item.stats {
            out.push(stat.id);
            put_number(&mut out, if is_cost(stat.id) { -stat.value } else { stat.value });
            out.extend([stat.meter.unwrap_or(NO_METER), stat.perfect.into()]);
        }
    }
    if item.slots > 0 {
        out.extend([4, item.slots, item.powders.len() as u8]);
        let bits: Vec<bool> =
            item.powders.iter().flat_map(|(element, tier)| (0..6).rev().map(move |bit| (element * 7 + tier) >> bit & 1 == 1)).collect();
        out.extend(bits.chunks(8).map(|byte| byte.iter().enumerate().fold(0, |sum, (i, bit)| sum | u8::from(*bit) << (7 - i))));
        out.push(0);
    }
    out.push(0xFF);
    let sign = |pair: &[u8]| {
        let code = match *pair {
            [0xFF, low @ (0xFE | 0xFF)] => SECOND + u32::from(low - 0xFE),
            [high, low] => FIRST + (u32::from(high) << 8) + u32::from(low),
            [last, ..] => SECOND + (u32::from(last) << 8) + LONE,
            [] => return None,
        };
        char::from_u32(code)
    };
    out.chunks(2).filter_map(sign).collect()
}

fn is_sign(c: char) -> bool {
    c as u32 >= FIRST
}

fn bytes(signs: impl Iterator<Item = char>) -> Vec<u8> {
    let mut out = Vec::new();
    for code in signs.map(u32::from) {
        match code.checked_sub(SECOND) {
            Some(low @ 0..=1) => out.extend([0xFF, 0xFE + low as u8]),
            Some(lone) => out.push((lone >> 8) as u8),
            None => out.extend([(code - FIRST >> 8) as u8, code as u8]),
        }
    }
    out
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first)
    }
    fn number(&mut self) -> Option<i64> {
        let mut sum = 0_u64;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            sum |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some((sum >> 1) as i64 ^ -((sum & 1) as i64));
            }
        }
        None
    }
}

/// What the signs say. None when they aren't an item of this version.
fn decode(signs: &str) -> Option<Item> {
    let all = bytes(signs.chars().filter(|c| is_sign(*c)));
    let mut read = Reader(&all);
    if (read.byte()?, read.byte()?) != (0, VERSION) {
        return None;
    }
    let mut item = Item::default();
    loop {
        match read.byte()? {
            1 => {
                item.kind = read.byte()?;
                // What players make has blocks of its own, and its name stands behind it in the chat.
                if item.kind > 2 {
                    return Some(item);
                }
            }
            2 => {
                while let c @ 1.. = read.byte()? {
                    item.name.push(c.is_ascii_graphic().then_some(char::from(c)).unwrap_or(' '));
                }
            }
            3 => {
                let (count, full) = (read.byte()?, read.byte()? == 1);
                if full {
                    for _ in 0..read.byte()? {
                        (read.byte()?, read.number()?);
                    }
                }
                for _ in 0..count {
                    let id = read.byte().filter(|id| usize::from(*id) < KEYS.len())?;
                    if full {
                        read.number()?;
                    }
                    let value = read.number()?;
                    let value = if is_cost(id) { value.checked_neg()? } else { value };
                    let (meter, perfect) = (read.byte()?, read.byte()? != 0);
                    item.stats.push(Stat { id, value, meter: (meter <= 36).then_some(meter), perfect });
                }
            }
            4 => {
                item.slots = read.byte()?;
                let count = usize::from(read.byte()?);
                let packed = (0..(count * 6).div_ceil(8)).map(|_| read.byte()).collect::<Option<Vec<u8>>>()?;
                let bit = |at: usize| packed[at / 8] >> (7 - at % 8) & 1;
                let powders = (0..count).map(|i| (0..6).fold(0, |sum, n| sum << 1 | bit(i * 6 + n)));
                item.powders = powders.filter(|code| (1..=35).contains(code)).map(|code| ((code - 1) / 7, (code - 1) % 7 + 1)).collect();
                if read.byte()? != 0 {
                    read.byte()?;
                }
            }
            5 => drop(read.byte()?),
            6 => drop((read.byte()?, read.byte()?, read.number()?)),
            0xFF => return (!item.name.is_empty()).then_some(item),
            _ => return None,
        }
    }
}

/// Where the first shared item stands, without the line breaks Wynncraft puts in long messages.
fn find(text: &str) -> Option<(Range<usize>, Option<Item>)> {
    let start = text.find(|c| matches!(c, '\u{F0000}'..='\u{F0003}'))?;
    let filler = |c: char| c == '\n' || c == ' ' || ('\u{E000}'..='\u{F8FF}').contains(&c) || ('\u{CF000}'..='\u{D0FFF}').contains(&c);
    let mut end = start;
    let mut broken = false;
    for (at, c) in text[start..].char_indices() {
        if is_sign(c) {
            end = start + at + c.len_utf8();
            broken = false;
        } else if c == '\n' || broken && filler(c) {
            broken = true;
        } else {
            break;
        }
    }
    let mut item = decode(&text[start..end]);
    if let Some(item) = item.as_mut().filter(|item| item.kind > 2)
        && let Some((name, _)) = text[end..].strip_prefix(" \"").and_then(|rest| rest.split_once('"'))
    {
        end += name.len() + 3;
        item.name = name.to_owned();
    }
    Some((start..end, item))
}

fn part(text: impl Into<String>, colour: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(colour.to_owned());
    Text::literal(text).with_style(style)
}

/// `rawFireSpellDamage` as `Fire Spell Damage`.
fn spoken(key: &str) -> String {
    let key = key.strip_prefix("raw").or_else(|| key.strip_suffix("Raw")).unwrap_or(key);
    let mut out = String::new();
    let mut before = ' ';
    for c in key.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() || c.is_ascii_digit() {
            out.push(' ');
        }
        out.push(if before == ' ' { c.to_ascii_uppercase() } else { c });
        before = c;
    }
    out.trim().to_owned()
}

fn unit(key: &str) -> &'static str {
    match key {
        "lifeSteal" | "manaSteal" | "poison" => "/3s",
        "manaRegen" => "/5s",
        "rawAttackSpeed" => " tier",
        _ if key.starts_with("raw") || key.ends_with("Raw") => "",
        _ => "%",
    }
}

fn shown(item: Option<&Item>) -> Text {
    let Some(item) = item else { return part("[an item this mod can't read]", "gray") };
    if item.kind > 2 {
        let made = ["Crafted gear", "Crafted consumable", "Mount"].get(usize::from(item.kind) - 3).unwrap_or(&"Item");
        return part(format!("[{}]", if item.name.is_empty() { made } else { item.name.as_str() }), "dark_aqua");
    }
    let (tier, colour) = items::tier(&item.name).unwrap_or(("unknown", "gray"));
    let mut hover = part(&item.name, colour);
    let mut add = |text: Text| {
        hover.children.push(Text::literal("\n"));
        hover.children.push(text);
    };
    let kind = items::kind(&item.name).unwrap_or("item");
    add(part(format!("{tier} {kind}"), "gray"));
    let mut qualities = Vec::new();
    for stat in &item.stats {
        let key = KEYS[usize::from(stat.id)];
        let raw = key.starts_with("raw") || key.ends_with("Raw");
        let quality = items::quality(&item.name, &items::api_label(key), raw, stat.value as i32).or(stat.meter.map(|meter| f32::from(meter) / 36.0));
        qualities.extend(quality);
        let good = (stat.value > 0) != is_cost(stat.id);
        let mut line = part(format!("{:+}{} ", stat.value, unit(key)), if good { "green" } else { "red" });
        line.children.push(part(spoken(key), "gray"));
        if let Some(quality) = quality {
            let star = if stat.perfect { " ★" } else { "" };
            line.children.push(part(format!(" [{:.0}%]{star}", (quality * 100.0).floor()), "aqua"));
        }
        add(line);
    }
    if item.slots > 0 {
        let mut line = part(format!("[{}/{}] Powders", item.powders.len(), item.slots), "gray");
        for (element, tier) in &item.powders {
            let (name, colour) = ELEMENTS[usize::from(*element)];
            line.children.push(part(format!(" {name} {tier}"), colour));
        }
        add(line);
    }
    let overall = (!qualities.is_empty()).then(|| qualities.iter().sum::<f32>() / qualities.len() as f32 * 100.0);
    let mut out = part(format!("[{}{}]", item.name, overall.map(|all| format!(" {:.0}%", all.floor())).unwrap_or_default()), colour);
    out.style.underlined = Some(true);
    out.style.hover = Some(TextHover::Text(Box::new(hover)));
    out
}

/// Writes shared items out by name, with their stats when hovered.
pub fn reveal(text: &mut Text) -> bool {
    const ITEMS: usize = 5;
    let mut changed = false;
    for _ in 0..ITEMS {
        let Some(pieces) = crate::styled::pieces(text) else { return changed };
        let plain: String = pieces.iter().map(|piece| piece.text.as_str()).collect();
        let Some((range, item)) = find(&plain) else { return changed };
        *text = Piece::replaced(pieces, range, shown(item.as_ref()));
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Item {
        Item {
            kind: 0,
            name: "Warp".to_owned(),
            stats: vec![
                Stat { id: 0, value: -12, meter: Some(35), perfect: false },
                Stat { id: 25, value: -521, meter: None, perfect: false },
                Stat { id: 81, value: 130, meter: Some(36), perfect: true },
            ],
            slots: 3,
            powders: vec![(4, 6), (1, 1), (0, 7)],
        }
    }

    #[test]
    fn an_item_survives_the_way_through_chat() {
        for powders in 0..=3 {
            let mut item = sample();
            item.powders.truncate(powders);
            let signs = encode(&item);
            assert!(signs.starts_with('\u{F0003}'));
            assert_eq!(decode(&signs), Some(item));
        }
    }

    #[test]
    fn bytes_and_signs_follow_the_standard() {
        let item = Item { kind: 1, name: "A".to_owned(), ..Item::default() };
        // 00 03 | 01 01 | 02 'A' | 00 FF
        assert_eq!(encode(&item), "\u{F0003}\u{F0101}\u{F0241}\u{F00FF}");
        let item = Item { kind: 0, name: "AB".to_owned(), ..Item::default() };
        // The odd byte at the end has a sign of its own.
        assert_eq!(encode(&item), "\u{F0003}\u{F0100}\u{F0241}\u{F4200}\u{10FFEE}");
        assert_eq!(bytes("\u{100000}\u{100001}\u{1007EE}".chars()), [0xFF, 0xFE, 0xFF, 0xFF, 7]);
        let mut out = Vec::new();
        let _ = [0, -1, 1, 300, -300].map(|n| put_number(&mut out, n));
        assert_eq!(out, [0, 1, 2, 0xD8, 4, 0xD7, 4]);
        let mut read = Reader(&out);
        assert_eq!([0; 5].map(|_| read.number().unwrap()), [0, -1, 1, 300, -300]);
    }

    #[test]
    fn broken_signs_are_no_item() {
        let signs: Vec<char> = encode(&sample()).chars().collect();
        for end in 0..signs.len() {
            assert_eq!(decode(&signs[..end].iter().collect::<String>()), None);
        }
        assert_eq!(decode("\u{F0002}\u{F0100}"), None, "an older version");
        assert_eq!(decode("\u{F0003}\u{F0300}\u{FFF01}"), None, "a stat nobody knows");
    }

    #[test]
    fn a_message_shows_the_item_even_when_broken_in_two() {
        let mut signs: Vec<char> = encode(&sample()).chars().collect();
        for c in "\n\u{CFFFC}\u{E001}\u{D0006} ".chars().rev() {
            signs.insert(6, c);
        }
        let mut line = Text::literal("Bob: ").append(Text::literal(format!("{} for 5stx", signs.iter().collect::<String>())));
        assert!(reveal(&mut line));
        let plain = line.plain();
        assert!(plain.starts_with("Bob: [Warp") && plain.ends_with("] for 5stx"), "{plain}");
        assert!(!reveal(&mut Text::literal("Bob: hi")));
        let mut made = Text::literal("\u{F0003}\u{F0103}\u{F0700} \"My Bow\" ok");
        assert!(reveal(&mut made));
        assert_eq!(made.plain(), "[My Bow] ok");
    }

    #[test]
    fn every_stat_of_the_table_has_a_number() {
        for (label, raw) in items::every_stat() {
            if !label.is_empty() {
                assert!(id(label, raw).is_some(), "{label}");
            }
        }
        assert_eq!((id("spellcost1", true), id("spellcost1", false), id("elementaldefence", false)), (Some(37), Some(0), Some(14)));
        assert_eq!(spoken("raw1stSpellCost"), "1st Spell Cost");
        assert_eq!(spoken("rawFireSpellDamage"), "Fire Spell Damage");
        assert_eq!(powders("\u{E000} Earth VI  \u{E001} Water IV"), [(0, 6), (2, 4)]);
        assert!(powders("Fire Powder IV").is_empty() && powders("Air").is_empty());
    }

    #[test]
    #[ignore = "upstream captured tests/data fixture was not included in the published .hmod"]
    fn captured_tooltips_can_be_shared() {
        let items = include_str!("../tests/data/tooltips.txt").split('@').skip(1);
        let mut shared = 0;
        for item in items {
            let mut lines = item.lines().map(str::to_owned);
            let name = lines.next().unwrap();
            let lines: Vec<String> = lines.collect();
            if let Some(item) = of(&name, &lines, &[]) {
                assert_eq!(decode(&encode(&item)), Some(item));
                shared += 1;
            }
        }
        assert!(shared >= 2);
    }
}
