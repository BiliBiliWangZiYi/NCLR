//! Thin helpers bridging pure rules and Horizon 0342a42 host traits.

use mod_api::*;
use std::sync::{Mutex, MutexGuard};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Resolve an item key to its namespaced ID (e.g. `"forbidden_arcanus:eternal_stella"`).
pub fn item_name(host: &dyn Host, item: ItemKey) -> String {
    item.id(host)
}

/// Resolve an item ID string to its `ItemKey`.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    let ident = Identifier::parse(id).ok()?;
    host.item_key(&ident)
}

/// Resolve a stack's item ID string.
pub fn id(host: &dyn Host, stack: &ItemStack) -> String {
    item_name(host, stack.item())
}

/// Resolve a block key to its namespaced ID.
pub fn block_name(host: &dyn Host, block: Option<BlockKey>) -> String {
    block.map(|b| b.id(host)).unwrap_or_default()
}

/// Construct a plain `ItemStack` by ID and count.
pub fn stack(host: &dyn Host, item_id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, item_id)?, count)
}

/// Raw NBT wrapper for custom `forbidden_arcanus:*` data components.
pub struct NbtComponent(pub &'static str);

impl Component for NbtComponent {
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

pub fn get_int_component(stack: &ItemStack, comp_id: &'static str) -> Option<i32> {
    match stack.get(&NbtComponent(comp_id))? {
        Tag::Int(v) => Some(v),
        Tag::Short(v) => Some(i32::from(v)),
        Tag::Byte(v) => Some(i32::from(v)),
        _ => None,
    }
}

pub fn set_int_component(stack: &mut ItemStack, comp_id: &'static str, value: i32) {
    let _ = stack.set(&NbtComponent(comp_id), Tag::Int(value));
}

pub fn get_str_component(stack: &ItemStack, comp_id: &'static str) -> Option<String> {
    match stack.get(&NbtComponent(comp_id))? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

pub fn set_str_component(stack: &mut ItemStack, comp_id: &'static str, value: &str) {
    let _ = stack.set(&NbtComponent(comp_id), Tag::String(value.into()));
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Set a block state by id at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else { return false };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}

/// Read a block ID at `pos`.
pub fn block_id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> String {
    block_name(host, level.block(host, pos))
}

/// Spawn an item entity cleanly at `pos`.
pub fn spawn_item(host: &mut dyn ServerHost, level: LevelRef, pos: [f64; 3], stack: ItemStack) {
    let _ = level.spawn_item(host, pos[0], pos[1], pos[2], stack, 10);
}

/// Give `stack` to `player`'s inventory via transactional `ENTITY_ITEMS`.
/// Returns any leftover stack that did not fit.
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

/// Consume 1 item from `player`'s `hand` (unless in creative mode).
pub fn consume_one(host: &mut dyn ServerHost, player: u128, hand: Hand) -> bool {
    let Some(p) = host.player(player) else { return false };
    let entity = p.entity();
    if p.game_mode(host) == Some(GameMode::Creative) {
        return true;
    }
    let Some(living) = host.living(entity) else { return false };
    let Some(mut held) = living.hand_item(host, hand) else { return false };
    if held.count() <= 1 {
        let _ = living.set_hand_item(host, hand, None);
    } else {
        let _ = held.set_count(held.count() - 1);
        let _ = living.set_hand_item(host, hand, Some(held));
    }
    true
}
