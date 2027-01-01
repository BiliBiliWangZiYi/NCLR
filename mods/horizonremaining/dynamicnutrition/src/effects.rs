//! Each nutrient has two effects, one above its upper line and one below its lower line, at a share of
//! the vanilla effect's strength. The player sees two icons for all ten.
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use mod_api::{
    ActiveEffect, AttributeModifier, AttributeOperation, Host, Identifier, LivingRef, ModifierLifetime,
    PayloadCodec, ServerHost, Text,
};

use crate::nutrient::{ALL as NUTRIENTS, COUNT, Status};
use crate::state::Nutrition;
use crate::{lock, settings, text};

pub struct Effect {
    pub id: &'static str,
    /// Attribute, amount at full strength, and how it is applied.
    modifiers: &'static [(&'static str, f64, AttributeOperation)],
}

const TOTAL: AttributeOperation = AttributeOperation::AddMultipliedTotal;
const VALUE: AttributeOperation = AttributeOperation::AddValue;

/// Two for each nutrient: the good one, then the bad one.
pub static ALL: [Effect; COUNT * 2] = [
    Effect { id: "speed", modifiers: &[("minecraft:movement_speed", 0.2, TOTAL)] },
    Effect { id: "slowness", modifiers: &[("minecraft:movement_speed", -0.15, TOTAL)] },
    Effect { id: "strength", modifiers: &[("minecraft:attack_damage", 3.0, VALUE)] },
    Effect { id: "weakness", modifiers: &[("minecraft:attack_damage", -4.0, VALUE)] },
    Effect { id: "resistance", modifiers: &[] },
    Effect { id: "hunger", modifiers: &[] },
    Effect { id: "regeneration", modifiers: &[] },
    Effect { id: "blindness", modifiers: &[] },
    Effect {
        id: "haste",
        modifiers: &[("minecraft:block_break_speed", 0.2, TOTAL), ("minecraft:attack_speed", 0.1, TOTAL)],
    },
    Effect {
        id: "mining_fatigue",
        modifiers: &[("minecraft:block_break_speed", -0.7, TOTAL), ("minecraft:attack_speed", -0.1, TOTAL)],
    },
];

pub const RESISTANCE: usize = 4;
const HUNGER: usize = 5;
const REGENERATION: usize = 6;
pub const BLINDNESS: usize = 7;
/// Health a second, exhaustion a second, and the share of a hit taken off, all at full strength.
const HEALED: f32 = 20.0 / 50.0;
const HUNGERED: f32 = 0.005 * 20.0;
pub const RESISTED: f32 = 0.2;

pub fn of(nutrient: usize, good: bool) -> usize {
    nutrient * 2 + usize::from(!good)
}

pub fn name(effect: usize) -> Text {
    Text::translate(format!("effect.minecraft.{}", ALL[effect].id), Vec::new())
}

/// An attribute an effect also changes, from the text file.
#[derive(Clone, Debug, PartialEq, PayloadCodec)]
pub struct Extra {
    pub effect: i32,
    pub attribute: String,
    /// At full strength.
    pub amount: f64,
    /// 0 adds, 1 multiplies the base, 2 multiplies the total.
    pub how: i32,
    /// Lines of one group share one total between the mods installed; empty for none.
    pub group: String,
}

pub const FILE: &str = "dynamicnutrition-attributes.txt";
pub const DEFAULT: &str = "\
# Dynamic Nutrition: attributes its effects also change, of the game or of other mods.
# Under the effect's name, one per line:
#   <attribute id> <amount> <add|multiply_base|multiply_total> [@group]
# The amount is at 100% strength; the effect's strength on the settings page scales it.
# Lines with the same @group share one total between the mods installed. An attribute no installed
# mod has is skipped. Saving this file applies it at once.
# Effects: speed, slowness, strength, weakness, resistance, hunger, regeneration, blindness, haste,
# mining_fatigue.

[strength]
ranged_weapon:damage 0.3 multiply_base @ranged
apothic_attributes:arrow_damage 0.3 multiply_base @ranged
puffish_attributes:ranged_damage 0.3 multiply_base @ranged
spell_power:generic 0.3 multiply_base
irons_spellbooks:spell_power 0.3 multiply_base
ars_nouveau:ars_nouveau.perk.spell_damage 1.5 add

[weakness]
ranged_weapon:damage -0.375 multiply_base @ranged
apothic_attributes:arrow_damage -0.375 multiply_base @ranged
puffish_attributes:ranged_damage -0.375 multiply_base @ranged
spell_power:generic -0.375 multiply_base
irons_spellbooks:spell_power -0.375 multiply_base
ars_nouveau:ars_nouveau.perk.spell_damage -1.875 add

[haste]
ranged_weapon:haste 10 add @draw
apothic_attributes:draw_speed 0.1 multiply_base @draw
spell_power:haste 0.1 multiply_base
irons_spellbooks:cast_time_reduction 0.1 multiply_base

[mining_fatigue]
ranged_weapon:haste -10 add @draw
apothic_attributes:draw_speed -0.1 multiply_base @draw
spell_power:haste -0.1 multiply_base
irons_spellbooks:cast_time_reduction -0.1 multiply_base
";

/// The file's lines, and what is wrong with the ones left out.
pub fn parse(file: &str) -> (Vec<Extra>, Vec<String>) {
    let mut extras = Vec::new();
    let mut problems = Vec::new();
    let mut effect = None;
    for line in file.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(id) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            effect = ALL.iter().position(|effect| effect.id == id.trim());
            if effect.is_none() {
                problems.push(format!("'{line}' is not an effect"));
            }
            continue;
        }
        match effect.ok_or("it is under no effect").and_then(|effect| extra(effect, line)) {
            Ok(extra) if extra.amount == 0.0 => {}
            Ok(extra) => extras.push(extra),
            Err(why) => problems.push(format!("'{line}': {why}")),
        }
    }
    (extras, problems)
}

fn extra(effect: usize, line: &str) -> Result<Extra, &'static str> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let (&[id, amount, how], group) = match parts.split_at_checked(3) {
        Some((first, rest)) if rest.len() < 2 => (first.try_into().unwrap_or(&[""; 3]), rest.first()),
        _ => return Err("expected <attribute id> <amount> <add|multiply_base|multiply_total> [@group]"),
    };
    let attribute = Identifier::parse(&id.to_lowercase()).map_err(|_| "that is not an attribute id")?;
    let amount: f64 = amount.parse().map_err(|_| "the amount is not a number")?;
    if !amount.is_finite() {
        return Err("the amount is not a number");
    }
    let how = match how.to_lowercase().as_str() {
        "add" | "add_value" => 0,
        "multiply_base" | "add_multiplied_base" => 1,
        "multiply_total" | "add_multiplied_total" => 2,
        _ => return Err("expected add, multiply_base or multiply_total"),
    };
    let group = match group.map(|group| group.strip_prefix('@')) {
        None => String::new(),
        Some(Some(group)) if !group.is_empty() => group.to_lowercase(),
        Some(_) => return Err("a group starts with @"),
    };
    let effect = effect as i32;
    Ok(Extra { effect, attribute: attribute.to_string(), amount, how, group })
}

/// What each line of one effect adds, given which attributes the player has.
pub fn shares(extras: &[&Extra], has: impl Fn(&str) -> bool, fraction: f64) -> Vec<f64> {
    let here: Vec<bool> = extras.iter().map(|extra| has(&extra.attribute)).collect();
    let mut sharing: HashMap<&str, i32> = HashMap::new();
    for (extra, _) in extras.iter().zip(&here).filter(|(_, here)| **here) {
        *sharing.entry(&extra.group).or_default() += 1;
    }
    let share = |(extra, here): (&&Extra, &bool)| {
        let total = extra.amount * fraction;
        let among = if extra.group.is_empty() { 1 } else { sharing.get(extra.group.as_str()).copied().unwrap_or(1) };
        match (*here, among) {
            (false, _) => 0.0,
            (true, 1) => total,
            // Multipliers multiply, so their shares are roots.
            (true, n) if extra.how != 0 && total > -1.0 => (1.0 + total).powf(1.0 / f64::from(n)) - 1.0,
            (true, n) => total / f64::from(n),
        }
    };
    extras.iter().zip(&here).map(share).collect()
}

static EXTRAS: Mutex<Vec<Extra>> = Mutex::new(Vec::new());
/// Every modifier this game has put on a player for an extra: a changed file must take it off again.
static PLACED: Mutex<Option<HashSet<(String, String)>>> = Mutex::new(None);

pub fn extras() -> Vec<Extra> {
    lock(&EXTRAS).clone()
}

pub fn read_file(file: &str) {
    let (extras, problems) = parse(file);
    for problem in problems {
        eprintln!("{}: {FILE}: {problem}", crate::ID);
    }
    *lock(&EXTRAS) = extras;
}

/// The strength of each effect, from 0 to 1.
pub fn fractions() -> [f32; COUNT * 2] {
    let on = settings::EFFECTS.on();
    settings::STRENGTHS.each_ref().map(|setting| if on { setting.get() as f32 / 100.0 } else { 0.0 })
}

/// Which effect each nutrient holds now. In ketosis, few carbohydrates do no harm.
pub fn hold(nutrition: &Nutrition) -> [Option<bool>; COUNT] {
    std::array::from_fn(|n| {
        let status = Status::of(n, nutrition.levels[n], nutrition.holding(n));
        match status {
            Status::OnTarget => Some(true),
            Status::Malnourished if !(nutrition.ketosis && n == crate::nutrient::CARBOHYDRATES) => Some(false),
            _ => None,
        }
    })
}

/// Run a second of the effects that are held, and take the others off.
pub fn run(host: &mut dyn ServerHost, player: LivingRef, held: &[Option<bool>; COUNT], add_exhaustion: &mut f32) {
    let fractions = fractions();
    let extras = extras();
    let mut wanted: HashMap<(String, String), (f64, AttributeOperation)> = HashMap::new();
    for (index, effect) in ALL.iter().enumerate() {
        let active = held[index / 2] == Some(index % 2 == 0);
        let fraction = if active { fractions[index] } else { 0.0 };
        for (n, (attribute, full, how)) in effect.modifiers.iter().enumerate() {
            let id = format!("dynamicnutrition:effect.{}.{n}", effect.id);
            let amount = full * f64::from(fraction);
            wanted.insert(((*attribute).to_owned(), id), (amount, *how));
        }
        let own: Vec<&Extra> = extras.iter().filter(|extra| extra.effect == index as i32).collect();
        let has = |id: &str| player.attribute_base(host, id).is_some();
        for (n, (extra, amount)) in own.iter().zip(shares(&own, has, fraction.into())).enumerate() {
            let how = [VALUE, AttributeOperation::AddMultipliedBase, TOTAL][extra.how.clamp(0, 2) as usize];
            let id = format!("dynamicnutrition:effect.{}.x{n}", effect.id);
            wanted.insert((extra.attribute.clone(), id), (amount, how));
        }
        if fraction <= 0.0 {
            continue;
        }
        match index {
            REGENERATION => {
                if let (Some(health), Some(most)) = (player.health(host), player.max_health(host))
                    && health > 0.0
                    && health < most
                {
                    player.heal(host, HEALED * fraction);
                }
            }
            HUNGER => *add_exhaustion += HUNGERED * fraction,
            _ => {}
        }
    }
    let stale: Vec<_> = {
        let mut placed = lock(&PLACED);
        let placed = placed.get_or_insert_default();
        let stale = placed.iter().filter(|slot| !wanted.contains_key(slot)).cloned().collect();
        placed.extend(wanted.iter().filter(|(_, (amount, _))| *amount != 0.0).map(|(slot, _)| slot.clone()));
        stale
    };
    wanted.extend(stale.into_iter().map(|slot| (slot, (0.0, VALUE))));
    for ((attribute, id), (amount, how)) in wanted {
        set_modifier(host, player, &attribute, &id, amount, how);
    }
}

fn set_modifier(
    host: &mut dyn ServerHost,
    player: LivingRef,
    attribute: &str,
    id: &str,
    amount: f64,
    how: AttributeOperation,
) {
    let (Some(modifiers), Ok(id)) = (player.attribute_modifiers(host, attribute), Identifier::parse(id)) else {
        return;
    };
    let now = modifiers.iter().find(|modifier| modifier.id == id).map(|modifier| modifier.amount);
    if amount == 0.0 {
        if now.is_some() {
            player.remove_attribute_modifier(host, attribute, &id);
        }
    } else if now != Some(amount) {
        let modifier = AttributeModifier::new(id, amount, how);
        player.replace_attribute_modifier(host, attribute, modifier, ModifierLifetime::Transient);
    }
}

/// Put one of the two icons on the player, or take it off.
pub fn present(host: &mut dyn ServerHost, player: LivingRef, good: bool, wanted: bool) {
    let Some(keys) = crate::keys() else {
        return;
    };
    let key = if good { keys.well_nourished } else { keys.malnourished };
    let icon = settings::EFFECT_ICONS.on();
    let has = player.effect(host, key);
    if has.as_ref().is_some_and(|has| !wanted || has.show_icon != icon) {
        crate::server::removing_own(|| player.remove_effect(host, key));
    } else if has.is_some() {
        return;
    }
    if wanted {
        player.add_effect(host, &ActiveEffect::new(key, -1, 0, true, false, icon));
    }
}

/// The lines under one of the two icons: each effect it stands for, and what else that changes.
pub fn describe(
    good: bool,
    held: &[Option<bool>; COUNT],
    fractions: &[f32],
    extras: &[Extra],
    host: &dyn Host,
    viewer: Option<LivingRef>,
) -> Vec<Text> {
    let mut lines = Vec::new();
    for n in 0..COUNT {
        let effect = of(n, good);
        let fraction = fractions.get(effect).copied().unwrap_or(0.0);
        if held[n] != Some(good) || fraction <= 0.0 {
            continue;
        }
        lines.push(text::coloured(name(effect), NUTRIENTS[n].text_color));
        let own: Vec<&Extra> = extras.iter().filter(|extra| extra.effect == effect as i32).collect();
        let has = |id: &str| viewer.is_some_and(|viewer| viewer.attribute_base(host, id).is_some());
        let mut groups = HashSet::new();
        for (extra, share) in own.iter().zip(shares(&own, has, fraction.into())) {
            // A group shows its total once.
            if share == 0.0 || !extra.group.is_empty() && !groups.insert(&extra.group) {
                continue;
            }
            let amount = if extra.group.is_empty() { share } else { extra.amount * f64::from(fraction) };
            let percent = extra.how != 0;
            let shown = if percent { amount * 100.0 } else { amount };
            let sign = if shown >= 0.0 { "plus" } else { "take" };
            let key = format!("attribute.modifier.{sign}.{}", i32::from(percent));
            let number = text::number(shown.abs());
            let (namespace, path) = extra.attribute.split_once(':').unwrap_or(("minecraft", &extra.attribute));
            // The game's own names leave the namespace out.
            let named = match namespace {
                "minecraft" => format!("attribute.name.{path}"),
                _ => format!("attribute.name.{namespace}.{path}"),
            };
            let line = Text::translate(key, vec![Text::literal(number), Text::translate(named, Vec::new())]);
            lines.push(text::coloured(Text::literal("  ").append(line), text::GRAY));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_file_has_the_java_editions_lines() {
        let (extras, problems) = parse(DEFAULT);
        assert_eq!((extras.len(), problems), (20, Vec::new()));
        let of = |id: &str| extras.iter().filter(|e| ALL[e.effect as usize].id == id).count();
        assert_eq!(["strength", "weakness", "haste", "mining_fatigue", "speed"].map(of), [6, 6, 4, 4, 0]);
    }

    #[test]
    fn a_bad_line_is_named_and_left_out() {
        let file = "a:b 1 add\n[speed]\na:b 1\na:b x add\nA:b 1 ADD @G\na:b 1 plus\na:b 1 add g\na:b nan add\na:b 0 add\n[flight]\na:b 1 add";
        let (extras, problems) = parse(file);
        let want = Extra { effect: 0, attribute: "a:b".into(), amount: 1.0, how: 0, group: "g".into() };
        assert_eq!(extras, [want]);
        assert_eq!(problems.len(), 8, "{problems:?}");
    }

    #[test]
    fn a_group_shares_one_total() {
        let extra = |attribute: &str, amount, how, group: &str| Extra {
            effect: 2,
            attribute: attribute.into(),
            amount,
            how,
            group: group.into(),
        };
        let lines = [
            extra("a:1", 0.3, 1, "g"),
            extra("a:2", 0.3, 1, "g"),
            extra("a:3", 0.3, 1, "g"),
            extra("a:4", 6.0, 0, ""),
        ];
        let own: Vec<_> = lines.iter().collect();
        let got = shares(&own, |id| id != "a:3", 0.5);
        assert!(((1.0 + got[0]) * (1.0 + got[1]) - 1.15).abs() < 1e-12);
        assert_eq!(got[2..], [0.0, 3.0]);
        assert_eq!(shares(&own, |id| id == "a:1", 1.0), [0.3, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn few_carbohydrates_do_no_harm_in_ketosis() {
        let mut nutrition = Nutrition { levels: [0.0, 100.0, 50.0, 0.0, 40.0], ..Nutrition::default() };
        assert_eq!(hold(&nutrition), [Some(false), Some(true), Some(true), Some(false), None]);
        nutrition.ketosis = true;
        assert_eq!(hold(&nutrition)[0], None);
    }
}
