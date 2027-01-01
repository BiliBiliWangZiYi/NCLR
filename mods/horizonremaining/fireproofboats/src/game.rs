//! Thin helpers bridging pure `rules` logic and Horizon host traits.

use crate::rules::{self, BoatVariant};
use mod_api::*;
use std::sync::{Mutex, MutexGuard};

/// Lock a mutex, recovering from poison so one unexpected error cannot brick the mod.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Send a plain chat message to a player.
#[allow(dead_code)]
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Build an NBT compound representing a fireproof boat entity with persistent tags.
pub fn boat_nbt(variant: BoatVariant, yaw: f32) -> Compound {
    let mut nbt = Compound::new();
    let tag_list = variant
        .tags()
        .into_iter()
        .map(|t| Tag::String(t.into()))
        .collect::<Vec<_>>();
    nbt.insert("Tags".into(), Tag::List(tag_list));
    nbt.insert("Fire".into(), Tag::Short(0));
    nbt.insert(
        "Rotation".into(),
        Tag::List(vec![Tag::Float(yaw.to_bits()), Tag::Float(0.0f32.to_bits())]),
    );
    nbt
}

/// Summon a backing vanilla boat entity tagged as a fireproof nether boat.
pub fn summon_fireproof_boat(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [f64; 3],
    yaw: f32,
    variant: BoatVariant,
) -> Option<u32> {
    host.summon(dimension, variant.entity_id(), pos, boat_nbt(variant, yaw))
}

/// Summon a fireproof boat item entity drop at `pos` with fire immunity (`damage_resistant`).
pub fn summon_replacement_item(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [f64; 3],
    item_id: &str,
    count: i32,
) -> Option<u32> {
    let mut item_nbt = Compound::new();
    item_nbt.insert("id".into(), Tag::String(item_id.into()));
    item_nbt.insert("count".into(), Tag::Int(count.max(1)));

    let mut damage_resistant = Compound::new();
    damage_resistant.insert("types".into(), Tag::String("#minecraft:is_fire".into()));
    let mut components = Compound::new();
    components.insert(
        "minecraft:damage_resistant".into(),
        Tag::Compound(damage_resistant),
    );
    item_nbt.insert("components".into(), Tag::Compound(components));

    let mut nbt = Compound::new();
    nbt.insert("Item".into(), Tag::Compound(item_nbt));
    nbt.insert("PickupDelay".into(), Tag::Short(10));
    // Negative Fire ticks mark the dropped item visually unburning as well.
    nbt.insert("Fire".into(), Tag::Short(-32768));

    host.summon(dimension, "minecraft:item", pos, nbt)
}

/// Parse `"minecraft:lava"` or `"minecraft:lava[level=3]"` into its fluid level (0..=15).
#[allow(dead_code)]
pub fn parse_lava_block_level(state_name: &str) -> Option<i32> {
    let (id, rest) = match state_name.split_once('[') {
        Some((id, r)) => (id, Some(r)),
        None => (state_name, None),
    };
    if id != "minecraft:lava" {
        return None;
    }
    let Some(rest) = rest else {
        return Some(0);
    };
    let props = rest.trim_end_matches(']');
    for part in props.split(',') {
        if let Some(val) = part.strip_prefix("level=") {
            return val.parse::<i32>().ok();
        }
    }
    Some(0)
}

/// Probe blocks around a boat's center to find the highest lava surface Y intersecting/under it.
pub fn find_lava_surface(host: &dyn Host, level: LevelRef, pos: [f64; 3]) -> Option<f64> {
    let bx = pos[0].floor() as i32;
    let bz = pos[2].floor() as i32;
    let by = pos[1].floor() as i32;
    let mut highest: Option<f64> = None;

    for dy in [1, 0, -1] {
        let y = by + dy;
        let Some(state) = level.block_state(host, [bx, y, bz]) else {
            continue;
        };
        if state.block().id(host) != "minecraft:lava" {
            continue;
        }
        let fluid_level = level
            .block_property(host, [bx, y, bz], "level")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0);
        let surface_y = rules::lava_surface_y_from_fluid_level(y, fluid_level);
        if surface_y >= pos[1] - 0.65 && surface_y <= pos[1] + 1.5 {
            highest = Some(highest.map_or(surface_y, |h| h.max(surface_y)));
        }
    }
    highest
}

/// Consume 1 item from the player's used hand (skipped in creative mode).
pub fn consume_one_in_hand(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
) {
    if player.is_creative(host).unwrap_or(false) {
        return;
    }
    let slot = match hand {
        Hand::Main => match player.selected_slot(host) {
            Some(s) => s as u32,
            None => return,
        },
        Hand::Off => 40,
    };
    let remaining = stack.count().saturating_sub(1);
    let next = if remaining == 0 {
        None
    } else {
        let mut s = stack.clone();
        if s.set_count(remaining).is_err() {
            return;
        }
        Some(s)
    };
    let _ = player.set_inventory_slot(host, slot, next);
}
