//! What the ingredients on a crafting table would make, before they are used up.
//! After WynnExtras' crafting preview (GPL-3.0).
use crate::feeds::clean;
use crate::gear::SKILLS;
use crate::paint::{GOLD, GREY, WHITE};
use mod_api::DrawContext;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// `I name level skills durability duration charges needs sides stats` and
/// `R kind skill lowest highest durability power duration basic`; made by tools/make_crafts.py.
static TABLE: &str = crate::table_crafts::DATA;
const WEAPONS: [&str; 5] = ["spear", "dagger", "bow", "wand", "relik"];
const EATEN: [&str; 3] = ["potion", "scroll", "food"];
/// How much better materials of one, two and three stars are.
pub const TIERS: [f64; 3] = [1.0, 1.25, 1.4];
/// Where a crafting table has its materials, ingredients and the button to craft.
const MATERIALS: [usize; 2] = [0, 9];
const INGREDIENTS: [usize; 6] = [2, 3, 11, 12, 20, 21];
const BUTTON: usize = 13;

pub type Span = [i32; 2];

struct Ingredient {
    level: i32,
    skills: &'static str,
    durability: i32,
    duration: i32,
    charges: i32,
    needs: Vec<i32>,
    /// Left, right, above, under, touching, not touching.
    sides: Vec<i32>,
    stats: Vec<(&'static str, Span)>,
}

struct Recipe {
    skill: &'static str,
    durability: Span,
    power: Span,
    duration: Span,
    basic: Span,
}

/// A slot as its name, count and lore.
pub type Held = (String, u32, Vec<String>);

pub fn is_table(title: &str) -> bool {
    title.contains("\u{E053}\u{CFF80}")
}

fn span(text: &str) -> Option<Span> {
    let (low, high) = text.split_once(':')?;
    Some([low.parse().ok()?, high.parse().ok()?])
}

fn numbers(text: &str) -> Vec<i32> {
    text.split(',').filter_map(|n| n.parse().ok()).collect()
}

fn ingredient(name: &str) -> Option<Ingredient> {
    let wanted = crate::items::clean(name);
    TABLE.lines().find_map(|line| {
        let cells: Vec<&'static str> = line.strip_prefix("I\t")?.split('\t').collect();
        let [found, level, skills, durability, duration, charges, needs, sides, stats] = cells[..] else { return None };
        if found != wanted {
            return None;
        }
        Some(Ingredient {
            level: level.parse().ok()?,
            skills,
            durability: durability.parse().ok()?,
            duration: duration.parse().ok()?,
            charges: charges.parse().ok()?,
            needs: numbers(needs),
            sides: numbers(sides),
            stats: stats.split(',').filter_map(|stat| stat.split_once(':')).filter_map(|(name, range)| Some((name, span(range)?))).collect(),
        })
    })
}

/// Every kind of thing that can be made.
pub const KINDS: [&str; 15] = [
    "helmet", "chestplate", "leggings", "boots", "spear", "dagger", "bow", "wand", "relik", "ring", "bracelet", "necklace", "potion", "scroll", "food",
];

/// The level ranges a kind can be made at, lowest first.
pub fn levels(kind: &str) -> Vec<Span> {
    let of = |line: &str| {
        let mut cells = line.strip_prefix("R\t")?.split('\t');
        (cells.next()? == kind).then_some(())?;
        cells.next()?;
        Some([cells.next()?.parse().ok()?, cells.next()?.parse().ok()?])
    };
    let mut all: Vec<Span> = TABLE.lines().filter_map(of).collect();
    all.sort_unstable();
    all
}

pub struct Entry {
    pub name: &'static str,
    pub level: i32,
    pub skills: &'static str,
    /// Names of its stats in small letters.
    pub words: String,
}

pub fn ingredients() -> &'static [Entry] {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    ALL.get_or_init(|| {
        let row = |line: &'static str| {
            let cells: Vec<&'static str> = line.strip_prefix("I\t")?.split('\t').collect();
            Some(Entry { name: cells[0], level: cells[1].parse().ok()?, skills: cells[2], words: cells.get(8)?.to_lowercase() })
        };
        TABLE.lines().filter_map(row).collect()
    })
}

pub fn describe(name: &str) -> Vec<String> {
    const PLACES: [&str; 6] = ["to its left", "to its right", "above it", "under it", "touching it", "not touching it"];
    let Some(found) = ingredient(name) else { return Vec::new() };
    let mut out = vec![format!("Ingredient, level {}", found.level), format!("For {}", found.skills.replace(',', ", "))];
    out.extend(found.stats.iter().map(|(name, range)| crate::gear::rolled(name, *range)));
    out.extend(SKILLS.iter().zip(&found.needs).filter(|(_, n)| **n != 0).map(|(name, n)| format!("{name} needed: {n:+}")));
    for (name, n) in [("Durability", found.durability), ("Duration", found.duration), ("Charges", found.charges)] {
        if n != 0 {
            out.push(format!("{name}: {n:+}"));
        }
    }
    out.extend(PLACES.iter().zip(&found.sides).filter(|(_, n)| **n != 0).map(|(place, n)| format!("{n:+}% to ingredients {place}")));
    out
}

fn recipe(kind: &str, level: Span) -> Option<Recipe> {
    TABLE.lines().find_map(|line| {
        let cells: Vec<&'static str> = line.strip_prefix("R\t")?.split('\t').collect();
        let [found, skill, low, high, durability, power, duration, basic] = cells[..] else { return None };
        if found != kind || low.parse() != Ok(level[0]) || high.parse() != Ok(level[1]) {
            return None;
        }
        Some(Recipe { skill, durability: span(durability)?, power: span(power)?, duration: span(duration)?, basic: span(basic)? })
    })
}

/// `- Boots [Lv. 117 to 119]` on the button.
fn target(lore: &[String]) -> Option<(String, Span)> {
    lore.iter().find_map(|line| {
        let line = clean(line);
        let (_, rest) = line.split_once("- ")?;
        let (kind, rest) = rest.split_once(" [Lv. ")?;
        let (low, high) = rest.split_once(']')?.0.split_once(" to ")?;
        let number = |text: &str| text.trim_end_matches(".0").trim().parse::<i32>().ok();
        let kind = kind.trim().to_ascii_lowercase();
        let kind = if kind == "pants" { "leggings".to_owned() } else { kind };
        Some((kind, [number(low)?, number(high)?]))
    })
}

/// A material's stars, one to three, between the ends of their frame.
fn stars(lore: &[String]) -> Option<usize> {
    let (_, rest) = lore.iter().find_map(|line| line.split_once('\u{E060}'))?;
    let count = rest.split_once('\u{E062}')?.0.matches('\u{E001}').count();
    (1..=3).contains(&count).then_some(count)
}

/// How much each place of the two by three grid is worth, in hundredths.
fn worth(grid: &[Option<Ingredient>]) -> [i32; 6] {
    let mut worth = [100; 6];
    for (from, ingredient) in grid.iter().enumerate() {
        let Some([left, right, above, under, touching, apart]) = ingredient.as_ref().and_then(|i| i.sides.first_chunk::<6>()) else { continue };
        let (row, column) = (from / 2, from % 2);
        for (to, value) in worth.iter_mut().enumerate() {
            let (r, c) = (to / 2, to % 2);
            if to == from {
                continue;
            }
            if r == row {
                *value += if c < column { left } else { right };
            }
            if c == column {
                *value += if r < row { above } else { under };
            }
            *value += if r.abs_diff(row) + c.abs_diff(column) == 1 { touching } else { apart };
        }
    }
    worth
}

/// The preview's lines, or why there is none. None while nothing can be crafted.
pub fn preview(slots: &[Option<Held>]) -> Option<Result<Vec<String>, String>> {
    let at = |slot: usize| slots.get(slot).and_then(Option::as_ref);
    let (name, _, lore) = at(BUTTON)?;
    if !clean(name).contains("Craft") {
        return None;
    }
    let (kind, level) = target(lore)?;
    Some(make(&kind, level, at))
}

fn make<'a>(kind: &str, level: Span, at: impl Fn(usize) -> Option<&'a Held>) -> Result<Vec<String>, String> {
    let (mut sum, mut count) = (0.0, 0.0);
    for slot in MATERIALS {
        let (_, amount, lore) = at(slot).ok_or("Materials are missing")?;
        let tier = stars(lore).ok_or("The materials' stars could not be read")?;
        sum += TIERS[tier - 1] * f64::from(*amount);
        count += f64::from(*amount);
    }
    plan(kind, level, sum / count, &INGREDIENTS.map(|slot| at(slot).map_or("", |(name, ..)| name)))
}

/// What six ingredients make, "" for none, with materials of `quality`.
pub fn plan(kind: &str, level: Span, quality: f64, names: &[&str; 6]) -> Result<Vec<String>, String> {
    let recipe = recipe(kind, level).ok_or("This recipe is not known")?;
    let mut grid = Vec::new();
    for name in names {
        if name.is_empty() {
            grid.push(None);
            continue;
        }
        let found = ingredient(name).ok_or_else(|| format!("{} is not known", crate::items::clean(name)))?;
        if found.level > level[1] || !found.skills.split(',').any(|skill| skill == recipe.skill) {
            return Err(format!("{} does not fit this recipe", crate::items::clean(name)));
        }
        grid.push(Some(found));
    }

    let eaten = EATEN.contains(&kind);
    let plain = grid.iter().all(Option::is_none);
    let worth = worth(&grid);
    let mut stats: BTreeMap<&str, Span> = BTreeMap::new();
    let (mut needs, mut durability, mut duration, mut charges) = ([0.0; 5], 0, 0, 0);
    for (ingredient, worth) in grid.iter().zip(worth) {
        let Some(ingredient) = ingredient else { continue };
        let times = f64::from(worth) / 100.0;
        for (name, range) in &ingredient.stats {
            let mut scaled = range.map(|end| (f64::from(end) * times).floor() as i32);
            scaled.sort_unstable();
            let total = stats.entry(name).or_default();
            *total = [total[0] + scaled[0], total[1] + scaled[1]];
        }
        for (sum, need) in needs.iter_mut().zip(&ingredient.needs) {
            *sum += f64::from(*need) * times;
        }
        durability += ingredient.durability;
        duration += ingredient.duration;
        charges += ingredient.charges;
    }

    let scaled = |range: Span, extra: i32, least: i32| range.map(|end| ((f64::from(end) * quality).round() as i32 + extra).max(least));
    let power = recipe.power.map(|end| (f64::from(end) * quality).floor() as i32);
    let slots = if level[1] < 30 { 1 } else if level[1] < 70 { 2 } else { 3 };
    let mut lines = Vec::new();
    if WEAPONS.contains(&kind) {
        let hit = |end: i32| format!("{:.0}-{:.0}", (f64::from(end) * 0.9).floor(), (f64::from(end) * 1.1).floor());
        lines.push(format!("Damage at normal speed: {} to {}", hit(power[0]), hit(power[1])));
    } else if power != [0, 0] && (!eaten || plain) {
        lines.push(format!("Health: {}-{}", power[0], power[1]));
    }
    lines.push(format!("Combat Level: {}-{}", level[1] - 2, level[1]));
    for (name, need) in SKILLS.iter().zip(needs) {
        let need = need.abs().round().copysign(need) as i32;
        if need != 0 {
            lines.push(format!("{name} needed: {need}"));
        }
    }
    for (name, [low, high]) in stats.into_iter().filter(|(_, range)| *range != [0, 0]) {
        let (name, unit) = name.strip_suffix(" %").map_or((name, ""), |name| (name, "%"));
        lines.push(if low == high { format!("{name}: {low:+}{unit}") } else { format!("{name}: {low:+}{unit} to {high:+}{unit}") });
    }
    if eaten {
        let [low, high] = scaled(if plain { recipe.basic } else { recipe.duration }, duration, 1);
        lines.push(format!("Duration: {low}-{high} s"));
        lines.push(format!("Charges: {}", slots + charges));
    } else {
        let [low, high] = scaled(recipe.durability, durability, 0);
        lines.push(format!("Durability: {low}-{high}"));
        if !["ring", "bracelet", "necklace"].contains(&kind) {
            lines.push(format!("Powder slots: {slots}"));
        }
    }
    Ok(lines)
}

pub fn draw(draw: &mut dyn DrawContext, preview: &Result<Vec<String>, String>, right: f32, y: f32) {
    const LINE: f32 = 10.0;
    let (title, lines, colour) = match preview {
        Ok(lines) => ("This would make", lines.as_slice(), WHITE),
        Err(why) => ("No preview", std::slice::from_ref(why), GREY),
    };
    let width = lines.iter().map(|line| draw.text_width(line)).fold(draw.text_width(title), f32::max);
    let x = (right - width - 10.0).max(4.0);
    draw.fill([x - 4.0, y, width + 8.0, (lines.len() + 1) as f32 * LINE + 8.0], 0xE010_1218);
    draw.text(title, [x, y + 4.0], GOLD, true);
    for (i, line) in lines.iter().enumerate() {
        draw.text(line, [x, y + 5.0 + (i + 1) as f32 * LINE], colour, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(name: &str, count: u32, lore: &str) -> Option<Held> {
        Some((name.to_owned(), count, vec![lore.to_owned()]))
    }

    fn table(kind: &str, stars: &str, ingredients: &[(usize, &str)]) -> Vec<Option<Held>> {
        let mut slots = vec![None; 27];
        slots[0] = held("Ingot", 7, &format!("\u{E060}{stars}\u{E062}"));
        slots[9] = held("String", 14, &format!("\u{E060}{stars}\u{E062}"));
        slots[13] = held("§aCraft", 1, &format!("§7 - {kind} [Lv. 117 to 119]"));
        for (slot, name) in ingredients {
            slots[*slot] = held(name, 1, "");
        }
        slots
    }

    #[test]
    fn an_empty_grid_gives_the_recipe_scaled_by_its_materials() {
        let lines = preview(&table("Boots", "\u{E001}\u{E001}", &[])).unwrap().unwrap();
        assert_eq!(lines, ["Health: 3693-3755", "Combat Level: 117-119", "Durability: 714-719", "Powder slots: 3"]);
    }

    #[test]
    fn neighbours_change_an_ingredients_worth() {
        // The catalyst takes 53 from its right and below, and gives 53 to what it touches.
        let grid = [ingredient("Forsaken Catalyst"), None, None, None, None, None];
        assert_eq!(worth(&grid), [100, 100, 100, 100, 47, 100]);
        let lines = preview(&table("Boots", "\u{E001}", &[(2, "Forsaken Catalyst"), (20, "Forsaken Catalyst")])).unwrap().unwrap();
        assert!(lines.contains(&"Air Damage: +44 to +51".to_owned()), "{lines:?}");
    }

    #[test]
    fn what_cannot_be_told_is_said() {
        assert!(preview(&table("Boots", "\u{E001}", &[(2, "Compressed Powders")])).unwrap().is_err());
        assert!(preview(&table("Boots", "", &[])).unwrap().is_err());
        assert!(preview(&vec![None; 27]).is_none());
    }
}
