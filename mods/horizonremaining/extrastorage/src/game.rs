//! Thin helpers bridging ExtraStorage pure rules and Horizon 0342a42 host traits.

use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Cached registry item names for fast key -> id lookup.
pub struct Names {
    items: HashMap<ItemKey, &'static str>,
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
        Names { items }
    })
}

/// Resolve an `ItemKey` to its namespaced id string.
pub fn item_name(host: &dyn Host, item: ItemKey) -> &'static str {
    names(host).items.get(&item).copied().unwrap_or("")
}

/// Resolve a stack's item id.
pub fn id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    item_name(host, stack.item())
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Set a single blockstate property at `pos`.
pub fn set_property(host: &mut dyn ServerHost, pos: [i32; 3], key: &str, value: &str) -> bool {
    host.set_block_property(pos, key, value)
}

/// Custom NBT-backed data component wrapper.
pub struct StrComponent(pub &'static str);

impl Component for StrComponent {
    type Value = String;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<String> {
        match value {
            Tag::String(s) => Some(s.to_string_lossy()),
            _ => None,
        }
    }

    fn encode(&self, value: String) -> Tag {
        Tag::String(value.as_str().into())
    }
}

pub fn get_str_component(stack: &ItemStack, id: &'static str) -> Option<String> {
    stack.get(&StrComponent(id))
}

pub fn set_str_component(stack: &mut ItemStack, id: &'static str, value: String) {
    let _ = stack.set(&StrComponent(id), value);
}

pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

pub fn nbt_set_str(nbt: &mut Compound, key: &str, val: impl Into<String>) {
    let s: String = val.into();
    nbt.insert(key.into(), Tag::String(s.as_str().into()));
}

/// Return true if player has secondary use (sneak/shift) active.
pub fn is_sneaking(host: &dyn ServerHost, player: u128) -> bool {
    host.player(player)
        .and_then(|p| p.is_secondary_use_active(host))
        .unwrap_or(false)
}
