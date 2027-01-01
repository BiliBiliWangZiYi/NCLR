//! Thin helpers bridging pure `rules` and Horizon host traits.

use crate::rules;
use mod_api::*;
use std::sync::{Mutex, MutexGuard};

/// Lock a mutex, recovering cleanly from poisoning.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Return the namespaced id of an `ItemStack`.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Return the namespaced id of the item held in `player`'s `hand`.
pub fn held_item_id(host: &dyn Host, player: PlayerRef, hand: Hand) -> String {
    host.living(player.entity())
        .and_then(|l| l.hand_item(host, hand))
        .map(|s| item_id(host, &s))
        .unwrap_or_default()
}

/// Return whether `player` is currently holding sneak (`isSecondaryUseActive`).
pub fn is_sneaking(host: &dyn Host, player: PlayerRef) -> bool {
    player.entity().is_shift_key_down(host).unwrap_or(false)
}

/// Count how many Ars Technica armor pieces appear in a player's 41-slot inventory snapshot
/// (`player_inventory_changed` armor slots `36..40`: feet, legs, chest, head).
pub fn count_armor_in_slots(host: &dyn Host, stacks: &[Option<ItemStack>]) -> usize {
    let Some(armor_slots) = stacks.get(36..40) else {
        return 0;
    };
    armor_slots
        .iter()
        .flatten()
        .filter(|stack| stack.count() > 0 && rules::is_technica_armor(&item_id(host, stack)))
        .count()
}

/// Count how many Ars Technica armor pieces a living entity is currently wearing.
#[allow(dead_code)]
pub fn count_worn_technica_armor(host: &dyn Host, entity: EntityRef) -> usize {
    let Some(living) = host.living(entity) else {
        return 0;
    };
    const SLOTS: [EquipmentSlot; 4] = [
        EquipmentSlot::Head,
        EquipmentSlot::Chest,
        EquipmentSlot::Legs,
        EquipmentSlot::Feet,
    ];
    let mut count = 0usize;
    for slot in SLOTS {
        if let Some(stack) = living.equipment(host, slot)
            && stack.count() > 0
            && rules::is_technica_armor(&item_id(host, &stack))
        {
            count += 1;
        }
    }
    count
}

/// Consume 1 item from `player`'s `hand` if not in creative mode.
pub fn consume_one(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: &ItemStack) {
    if player.is_creative(host).unwrap_or(false) {
        return;
    }
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let _ = living.set_hand_item(host, hand, stack.clone().shrink(1));
}

fn nbt_get<'a>(compound: &'a Compound, key: &str) -> Option<&'a Tag> {
    compound.get(&key.into())
}

fn nbt_i32(compound: &Compound, key: &str) -> Option<i32> {
    match nbt_get(compound, key)? {
        Tag::Int(v) => Some(*v),
        Tag::Short(v) => Some(*v as i32),
        Tag::Byte(v) => Some(*v as i32),
        _ => None,
    }
}

fn nbt_bool(compound: &Compound, key: &str) -> Option<bool> {
    match nbt_get(compound, key)? {
        Tag::Byte(v) => Some(*v != 0),
        Tag::Int(v) => Some(*v != 0),
        _ => None,
    }
}

/// Encode a `SourceMotorState` into a block-entity NBT compound.
pub fn write_motor_nbt(m: &rules::SourceMotorState, out: &mut Compound) {
    out.insert("speed_rpm".into(), Tag::Int(m.speed_rpm));
    out.insert("stress_units_ratio".into(), Tag::Int(m.stress_units_ratio));
    out.insert("fueled".into(), Tag::Byte(i8::from(m.fueled)));
    out.insert(
        "has_redstone_signal".into(),
        Tag::Byte(i8::from(m.has_redstone_signal)),
    );
    out.insert("over_stressed".into(), Tag::Byte(i8::from(m.over_stressed)));
    out.insert("tick_count".into(), Tag::Int(m.tick_count as i32));
}

/// Decode a `SourceMotorState` from a block-entity NBT compound, falling back to `fallback`.
pub fn read_motor_nbt(compound: &Compound, fallback: rules::SourceMotorState) -> rules::SourceMotorState {
    let mut m = fallback;
    if let Some(v) = nbt_i32(compound, "speed_rpm") {
        m.set_speed(v);
    }
    if let Some(v) = nbt_i32(compound, "stress_units_ratio") {
        m.set_stress_ratio(v);
    }
    if let Some(v) = nbt_bool(compound, "fueled") {
        m.fueled = v;
    }
    if let Some(v) = nbt_bool(compound, "has_redstone_signal") {
        m.has_redstone_signal = v;
    }
    if let Some(v) = nbt_bool(compound, "over_stressed") {
        m.over_stressed = v;
    }
    if let Some(v) = nbt_i32(compound, "tick_count") {
        m.tick_count = v.max(0) as u32;
    }
    m
}

/// Encode a `PreciseRelayState` into a block-entity NBT compound.
pub fn write_relay_nbt(r: &rules::PreciseRelayState, out: &mut Compound) {
    out.insert(
        "custom_cooldown_ticks".into(),
        Tag::Int(r.custom_cooldown_ticks),
    );
}

/// Decode a `PreciseRelayState` from a block-entity NBT compound, falling back to `fallback`.
pub fn read_relay_nbt(compound: &Compound, fallback: rules::PreciseRelayState) -> rules::PreciseRelayState {
    let mut r = fallback;
    if let Some(v) = nbt_i32(compound, "custom_cooldown_ticks") {
        r.custom_cooldown_ticks = v;
    }
    r
}

/// Load a block entity's saved NBT compound at `pos` in the current server dimension.
pub fn load_block_entity_nbt(host: &dyn ServerHost, pos: [i32; 3]) -> Option<Compound> {
    let level = host.level(host.dimension())?;
    let be = host.block_entity(level, pos)?;
    be.data(host)
}

/// Merge `data` into the block entity at `pos` and mark the chunk dirty for saving.
pub fn merge_block_entity_nbt(host: &mut dyn ServerHost, pos: [i32; 3], data: Compound) -> bool {
    let Some(level) = host.level(host.dimension()) else {
        return false;
    };
    let Some(be) = host.block_entity(level, pos) else {
        return false;
    };
    matches!(be.merge_data(host, data), Ok(true))
}

/// Append clean-room tooltip lines for `item_id` using muted gray (`0xFFAAAAAA`).
pub fn append_item_tooltips(item_id: &str, lines: &mut Vec<(Text, u32)>) {
    for line in rules::tooltip_lines(item_id) {
        lines.push((Text::literal(line), 0xFFAA_AAAA));
    }
}

/// Inject the upstream 50% `ars_technica:pocket_factory` pool into `minecraft:chests/simple_dungeon`.
/// Idempotent: returns `true` only if a new pool was added.
pub fn inject_simple_dungeon_loot(id: &str, table: &mut serde_json::Value) -> bool {
    if id != rules::SIMPLE_DUNGEON_LOOT_TABLE {
        return false;
    }
    let Some(obj) = table.as_object_mut() else {
        return false;
    };
    let pools = obj
        .entry("pools")
        .or_insert_with(|| serde_json::Value::Array(Vec::new()));
    let Some(arr) = pools.as_array_mut() else {
        return false;
    };
    let already_present = arr.iter().any(|pool| {
        pool.get("entries")
            .and_then(|e| e.as_array())
            .is_some_and(|entries| {
                entries.iter().any(|entry| {
                    entry.get("name").and_then(|n| n.as_str()) == Some(rules::POCKET_FACTORY_ITEM_ID)
                })
            })
    });
    if already_present {
        return false;
    }
    // Horizon / MC 26.4.1 schema: int rolls, singular condition:{type}, no bonus_rolls.
    arr.push(serde_json::json!({
        "rolls": 1,
        "condition": {
            "type": "minecraft:random_chance",
            "chance": rules::POCKET_FACTORY_DUNGEON_CHANCE
        },
        "entries": [
            {
                "type": "minecraft:item",
                "name": rules::POCKET_FACTORY_ITEM_ID,
                "weight": 1
            }
        ]
    }));
    true
}
