//! Thin helpers bridging pure `rules` and Horizon `ServerHost` / `Host` traits.

use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

struct IdCache {
    items: HashMap<ItemKey, &'static str>,
}

static CACHE: OnceLock<Mutex<IdCache>> = OnceLock::new();

fn cache() -> &'static Mutex<IdCache> {
    CACHE.get_or_init(|| {
        Mutex::new(IdCache {
            items: HashMap::new(),
        })
    })
}

/// Resolve an `ItemKey` to its canonical namespaced string (e.g. `"allthemodium:allthemodium_apple"`).
pub fn item_id(host: &dyn Host, key: ItemKey) -> &'static str {
    let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&s) = guard.items.get(&key) {
        return s;
    }
    let resolved = key.id(host);
    let leaked: &'static str = Box::leak(resolved.into_boxed_str());
    guard.items.insert(key, leaked);
    leaked
}

/// Parse the block ID portion of a serialized block state string (`"ns:block[k=v,...]"`).
pub fn block_id_of_state(host: &dyn Host, state: BlockState) -> Option<String> {
    let s = host.block_state_string(state)?;
    Some(s.split('[').next().unwrap_or(&s).to_string())
}

/// Read a property value from a serialized block state string (`"ns:block[axis=y,spawned=true]"`).
pub fn state_property(host: &dyn Host, state: BlockState, prop: &str) -> Option<String> {
    let s = host.block_state_string(state)?;
    let (_, rest) = s.split_once('[')?;
    let props = rest.strip_suffix(']')?;
    for pair in props.split(',') {
        if let Some((k, v)) = pair.split_once('=')
            && k == prop
        {
            return Some(v.to_string());
        }
    }
    None
}

/// Check if a block state has a string/bool property equal to `expected`.
pub fn state_prop_eq(host: &dyn Host, state: BlockState, prop: &str, expected: &str) -> bool {
    state_property(host, state, prop).is_some_and(|v| v == expected)
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Grant a vanilla or modded mob effect to a living entity.
pub fn add_effect(
    host: &mut dyn ServerHost,
    living: LivingRef,
    effect_id: &str,
    duration: i32,
    amplifier: i32,
) {
    let Some(key) = host.effect_key(effect_id) else {
        return;
    };
    let effect = ActiveEffect::new(key, duration, amplifier, false, false, true);
    let _ = living.add_effect(host, &effect);
}

/// Remove a mob effect from a living entity if present.
pub fn remove_effect(host: &mut dyn ServerHost, living: LivingRef, effect_id: &str) {
    let Some(key) = host.effect_key(effect_id) else {
        return;
    };
    let _ = living.remove_effect(host, key);
}

/// Read an armor slot on a living entity and return its Allthemodium tier if any.
pub fn equipped_tier(
    host: &dyn Host,
    living: LivingRef,
    slot: EquipmentSlot,
) -> Option<crate::rules::Tier> {
    let stack = living.equipment(host, slot)?;
    let id = item_id(host, stack.item());
    crate::rules::parse_armor_item(id).map(|(tier, _)| tier)
}

/// Snapshot all four Allthemodium armor slots on a living entity.
pub fn read_equipped_armor(host: &dyn Host, living: LivingRef) -> crate::rules::EquippedAtmArmor {
    crate::rules::EquippedAtmArmor {
        helmet: equipped_tier(host, living, EquipmentSlot::Head),
        chestplate: equipped_tier(host, living, EquipmentSlot::Chest),
        leggings: equipped_tier(host, living, EquipmentSlot::Legs),
        boots: equipped_tier(host, living, EquipmentSlot::Feet),
    }
}

/// Check if a player's equipment slot holds an empty stack.
pub fn is_slot_empty(host: &dyn Host, living: LivingRef, slot: EquipmentSlot) -> bool {
    living
        .equipment(host, slot)
        .is_none_or(|s| s.count() == 0)
}

/// Replace a block at `pos` with a state by id, preserving optional `axis` property.
pub fn set_block_preserving_axis(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    old_state: BlockState,
    new_block_id: &str,
) -> bool {
    let spec = if let Some(axis) = state_property(&*host, old_state, "axis") {
        format!("{new_block_id}[axis={axis}]")
    } else {
        new_block_id.to_string()
    };
    let Some(target) = host.block_state_id(&spec).or_else(|| host.block_state_id(new_block_id))
    else {
        return false;
    };
    let dim = host.dimension().to_string();
    let Some(level) = host.level(&dim) else {
        return false;
    };
    level
        .set_block(
            host,
            pos,
            target,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false)
}
