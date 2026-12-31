//! Thin helpers bridging pure Cataclysm rules and Horizon 0342a42 host traits.

use crate::rules::{ArmorSetStatus, RelicBonuses};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct RegistryNames {
    items: HashMap<ItemKey, &'static str>,
    item_keys: HashMap<&'static str, ItemKey>,
    blocks: HashMap<BlockKey, &'static str>,
    effects: HashMap<EffectKey, &'static str>,
    effect_keys: HashMap<&'static str, EffectKey>,
}

static NAMES: OnceLock<RegistryNames> = OnceLock::new();

fn names(host: &dyn Host) -> &'static RegistryNames {
    NAMES.get_or_init(|| {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let items: HashMap<ItemKey, &'static str> = host
            .item_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        let item_keys = items.iter().map(|(k, n)| (*n, *k)).collect();
        let blocks: HashMap<BlockKey, &'static str> = host
            .block_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        let mut effects = HashMap::new();
        let mut effect_keys = HashMap::new();
        for spec in crate::rules::EFFECT_SPECS {
            if let Some(key) = host.effect_key(spec.id) {
                effects.insert(key, spec.id);
                effect_keys.insert(spec.id, key);
            }
        }
        RegistryNames {
            items,
            item_keys,
            blocks,
            effects,
            effect_keys,
        }
    })
}

/// Ensure the registry name cache is populated while a `Host` is available.
pub fn warm_names(host: &dyn Host) {
    let _ = names(host);
}

/// Resolve an item key to its namespaced string id (or `""` if unknown).
pub fn item_name(host: &dyn Host, item: ItemKey) -> &'static str {
    names(host).items.get(&item).copied().unwrap_or("")
}

/// Resolve an item key using the cached registry table (safe inside `LevelRandomHost` hooks).
pub fn known_item_name(item: ItemKey) -> &'static str {
    NAMES
        .get()
        .and_then(|n| n.items.get(&item).copied())
        .unwrap_or("")
}

/// Resolve an effect key to a Cataclysm effect id using the cached table.
pub fn known_effect_name(effect: EffectKey) -> &'static str {
    NAMES
        .get()
        .and_then(|n| n.effects.get(&effect).copied())
        .unwrap_or("")
}

/// Look up a cached Cataclysm `EffectKey` by id without needing `&dyn Host`.
pub fn known_effect_key(id: &str) -> Option<EffectKey> {
    NAMES.get().and_then(|n| n.effect_keys.get(id).copied())
}

/// Resolve an item stack to its namespaced string id.
pub fn stack_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    item_name(host, stack.item())
}

/// Resolve an item id string to its `ItemKey`.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    names(host).item_keys.get(id).copied()
}

/// Resolve a block key to its namespaced string id.
pub fn block_name(host: &dyn Host, block: Option<BlockKey>) -> &'static str {
    block
        .and_then(|b| names(host).blocks.get(&b).copied())
        .unwrap_or("")
}

/// Build an `ItemStack` by namespaced id.
pub fn make_stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, id)?, count)
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Broadcast a plain chat message to all online players.
pub fn broadcast(host: &mut dyn ServerHost, text: impl Into<String>) {
    let msg = text.into();
    let uuids: Vec<u128> = host
        .players()
        .server_players()
        .into_iter()
        .map(|p| p.uuid())
        .collect();
    for u in uuids {
        tell(host, u, msg.clone());
    }
}

/// Summon a Cataclysm boss (or vanilla entity) at `pos` in `dimension`.
pub fn summon(
    host: &mut dyn ServerHost,
    dimension: &str,
    kind: &str,
    pos: [f64; 3],
) -> Option<u32> {
    host.summon(dimension, kind, pos, Compound::new())
}

/// Give an `ItemStack` to a player.
pub fn give_item(host: &mut dyn ServerHost, player: u128, id: &str, count: u32) -> bool {
    let Some(stack) = make_stack(host, id, count) else {
        return false;
    };
    let Some(p) = host.player(player) else {
        return false;
    };
    p.give_stack(host, stack).is_ok()
}

/// Apply a registered MobEffect by id to a living entity id.
pub fn apply_effect(
    host: &mut dyn ServerHost,
    entity_id: u32,
    effect_id: &str,
    duration_ticks: i32,
    amplifier: u8,
) -> bool {
    let Some(key) = host.effect_key(effect_id) else {
        return false;
    };
    let eff = ActiveEffect::new(key, duration_ticks, i32::from(amplifier), false, true, true);
    if let Some(living) = host.entity(entity_id).and_then(|e| host.living(e)) {
        living.add_effect(host, &eff)
    } else {
        false
    }
}

/// Apply typed damage to an entity id (used for queued dungeon trap activations).
pub fn hurt_entity(host: &mut dyn ServerHost, entity_id: u32, damage_type: &str, amount: f32) {
    if amount <= 0.0 {
        return;
    }
    if let Some(entity) = host.entity(entity_id) {
        let _ = entity.hurt(host, damage_type, amount, None, None);
    }
}

/// Snapshot a player's equipped Cataclysm armor pieces and carried relics.
pub fn snapshot_player_gear(host: &dyn Host, player: PlayerRef) -> (ArmorSetStatus, RelicBonuses) {
    let mut equipped: Vec<&'static str> = Vec::with_capacity(4);
    if let Some(living) = host.living(player.entity()) {
        for slot in [
            EquipmentSlot::Head,
            EquipmentSlot::Chest,
            EquipmentSlot::Legs,
            EquipmentSlot::Feet,
        ] {
            if let Some(stack) = living.equipment(host, slot) {
                let id = stack_id(host, &stack);
                if !id.is_empty() {
                    equipped.push(id);
                }
            }
        }
    }
    let carried: Vec<&'static str> = player
        .inventory(host)
        .unwrap_or_default()
        .into_iter()
        .map(|s| stack_id(host, &s))
        .filter(|id| !id.is_empty())
        .collect();
    (
        ArmorSetStatus::from_equipped(equipped),
        RelicBonuses::from_inventory(carried),
    )
}

/// Extract an identifier/string argument from a parsed `CommandInvocation`.
pub fn arg_id(command: &CommandInvocation, name: &str) -> Option<String> {
    match command.argument(name)? {
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        CommandArgumentValue::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// Set a block state by id at `pos`.
#[allow(dead_code)]
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else {
        return false;
    };
    level
        .set_block(
            host,
            pos,
            state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false)
}
