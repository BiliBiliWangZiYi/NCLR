//! Thin helpers bridging `rules.rs` and Horizon host traits.

use mod_api::*;

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Look up an `ItemKey` by namespaced item ID string.
pub fn item_key(host: &dyn Host, item_id: &str) -> Option<ItemKey> {
    let id = Identifier::parse(item_id).ok()?;
    host.item_key(&id)
}

/// Look up an `ItemStack` by namespaced item ID.
pub fn stack(host: &dyn Host, item_id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, item_id)?, count)
}

/// Give `count` of `item_id` to `player` via the `ENTITY_ITEMS` capability transaction.
pub fn give_item(host: &mut dyn ServerHost, player: u128, item_id: &str, count: u32) -> bool {
    let Some(st) = stack(host, item_id, count) else { return false };
    let Some(entity) = host.player(player).map(PlayerRef::entity) else { return false };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else { return false };
    let resource = ItemResource::of(&st);
    let inserted = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
        .unwrap_or(0);
    inserted > 0
}

/// Drop `count` of `item_id` as an item entity at `pos` (falls back to `give_item`).
pub fn pop_item(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [i32; 3],
    item_id: &str,
    count: u32,
    fallback_player: Option<u128>,
) {
    let Some(st) = stack(host, item_id, count) else { return };
    if let Some(item_nbt) = st.to_nbt(host) {
        let mut nbt = Compound::new();
        nbt.insert("Item".into(), Tag::Compound(item_nbt));
        nbt.insert("PickupDelay".into(), Tag::Short(10));
        let at = [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
        ];
        if host.summon(dimension, "minecraft:item", at, nbt).is_some() {
            return;
        }
    }
    if let Some(player) = fallback_player {
        let _ = give_item(host, player, item_id, count);
    }
}

/// Parse the block ID (before `[`) from `BlockState`.
pub fn state_block_id(host: &dyn Host, state: BlockState) -> Option<String> {
    let full = host.block_state_string(state)?;
    Some(full.split('[').next().unwrap_or(&full).to_string())
}

/// Read one property value from a `BlockState`'s string form (`ns:id[k=v,...]`).
pub fn state_prop(host: &dyn Host, state: BlockState, prop: &str) -> Option<String> {
    let full = host.block_state_string(state)?;
    let (_, rest) = full.split_once('[')?;
    let inner = rest.strip_suffix(']').unwrap_or(rest);
    for pair in inner.split(',') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == prop {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// Format all properties from `state` as a `(key, val)` list.
pub fn state_props(host: &dyn Host, state: BlockState) -> Vec<(String, String)> {
    let Some(full) = host.block_state_string(state) else { return Vec::new() };
    let Some((_, rest)) = full.split_once('[') else { return Vec::new() };
    let inner = rest.strip_suffix(']').unwrap_or(rest);
    inner
        .split(',')
        .filter_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            Some((k.to_string(), v.to_string()))
        })
        .collect()
}

/// Read a boolean property from `state`.
pub fn state_bool(host: &dyn Host, state: BlockState, prop: &str) -> bool {
    state_prop(host, state, prop).is_some_and(|v| v == "true")
}

/// Read a u8 integer property encoded as string/enum from `state`.
pub fn state_u8(host: &dyn Host, state: BlockState, prop: &str) -> u8 {
    state_prop(host, state, prop)
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(0)
}

/// Set a block state by id at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else { return false };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}

/// Set a block state on a `LevelWriteHost` (for `random_tick`).
pub fn set_block_write(level: &mut dyn LevelWriteHost, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = level.block_state_id(name) else { return false };
    level.set_block(pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
}

/// Extract item ID from an optional `ItemStack`.
pub fn stack_id(host: &dyn Host, stack: Option<&ItemStack>) -> String {
    stack.map(|s| s.item().id(host)).unwrap_or_default()
}
