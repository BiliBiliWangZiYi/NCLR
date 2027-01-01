//! Thin helpers bridging Reliquary rules and Horizon host traits.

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
}

static NAMES: OnceLock<RegistryNames> = OnceLock::new();

fn names(host: &dyn Host) -> &'static RegistryNames {
    NAMES.get_or_init(|| {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let items: HashMap<ItemKey, &'static str> =
            host.item_keys().into_iter().map(|k| (k, leak(k.id(host)))).collect();
        let item_keys = items.iter().map(|(k, n)| (*n, *k)).collect();
        let blocks = host.block_keys().into_iter().map(|k| (k, leak(k.id(host)))).collect();
        RegistryNames { items, item_keys, blocks }
    })
}

/// Resolve an `ItemStack`'s registry ID string (or `""` if unknown).
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    names(host).items.get(&stack.item()).copied().unwrap_or("")
}

/// Look up an `ItemKey` by registry ID string.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    names(host).item_keys.get(id).copied()
}

/// Resolve an optional `BlockKey` to its registry ID string.
pub fn block_id(host: &dyn Host, block: Option<BlockKey>) -> &'static str {
    block.and_then(|b| names(host).blocks.get(&b).copied()).unwrap_or("")
}

/// Construct a plain `ItemStack` by ID and count.
pub fn stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    if count == 0 {
        return None;
    }
    ItemStack::new(item_key(host, id)?, count)
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Give `stack` to a player via the entity item capability transaction.
/// Returns the leftover stack if the inventory is full.
pub fn give(host: &mut dyn ServerHost, player: u128, stack: ItemStack) -> Option<ItemStack> {
    let entity = host.player(player)?.entity();
    let items = entity.capability(host, &ENTITY_ITEMS, ())?;
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let moved = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
        .unwrap_or(0);
    resource.to_stack(count.saturating_sub(moved))
}

/// Set a block state by id at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else { return false };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}
