//! Thin helpers bridging rules and Horizon host traits.
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

struct Names {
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
        Names { items, item_keys, blocks }
    })
}

/// An item's namespaced id, or `""` if unknown.
pub fn item_name(host: &dyn Host, item: ItemKey) -> &'static str {
    names(host).items.get(&item).copied().unwrap_or("")
}

/// A stack's namespaced item id.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    item_name(host, stack.item())
}

/// Look up an `ItemKey` by namespaced id.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    names(host).item_keys.get(id).copied()
}

/// Build a plain `ItemStack` by namespaced id and count.
pub fn make_stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, id)?, count.max(1))
}

/// A block's namespaced id, or `""` if none.
pub fn block_name(host: &dyn Host, block: BlockKey) -> &'static str {
    names(host).blocks.get(&block).copied().unwrap_or("")
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Set a block state by id at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else {
        return false;
    };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}

/// Read the namespaced block ID at `pos`.
pub fn block_id_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let state = level.block_state(host, pos)?;
    let name = block_name(host, state.block());
    if name.is_empty() { None } else { Some(name.to_string()) }
}

/// Read an integer tag from an NBT compound.
pub fn nbt_int(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Long(v)) => Some(*v as i32),
        _ => None,
    }
}

/// Read a string tag from an NBT compound.
pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Insert `stack` into a player's inventory via `ENTITY_ITEMS` capability.
pub fn give_player(host: &mut dyn ServerHost, player: u128, stack: ItemStack) -> Option<ItemStack> {
    let entity = host.player(player).map(PlayerRef::entity)?;
    let items = entity.capability(host, &ENTITY_ITEMS, ())?;
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let went = host
        .transaction(|h, tx| Ok::<u32, ()>(items.insert_any(h, tx, &resource, count)))
        .unwrap_or(0);
    resource.to_stack(count.saturating_sub(went.min(count)))
}

/// Insert `stack` into the container at `pos` via `ITEMS` capability.
pub fn insert_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], side: Direction, stack: ItemStack) -> Option<ItemStack> {
    let items = level.capability(host, &ITEMS, pos, Some(side))?;
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let went = host
        .transaction(|h, tx| Ok::<u32, ()>(items.insert_any(h, tx, &resource, count)))
        .unwrap_or(0);
    resource.to_stack(count.saturating_sub(went.min(count)))
}

/// Extract up to `count` items from `slot` of the container at `pos`.
pub fn extract_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], side: Direction, slot: usize, count: u32) -> Option<ItemStack> {
    let items = level.capability(host, &ITEMS, pos, Some(side))?;
    let resource = items.resource(host, slot)?;
    let came = host
        .transaction(|h, tx| Ok::<u32, ()>(items.extract(h, tx, slot, &resource, count)))
        .unwrap_or(0);
    resource.to_stack(came)
}

/// Read the stack currently in `slot` of the container at `pos`.
pub fn read_block_slot(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], slot: usize) -> Option<ItemStack> {
    let items = level.capability(host, &ITEMS, pos, None)?;
    let resource = items.resource(host, slot)?;
    let amount = items.amount(host, slot);
    if amount == 0 { None } else { resource.to_stack(amount) }
}

/// Lock helper that ignores poisoning.
pub fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
