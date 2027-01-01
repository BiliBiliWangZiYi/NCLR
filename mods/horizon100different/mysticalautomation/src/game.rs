//! Thin Horizon host helpers bridging `rules.rs` and `mod_api`.

use crate::rules;
use mod_api::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Cached registry lookup built once per process lifetime.
pub struct Names {
    items: HashMap<ItemKey, &'static str>,
    item_keys: HashMap<&'static str, ItemKey>,
    blocks: HashMap<BlockKey, &'static str>,
}

static NAMES: OnceLock<Names> = OnceLock::new();

fn names(host: &dyn Host) -> &'static Names {
    NAMES.get_or_init(|| {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let items: HashMap<ItemKey, &'static str> = host
            .item_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        let item_keys = items.iter().map(|(k, n)| (*n, *k)).collect();
        let blocks = host
            .block_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        Names {
            items,
            item_keys,
            blocks,
        }
    })
}

/// Resolve an `ItemKey` to its namespaced id (`""` if unknown).
pub fn item_name(host: &dyn Host, item: ItemKey) -> &'static str {
    names(host).items.get(&item).copied().unwrap_or("")
}

/// Item id of a stack.
pub fn stack_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    item_name(host, stack.item())
}

/// Block id of a `BlockKey`.
pub fn block_name(host: &dyn Host, block: BlockKey) -> &'static str {
    names(host).blocks.get(&block).copied().unwrap_or("")
}

/// Check if an item belongs to an item tag (e.g. `"mysticalautomation:fertilizers"`).
pub fn item_in_tag(host: &dyn Host, item: ItemKey, tag: &str) -> bool {
    let Ok(parsed) = Identifier::parse(tag) else {
        return false;
    };
    let tags = host.tags();
    let Some(key) = tags.key(&parsed) else {
        return false;
    };
    tags.is_in_tag(item, key).unwrap_or(false)
}

/// Resolve a JSON ingredient (item id, `#tag`, or array of them) into known item ids.
pub fn expand_ingredient(host: &dyn Host, value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::Array(items) => {
            let mut out = Vec::new();
            for entry in items {
                out.extend(expand_ingredient(host, entry));
            }
            out
        }
        serde_json::Value::Object(map) => {
            if let Some(id) = map.get("item").and_then(|v| v.as_str()) {
                return vec![normalize_id(id)];
            }
            if let Some(tag) = map.get("tag").and_then(|v| v.as_str()) {
                return expand_tag(host, tag);
            }
            Vec::new()
        }
        serde_json::Value::String(s) => {
            if let Some(tag) = s.strip_prefix('#') {
                expand_tag(host, tag)
            } else {
                vec![normalize_id(s)]
            }
        }
        _ => Vec::new(),
    }
}

fn expand_tag(host: &dyn Host, raw_tag: &str) -> Vec<String> {
    let tag = normalize_id(raw_tag);
    let Ok(id) = Identifier::parse(&tag) else {
        return Vec::new();
    };
    let tags = host.tags();
    let Some(key) = tags.key(&id) else {
        return Vec::new();
    };
    names(host)
        .items
        .iter()
        .filter(|(item_key, _)| tags.is_in_tag(**item_key, key).unwrap_or(false))
        .map(|(_, name)| (*name).to_string())
        .collect()
}

pub fn normalize_id(raw: &str) -> String {
    if raw.contains(':') {
        raw.to_string()
    } else {
        format!("minecraft:{raw}")
    }
}

/// Whether `stack` is a valid Fertilizer input.
pub fn is_fertilizer(host: &dyn Host, stack: &ItemStack) -> bool {
    let id = stack_id(host, stack);
    rules::is_known_fertilizer(id) || item_in_tag(host, stack.item(), "mysticalautomation:fertilizers")
}

/// Read an integer tag from a compound, returning `default` if absent.
pub fn nbt_int_or(nbt: &Compound, key: &str, default: i32) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Short(v)) => i32::from(*v),
        Some(Tag::Byte(v)) => i32::from(*v),
        _ => default,
    }
}

/// Read an integer tag from a compound (`0` if absent).
pub fn nbt_int(nbt: &Compound, key: &str) -> i32 {
    nbt_int_or(nbt, key, 0)
}

/// Read stored FE matching upstream `"Energy"` (with legacy fallback to `"energy"`).
pub fn read_energy_nbt(nbt: &Compound) -> i32 {
    if nbt.get(&"Energy".into()).is_some() {
        nbt_int(nbt, "Energy")
    } else {
        nbt_int(nbt, "energy")
    }
}

/// Write stored FE using upstream `"Energy"` NBT key.
pub fn write_energy_nbt(nbt: &mut Compound, value: i32) {
    set_nbt_int(nbt, "Energy", value);
}

/// Read a boolean tag from a compound.
pub fn nbt_bool(nbt: &Compound, key: &str) -> bool {
    matches!(nbt.get(&key.into()), Some(Tag::Byte(v)) if *v != 0)
}

/// Set an integer NBT field only if it changed (avoids dirtying unchanged block entities).
pub fn set_nbt_int(nbt: &mut Compound, key: &str, value: i32) {
    if nbt.get(&key.into()) != Some(&Tag::Int(value)) {
        nbt.insert(key.into(), Tag::Int(value));
    }
}

/// Set a boolean NBT field only if it changed.
pub fn set_nbt_bool(nbt: &mut Compound, key: &str, value: bool) {
    let byte = i8::from(value);
    if nbt.get(&key.into()) != Some(&Tag::Byte(byte)) {
        nbt.insert(key.into(), Tag::Byte(byte));
    }
}

/// Next pseudo-random u64 from an atomic seed (SplitMix64).
pub fn next_seed(rng: &AtomicU64) -> u64 {
    let prev = rng.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    let mut z = prev.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Whether `stack` carries no custom components or damage (safe to merge).
pub fn is_plain(stack: &ItemStack) -> bool {
    stack.components().is_none_or(|c| c.as_nbt().is_empty()) && stack.damage() == 0
}

/// Check if `count` of `item_id` fits into the given output slots.
pub fn can_fit_in_slots(
    host: &dyn Host,
    items: &[Option<ItemStack>],
    slots: &[usize],
    item_id: &str,
    count: u32,
) -> bool {
    let Some(item_key) = names(host).item_keys.get(item_id).copied() else {
        return false;
    };
    let max_stack = host.max_stack_size(item_key).unwrap_or(64);
    let mut remaining = count;
    for &idx in slots {
        match items.get(idx).and_then(Option::as_ref) {
            None => {
                remaining = remaining.saturating_sub(max_stack);
            }
            Some(existing) if existing.item() == item_key && is_plain(existing) => {
                let space = max_stack.saturating_sub(existing.count());
                remaining = remaining.saturating_sub(space);
            }
            Some(_) => {}
        }
        if remaining == 0 {
            return true;
        }
    }
    remaining == 0
}

/// Insert `count` of `item_id` into `slots`, returning how many items were actually inserted.
pub fn insert_into_slots(
    host: &dyn Host,
    items: &mut [Option<ItemStack>],
    slots: &[usize],
    item_id: &str,
    count: u32,
) -> u32 {
    let Some(item_key) = names(host).item_keys.get(item_id).copied() else {
        return 0;
    };
    let max_stack = host.max_stack_size(item_key).unwrap_or(64);
    let mut remaining = count;
    // First pass: merge into existing matching stacks.
    for &idx in slots {
        if remaining == 0 {
            break;
        }
        if let Some(Some(existing)) = items.get_mut(idx)
            && existing.item() == item_key
            && is_plain(existing)
            && existing.count() < max_stack
        {
            let add = (max_stack - existing.count()).min(remaining);
            let _ = existing.grow(add);
            remaining -= add;
        }
    }
    // Second pass: fill empty slots.
    for &idx in slots {
        if remaining == 0 {
            break;
        }
        if let Some(slot @ None) = items.get_mut(idx) {
            let add = remaining.min(max_stack);
            *slot = ItemStack::new(item_key, add);
            remaining -= add;
        }
    }
    count - remaining
}

/// Shrink the stack at `slot` by `amount`, removing it when it reaches zero.
pub fn shrink_slot(items: &mut [Option<ItemStack>], slot: usize, amount: u32) {
    let Some(entry) = items.get_mut(slot) else {
        return;
    };
    let Some(stack) = entry else {
        return;
    };
    if stack.count() <= amount {
        *entry = None;
    } else {
        let _ = stack.set_count(stack.count() - amount);
    }
}

/// Shrink `slot` by 1 and replace it with `remainder` if the slot becomes empty
/// (preserves crafting container items such as empty buckets).
pub fn shrink_slot_with_remainder(
    items: &mut [Option<ItemStack>],
    slot: usize,
    remainder: Option<ItemStack>,
) {
    let Some(entry) = items.get_mut(slot) else {
        return;
    };
    let Some(stack) = entry else {
        return;
    };
    if stack.count() <= 1 {
        *entry = remainder;
    } else {
        let _ = stack.set_count(stack.count() - 1);
    }
}
