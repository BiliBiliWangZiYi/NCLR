//! A projectile carries the actual tool, including damage and haft, across saves.
//! Land game leaves a persistent body for the player to butcher in place.
use super::*;
use crate::{journal, lang::tr, paleo, tools};
pub(crate) mod carcass;
pub(crate) mod fishing;
mod spear;
pub const SPEARS: [&str; 2] = ["civilization:flint_spear", "civilization:obsidian_spear"];
const MARK: &str = "civilization.speared";
pub(crate) const HARPOON: &str = "civilization:bone_harpoon";
pub fn register(r: &mut dyn Registrar) {
    spear::register(r);
    carcass::register(r);
    fishing::register(r);
}
pub fn renderers(e: &mut RegisterEntityRenderersEvent) {
    spear::renderers(e);
    carcass::renderers(e);
}
fn cutting(id: &str) -> bool {
    tools::KNIFE_IDS.contains(&id) || tools::FLAKE_IDS.contains(&id)
}

// Roll once, before damage. A fish that slips off swims away alive. Barbs
// hold in the top two blocks of water and still help on deeper strikes.
fn holds(barbed: bool, deep: bool, roll: i32) -> bool {
    let chances = if !barbed {
        1
    } else if deep {
        2
    } else {
        4
    };
    roll.rem_euclid(4) < chances
}

fn slips(
    h: &mut dyn ServerHost,
    victim: EntityRef,
    barbed: bool,
    player: Option<PlayerRef>,
) -> bool {
    if victim.is_in_water(h) != Some(true) {
        return false;
    }
    let (Some(level), Some([x, y, z])) = (victim.level(h), victim.block_position(h)) else {
        return false;
    };
    let deep = barbed
        && [1, 2].into_iter().all(|dy| {
            level.fluid_state(h, [x, y + dy, z]).is_some_and(|f| {
                Some(f.fluid) == h.fluid_key("minecraft:water")
                    || Some(f.fluid) == h.fluid_key("minecraft:flowing_water")
            })
        });
    if level.with_random(h, |rng| holds(barbed, deep, rng.next_int())) != Some(false) {
        return false;
    }
    if let Some(p) = player {
        let _ = p.action_bar(h, tr("action.civilization.fish.slip"));
    }
    victim.play_sound(h, "minecraft:entity.fishing_bobber.splash", 0.6, 1.3);
    true
}

pub fn attack(h: &mut dyn ServerHost, e: &AttackEntityEvent) -> Flow {
    if fishing::CATCH.contains(&e.kind)
        && let Some(p) = h.players().acting_player()
        && let Some(stack) = LivingRef::new(p.entity()).hand_item(h, Hand::Main)
        && let id = stack.item().id(h)
        && (id == HARPOON || SPEARS.contains(&id.as_str()) || cutting(&id))
        && let Some(victim) = h.entity(e.entity as u32)
        && slips(h, victim, id == HARPOON, Some(p))
    {
        return Flow::Cancel;
    }
    Flow::Continue
}
pub fn small(id: &str) -> bool {
    matches!(
        id,
        "minecraft:rabbit"
            | "minecraft:chicken"
            | "minecraft:cod"
            | "minecraft:salmon"
            | "civilization:deer"
    )
}
pub(crate) fn fish(id: &str) -> bool {
    matches!(
        id,
        "minecraft:cod" | "minecraft:salmon" | "minecraft:tropical_fish" | "minecraft:pufferfish"
    )
}
fn meat(id: &str) -> Option<(&'static str, u32)> {
    Some(match id {
        "civilization:aurochs" | "minecraft:cow" | "minecraft:mooshroom" => ("minecraft:beef", 6),
        "civilization:wild_boar" | "minecraft:pig" => ("minecraft:porkchop", 5),
        "civilization:wild_sheep" | "minecraft:sheep" | "minecraft:goat" => ("minecraft:mutton", 3),
        "civilization:deer" => ("minecraft:beef", 3),
        "minecraft:chicken" => ("minecraft:chicken", 1),
        "minecraft:rabbit" => ("minecraft:rabbit", 1),
        "minecraft:cod" => ("minecraft:cod", 1),
        "minecraft:salmon" => ("minecraft:salmon", 1),
        "minecraft:polar_bear" | "civilization:brown_bear" => ("minecraft:beef", 4),
        _ if animal(id).is_some() => ("minecraft:porkchop", 2),
        _ => return None,
    })
}
fn products(id: &str) -> Vec<(&'static str, u32)> {
    let large = matches!(animal(id), Some(Boar | Ox | Bear));
    let predator = matches!(animal(id), Some(Wolf | Bear | Croc | Hyena | Cat))
        || id == "minecraft:polar_bear";
    let mut drops = vec![("bone", if large { 3 } else { 1 })];
    if id != "minecraft:chicken" {
        drops.push(("raw_hide", if large { 2 } else { 1 }));
    }
    if !matches!(id, "minecraft:chicken" | "minecraft:rabbit") {
        drops.push(("animal_fat", if predator || large { 3 } else { 1 }));
        drops.push(("sinew", if predator || large { 4 } else { 2 }));
    }
    if id == "civilization:deer" {
        drops.push(("antler", 2));
    }
    if predator {
        if animal(id) != Some(Croc) {
            drops.push(("thick_fur", if large { 2 } else { 1 }));
        }
        drops.extend([("fang", 2), ("claw", 2)]);
    }
    drops
}
pub fn drops(h: &mut dyn ServerHost, e: &mut LivingDropsEvent) {
    if meat(e.kind).is_none() {
        return;
    }
    let Some(victim) = h.entity(e.entity) else {
        return;
    };
    let player = h
        .entity(e.source.causing as u32)
        .and_then(|a| LivingRef::new(a).player(h));
    if !fish(e.kind) {
        if carcass::spawn(h, victim, e.kind, e.drops).is_some() {
            e.drops.clear();
            if let Some(p) = player {
                journal::observe_carcass(h, p);
                journal::practice(h, p, "hunt");
                let _ = p.action_bar(h, tr("action.civilization.carcass.knife"));
            }
        }
        return;
    }
    let weapon = player
        .and_then(|p| LivingRef::new(p.entity()).hand_item(h, Hand::Main))
        .map(|s| s.item().id(h))
        .unwrap_or_default();
    let thrown = victim
        .tags(h)
        .is_some_and(|v| v.iter().any(|tag| tag == MARK));
    if thrown
        || (e.source.direct == e.source.causing
            && (cutting(&weapon) || SPEARS.contains(&weapon.as_str()) || weapon == HARPOON))
    {
        if let Some(p) = player
            && (thrown || !cutting(&weapon))
            && e.drops.iter().any(|d| d.stack.item().id(h) == e.kind)
        {
            journal::result(h, p, e.kind, Some("spearfish"));
        }
    } else {
        e.drops.retain(|d| {
            !crate::forage::MEATS.contains(
                &d.stack
                    .item()
                    .id(h)
                    .replace("minecraft:cooked_", "minecraft:")
                    .as_str(),
            )
        });
        if let Some(p) = player {
            let _ = p.action_bar(h, tr("action.civilization.hunt"));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn barbs_hold_in_shallow_water_and_plain_points_slip() {
        let caught = |barbed, deep| (-8..8).filter(|&roll| holds(barbed, deep, roll)).count();
        assert_eq!(caught(false, false), 4);
        assert_eq!(caught(false, true), 4);
        assert_eq!(caught(true, true), 8);
        assert_eq!(caught(true, false), 16);
    }
    #[test]
    fn medium_and_heavy_game_always_supply_hafting_materials() {
        for p in POPULATIONS {
            assert!(meat(p.id).is_some());
            let parts = products(p.id);
            for name in ["sinew", "raw_hide", "animal_fat", "bone"] {
                assert!(parts.iter().any(|(s, n)| *s == name && *n > 0));
            }
        }
        assert!(products("civilization:deer").contains(&("antler", 2)));
        assert!(products("civilization:dire_wolf").contains(&("thick_fur", 1)));
        assert!(!small("civilization:aurochs"));
    }
}
