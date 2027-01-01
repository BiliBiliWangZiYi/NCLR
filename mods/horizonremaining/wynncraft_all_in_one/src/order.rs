//! Wynntils' three orders for an item's stats (StatListOrderer).
use crate::items;
use mod_api::Text;
use std::collections::HashMap;
use std::sync::OnceLock;

const ELEMENTS: [&str; 5] = ["earth", "thunder", "water", "fire", "air"];

const MISC: &str = "health healthregen:p healthregen:r healingefficiency lifesteal manaregen manasteal maxmana walkspeed \
    sprint sprintregen jumpheight attackspeed mainattackrange reflection thorns exploding poison knockback slowenemy \
    weakenenemy stealing combatexperience loot lootquality gatheringexperience gatheringspeed slayingxp dungeonxp";
const GAME: [&str; 3] = [
    "knockback healthregen:p manaregen lifesteal manasteal combatexperience loot reflection thorns exploding walkspeed \
     attackspeed poison health stealing healthregen:r maxmana healingefficiency slowenemy weakenenemy mainattackrange",
    "sprint sprintregen",
    "jumpheight gatheringexperience gatheringspeed lootquality",
];
const LEGACY: [&str; 7] = [
    "health healthregen:r healthregen:p lifesteal manaregen manasteal maxmana",
    "exploding poison thorns reflection",
    "walkspeed sprint sprintregen jumpheight",
    "loot lootquality stealing combatexperience gatheringexperience gatheringspeed",
    "healingefficiency knockback slowenemy weakenenemy mainattackrange",
    "mobdamageresistance damagetakenfrommobs damagetomobs",
    "slayingxp dungeonxp",
];

type Order = HashMap<String, (usize, usize)>;

fn list(names: &str) -> Vec<String> {
    names.split_whitespace().map(str::to_owned).collect()
}

fn damage(attack: &str, types: &[&str], units: [&str; 2]) -> Vec<String> {
    types.iter().flat_map(|kind| units.map(|unit| format!("{kind}{attack}damage:{unit}"))).collect()
}

fn spells(order: [usize; 4], units: [&str; 2]) -> Vec<String> {
    order.iter().flat_map(|spell| units.map(|unit| format!("spellcost{spell}:{unit}"))).collect()
}

fn orders() -> &'static [Order; 3] {
    static ORDERS: OnceLock<[Order; 3]> = OnceLock::new();
    ORDERS.get_or_init(|| {
        let skills = || list("strength dexterity intelligence defence agility");
        let defences = || ELEMENTS.iter().chain(&["elemental"]).map(|kind| format!("{kind}defence"));
        let defence: Vec<String> = defences().chain(list("mobdamageresistance damagetakenfrommobs")).collect();
        let types = ["", "neutral", "fire", "water", "air", "thunder", "earth", "elemental"];
        let mut damages: Vec<String> = ["", "spell", "mainattack"].iter().flat_map(|a| damage(a, &types, ["p", "r"])).collect();
        damages.extend(list("criticaldamage damagetomobs"));

        let wynntils = vec![skills(), list(MISC), defence.clone(), damages.clone(), spells([1, 2, 3, 4], ["p", "r"])];
        let [first, second, third] = GAME.map(list);
        let game = vec![skills(), first, damages, defence, second, spells([1, 2, 3, 4], ["r", "p"]), third];

        let old = ["", "neutral", "earth", "thunder", "water", "fire", "air", "elemental"];
        let mut attacks = skills();
        attacks.push("attackspeed".to_owned());
        attacks.extend(damage("mainattack", &old, ["r", "p"]));
        attacks.push("criticaldamage".to_owned());
        attacks.extend(damage("spell", &old, ["r", "p"]));
        let [health, effects, speed, finds, odds, mobs, tomes] = LEGACY.map(list);
        let guard = ["elementaldefence".to_owned()].into_iter().chain(defences().take(5)).collect();
        let costs = spells([1, 2, 3, 4], ["r", "p"]);
        let legacy = vec![attacks, health, damage("", &old, ["r", "p"]), guard, effects, speed, finds, costs, odds, mobs, tomes];

        [wynntils, game, legacy].map(|groups| {
            let mut order = Order::new();
            for (group, names) in groups.into_iter().enumerate() {
                for (at, name) in names.into_iter().enumerate() {
                    order.insert(name, (group, at));
                }
            }
            order
        })
    })
}

fn rank(order: &Order, line: &str) -> Option<(usize, usize)> {
    let (label, percent) = items::stat(line)?;
    let unit = if percent { "p" } else { "r" };
    order.get(&format!("{label}:{unit}")).or_else(|| order.get(&label)).copied()
}

fn is_blank(line: &str) -> bool {
    !line.chars().any(|c| c.is_ascii_graphic() || ('\u{E000}'..='\u{F8FF}').contains(&c))
}

/// Sorts each block of stats; the empty lines inside a block give way to one between groups.
pub fn sort(lines: &mut Vec<Text>, order: usize, grouped: bool) {
    let Some(order) = orders().get(order) else { return };
    let mut out: Vec<Text> = Vec::with_capacity(lines.len() + 4);
    let mut block: Vec<((usize, usize), Text)> = Vec::new();
    let mut blanks: Vec<Text> = Vec::new();
    let flush = |block: &mut Vec<((usize, usize), Text)>, out: &mut Vec<Text>| {
        block.sort_by_key(|(rank, _)| *rank);
        let mut last = None;
        for ((group, _), line) in block.drain(..) {
            if grouped && last.is_some_and(|last| last != group) {
                out.push(Text::literal(String::new()));
            }
            last = Some(group);
            out.push(line);
        }
    };
    for line in lines.drain(..) {
        let plain = line.plain();
        if let Some(rank) = rank(order, &plain) {
            if block.is_empty() {
                out.append(&mut blanks);
            }
            blanks.clear();
            block.push((rank, line));
        } else if is_blank(&plain) {
            blanks.push(line);
        } else {
            flush(&mut block, &mut out);
            out.append(&mut blanks);
            out.push(line);
        }
    }
    flush(&mut block, &mut out);
    out.append(&mut blanks);
    *lines = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(lines: &[&str], order: usize, grouped: bool) -> Vec<String> {
        let mut lines = lines.iter().map(|line| Text::literal((*line).to_owned())).collect();
        sort(&mut lines, order, grouped);
        lines.iter().map(Text::plain).collect()
    }

    const ITEM: [&str; 9] =
        ["Name", "", "Bash Cost -2", "Fire Damage +6%", "", "Health Regen +15", "Health Regen +4%", "\u{E000}", "Lv. 5"];

    #[test]
    fn stats_are_sorted_and_the_rest_stays() {
        let wynntils = ["Name", "", "Health Regen +4%", "Health Regen +15", "", "Fire Damage +6%", "", "Bash Cost -2", "\u{E000}", "Lv. 5"];
        assert_eq!(sorted(&ITEM, 0, true), wynntils);
        let legacy = ["Name", "", "Health Regen +15", "Health Regen +4%", "Fire Damage +6%", "Bash Cost -2", "\u{E000}", "Lv. 5"];
        assert_eq!(sorted(&ITEM, 2, false), legacy);
    }

    #[test]
    fn the_games_order_splits_health_regen() {
        let item = ["Health Regen +15", "Jump Height +1", "Loot +3%", "Health Regen +4%"];
        assert_eq!(sorted(&item, 1, false), ["Health Regen +4%", "Loot +3%", "Health Regen +15", "Jump Height +1"]);
    }

    #[test]
    fn every_stat_items_have_is_in_every_order() {
        for (label, raw) in items::every_stat() {
            let unit = if raw { "r" } else { "p" };
            for (i, order) in orders().iter().enumerate() {
                assert!(order.contains_key(&format!("{label}:{unit}")) || order.contains_key(label), "{label}:{unit} in {i}");
            }
        }
    }
}
