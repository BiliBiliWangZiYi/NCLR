//! Thin helpers bridging pure `rules` and Horizon host traits.

use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct Names {
    items: HashMap<ItemKey, &'static str>,
    item_keys: HashMap<&'static str, ItemKey>,
    blocks: HashMap<BlockKey, &'static str>,
    block_keys: HashMap<&'static str, BlockKey>,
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
        let blocks: HashMap<BlockKey, &'static str> = host
            .block_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        let block_keys = blocks.iter().map(|(k, n)| (*n, *k)).collect();
        Names {
            items,
            item_keys,
            blocks,
            block_keys,
        }
    })
}

/// An item's registry ID (`minecraft:bread`), or `""` if unknown.
pub fn item_name(host: &dyn Host, item: ItemKey) -> &'static str {
    names(host).items.get(&item).copied().unwrap_or("")
}

/// A stack's registry ID.
pub fn id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    item_name(host, stack.item())
}

/// Canonical block ID (`namespace:path`) for a `BlockState`, or `""` if unknown.
pub fn state_block_id(host: &dyn Host, state: BlockState) -> &'static str {
    let Some(full) = host.block_state_string(state) else {
        return "";
    };
    let bare = full.split('[').next().unwrap_or(&full);
    let n = names(host);
    n.block_keys
        .get(bare)
        .and_then(|k| n.blocks.get(k))
        .copied()
        .unwrap_or("")
}

/// The block ID at `pos` in `level` (for `Host`/`ServerHost` contexts).
pub fn block_id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> &'static str {
    let Some(state) = level.block_state(host, pos) else {
        return "";
    };
    state_block_id(host, state)
}

/// The block ID at `pos` directly on a `LevelHost` (e.g. `living_damage_pre`).
pub fn block_id_in_level(host: &dyn LevelHost, pos: [i32; 3]) -> String {
    let Some(state) = host.block_state(pos) else {
        return String::new();
    };
    host.state_block(state).unwrap_or("").to_string()
}

/// Build an `ItemStack` by registry ID.
pub fn stack(host: &dyn Host, item_id: &str, count: u32) -> Option<ItemStack> {
    let key = names(host).item_keys.get(item_id).copied()?;
    ItemStack::new(key, count)
}

/// Build the component patch for a vanilla water bottle.
pub fn water_bottle_components() -> Compound {
    let mut contents = Compound::new();
    contents.insert("potion".into(), Tag::String("minecraft:water".into()));
    let mut patch = Compound::new();
    patch.insert("minecraft:potion_contents".into(), Tag::Compound(contents));
    patch
}

/// Build a vanilla water bottle (`minecraft:potion` with `potion_contents = minecraft:water`).
pub fn water_bottle(host: &dyn Host) -> Option<ItemStack> {
    let mut st = stack(host, "minecraft:potion", 1)?;
    st.set_components(water_bottle_components()).ok()?;
    Some(st)
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Set a block state by ID at `pos`.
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

/// Give `stack` into `player`'s inventory; returns any leftover that didn't fit.
pub fn give(host: &mut dyn ServerHost, player: u128, stack: ItemStack) -> Option<ItemStack> {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return Some(stack);
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return Some(stack);
    };
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let went = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
        .unwrap_or(0);
    resource.to_stack(count - went.min(count))
}

/// Remove up to `count` of `item_id` from `player`'s inventory; returns how many were removed.
pub fn take_item(host: &mut dyn ServerHost, player: u128, item_id: &str, count: u32) -> u32 {
    if count == 0 {
        return 0;
    }
    let Some(sample) = stack(host, item_id, 1) else {
        return 0;
    };
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return 0;
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return 0;
    };
    let resource = ItemResource::of(&sample);
    host.transaction(|host, tx| Ok::<u32, ()>(items.extract_any(host, tx, &resource, count)))
        .unwrap_or(0)
}

/// Consume 1 item from `player`'s `hand` (no-op success in creative mode).
pub fn use_one(host: &mut dyn ServerHost, player: u128, hand: Hand) -> bool {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };
    let Some(living) = host.living(entity) else {
        return false;
    };
    let Some(held) = living.hand_item(host, hand) else {
        return false;
    };
    if host.player(player).and_then(|p| p.is_creative(host)) == Some(true) {
        return true;
    }
    let left = held.shrink(1);
    living.set_hand_item(host, hand, left).is_ok_and(|c| c)
}

/// Read an integer tag from an NBT compound.
pub fn nbt_i32(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// Read a boolean byte tag from an NBT compound.
pub fn nbt_bool(nbt: &Compound, key: &str) -> bool {
    nbt_i32(nbt, key).unwrap_or(0) != 0
}
