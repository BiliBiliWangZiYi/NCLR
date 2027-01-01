//! Thin helpers bridging rules and Horizon host traits.

use mod_api::*;
use std::sync::atomic::{AtomicU64, Ordering};

/// One of this mod's own data components, read and written whole as its NBT.
pub struct Nbt(pub &'static str);

impl Component for Nbt {
    type Value = Tag;
    fn id(&self) -> &str {
        self.0
    }
    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }
    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// An item's id (`namespace:path`).
pub fn item_name(host: &dyn Host, item: ItemKey) -> String {
    item.id(host)
}

/// A stack's item id.
pub fn id(host: &dyn Host, stack: &ItemStack) -> String {
    item_name(host, stack.item())
}

/// A block state's block id.
pub fn state_block_name(host: &dyn Host, state: BlockState) -> String {
    state.block().id(host)
}

/// Read a string block-state property (e.g. `"age"`) from a `BlockState`.
pub fn state_property(host: &dyn Host, state: BlockState, key: &str) -> Option<String> {
    let nbt = host.block_state_nbt(state)?;
    match nbt.get(&"Properties".into()) {
        Some(Tag::Compound(props)) => text(props, key),
        _ => None,
    }
}

/// Set a block state at `pos` inside the current dimension.
pub fn set_block_at(host: &mut dyn ServerHost, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else { return false };
    let dim = host.dimension();
    let Some(level) = host.level(dim) else { return false };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}

/// Replace the block at `pos` with `name`, then preserve its `axis` property when not `"y"`.
pub fn set_block_with_axis(host: &mut dyn ServerHost, pos: [i32; 3], name: &str, axis: &str) -> bool {
    if !set_block_at(host, pos, name) {
        return false;
    }
    if axis != "y" {
        let _ = host.set_block_property(pos, "axis", axis);
    }
    true
}

/// Read the `BlockState` at `pos` inside the current dimension.
pub fn block_state_at(host: &dyn ServerHost, pos: [i32; 3]) -> Option<BlockState> {
    let dim = host.dimension();
    let level = host.level(dim)?;
    level.block_state(host, pos)
}

/// Look up an `ItemKey` by string id (`namespace:path`).
pub fn item_key(host: &dyn Host, item_id: &str) -> Option<ItemKey> {
    host.item_keys().into_iter().find(|k| k.id(host) == item_id)
}

/// Create a fresh `ItemStack` by item id and count.
pub fn stack(host: &dyn Host, item_id: &str, count: u32) -> Option<ItemStack> {
    if count == 0 {
        return None;
    }
    ItemStack::new(item_key(host, item_id)?, count)
}

/// Read the compound a stack carries under custom component `name`.
pub fn component(stack: &ItemStack, name: &'static str) -> Option<Compound> {
    match stack.get(&Nbt(name))? {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

/// Write a compound into custom component `name` on `stack`.
pub fn set_component(stack: &mut ItemStack, name: &'static str, value: Compound) {
    let _ = stack.set(&Nbt(name), Tag::Compound(value));
}

/// Read a string field from a `Compound`.
pub fn text(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Write a string field into a `Compound`.
pub fn set_text(nbt: &mut Compound, key: &str, val: &str) {
    nbt.insert(key.into(), Tag::String(val.into()));
}

/// Read an i32 field from a `Compound`.
pub fn int(nbt: &Compound, key: &str) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Short(v)) => i32::from(*v),
        Some(Tag::Byte(v)) => i32::from(*v),
        Some(Tag::Long(v)) => *v as i32,
        _ => 0,
    }
}

/// Write an i32 field into a `Compound`.
pub fn set_int(nbt: &mut Compound, key: &str, val: i32) {
    nbt.insert(key.into(), Tag::Int(val));
}

/// Give `stack` to `player`, returning any remainder that did not fit.
pub fn give(host: &mut dyn ServerHost, player: u128, stack: ItemStack) -> Option<ItemStack> {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else { return Some(stack) };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else { return Some(stack) };
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let went = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
        .unwrap_or(0);
    resource.to_stack(count - went.min(count))
}

/// Xorshift64 pseudo-random draw for gameplay rolls (pollen yield, fallback drop, etc.).
pub fn roll(state: &AtomicU64) -> u64 {
    let mut x = state.load(Ordering::Relaxed);
    if x == 0 {
        x = 0x9E37_79B9_7F4A_7C15;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    state.store(x, Ordering::Relaxed);
    x
}

/// Convert an `ItemStack` slot to a pure-Rust `rules::Stack` descriptor.
pub fn to_rule_stack(host: &dyn Host, slot: &Option<ItemStack>) -> Option<crate::rules::Stack> {
    slot.as_ref().map(|s| crate::rules::Stack::new(id(host, s), s.count()))
}

/// Apply a pure-Rust `rules::Stack` back onto an `ItemStack` slot, preserving existing stack metadata when possible.
pub fn sync_rule_stack(host: &dyn Host, slot: &mut Option<ItemStack>, wanted: &Option<crate::rules::Stack>) {
    match wanted {
        None => *slot = None,
        Some(w) => {
            if let Some(existing) = slot.as_mut()
                && id(host, existing) == w.item
            {
                let _ = existing.set_count(w.count);
                return;
            }
            *slot = stack(host, &w.item, w.count);
        }
    }
}
