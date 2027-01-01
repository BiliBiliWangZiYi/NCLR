//! Thin host helpers bridging pure rules and Horizon `mod_api` traits.

use crate::rules::{self, WeatherState};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::sync::atomic::{AtomicU64, Ordering};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Cached registry IDs read once from the host.
struct Names {
    items: HashMap<ItemKey, &'static str>,
    item_keys: HashMap<&'static str, ItemKey>,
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
        Names { items, item_keys }
    })
}

/// Look up an item's namespaced ID (`"everythingcopper:copper_sword"`).
pub fn item_id(host: &dyn Host, key: ItemKey) -> &'static str {
    names(host).items.get(&key).copied().unwrap_or("")
}

/// Look up a stack's item ID.
pub fn stack_item_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    item_id(host, stack.item())
}

/// Look up a block's namespaced ID from a `BlockState` via `LevelHost::state_block`.
pub fn block_state_name(level: &dyn LevelHost, state: BlockState) -> String {
    level.state_block(state).unwrap_or("").to_string()
}

/// Create a plain `ItemStack` by ID and count.
pub fn make_stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    let key = *names(host).item_keys.get(id)?;
    ItemStack::new(key, count)
}

/// Raw NBT wrapper for reading/writing custom data components on an `ItemStack`.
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

/// Read an item's oxidation stage component (`WeatherState::Unaffected` if absent).
pub fn read_item_age(stack: &ItemStack) -> WeatherState {
    match stack.get(&NbtComponent(rules::COMPONENT_OXIDATION_STATE)) {
        Some(Tag::String(s)) => WeatherState::parse(&s.to_string_lossy()).unwrap_or_default(),
        _ => WeatherState::Unaffected,
    }
}

/// Read an item's waxed component (`false` if absent).
pub fn read_item_waxed(stack: &ItemStack) -> bool {
    match stack.get(&NbtComponent(rules::COMPONENT_WAXED)) {
        Some(Tag::Byte(b)) => b != 0,
        _ => false,
    }
}

/// Write an item's oxidation stage component.
pub fn write_item_age(stack: &mut ItemStack, age: WeatherState) {
    let _ = stack.set(
        &NbtComponent(rules::COMPONENT_OXIDATION_STATE),
        Tag::String(age.as_str().into()),
    );
}

/// Write an item's waxed component.
pub fn write_item_waxed(stack: &mut ItemStack, waxed: bool) {
    let _ = stack.set(
        &NbtComponent(rules::COMPONENT_WAXED),
        Tag::Byte(if waxed { 1 } else { 0 }),
    );
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Set a block state by ID at `pos` in `level`.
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

/// Set a block at `pos` to `next_id` while preserving compatible blockstate properties from `cur_state`.
pub fn set_block_preserving_state(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    cur_state: BlockState,
    next_id: &str,
) -> bool {
    let next_state = host
        .block_state_nbt(cur_state)
        .and_then(|mut nbt| {
            nbt.insert("Name".into(), Tag::String(next_id.into()));
            host.block_state_from_nbt(&nbt)
        })
        .or_else(|| host.block_state_id(next_id));
    let Some(state) = next_state else {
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

/// Set a block at `pos` to `next_id` via `LevelWriteHost`, preserving properties when possible.
pub fn set_block_write_preserving_state(
    level: &mut dyn LevelWriteHost,
    pos: [i32; 3],
    cur_state: BlockState,
    next_id: &str,
) -> bool {
    let next_state = level
        .state_string(cur_state)
        .and_then(|s| level.block_state_id(&rules::replace_block_state_name(&s, next_id)))
        .or_else(|| level.block_state_id(next_id));
    let Some(state) = next_state else {
        return false;
    };
    level.set_block(
        pos,
        state,
        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
    )
}

/// Give `stack` to `player` via `ENTITY_ITEMS` transaction.
pub fn give(host: &mut dyn ServerHost, player: u128, stack: ItemStack) {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return;
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return;
    };
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let _ = host.transaction(|host, tx| {
        let size = items.size(host);
        let mut left = count;
        for slot in 0..size {
            if left == 0 {
                break;
            }
            left -= items.insert(host, tx, slot, &resource, left);
        }
        Ok::<(), ()>(())
    });
}

/// Consume 1 item from `player`'s `hand` unless they are in creative mode.
pub fn consume_one_in_hand(host: &mut dyn ServerHost, player: u128, hand: Hand) -> bool {
    let Some(p) = host.player(player) else {
        return false;
    };
    let entity = p.entity();
    let Some(living) = host.living(entity) else {
        return false;
    };
    if p.is_creative(host) == Some(true) {
        return true;
    }
    let Some(held) = living.hand_item(host, hand) else {
        return false;
    };
    let left = held.shrink(1);
    living
        .set_hand_item(host, hand, left)
        .is_ok_and(|changed| changed)
}

/// Fast xorshift64 uniform float in `[0.0, 1.0)`.
pub fn roll_unit(seed: &AtomicU64) -> f32 {
    let mut x = seed.load(Ordering::Relaxed);
    if x == 0 {
        x = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
            | 1;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    seed.store(x, Ordering::Relaxed);
    ((x >> 40) as f32) / ((1u32 << 24) as f32)
}

/// Read an integer tag from an NBT compound.
pub fn nbt_u32(nbt: &Compound, key: &str) -> u32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => (*v).max(0) as u32,
        Some(Tag::Short(v)) => (*v).max(0) as u32,
        Some(Tag::Byte(v)) => (*v).max(0) as u32,
        _ => 0,
    }
}

/// Read a string tag from an NBT compound.
pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}
