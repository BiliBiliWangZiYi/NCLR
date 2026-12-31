//! Thin helpers bridging pure rules and Horizon 0342a42 host traits (modeled on occultism-port/mod/src/game.rs).
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Lock a mutex, recovering if poisoned.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Registry ID lookup cache (keys stay stable for the lifetime of the process).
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
        let blocks: HashMap<BlockKey, &'static str> = host
            .block_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        Names { items, item_keys, blocks }
    })
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Resolve an `ItemStack`'s registry ID string (or empty string).
pub fn stack_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    names(host).items.get(&stack.item()).copied().unwrap_or("")
}

/// Resolve an `ItemKey` by registry ID string.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    names(host).item_keys.get(id).copied()
}

/// Resolve a `BlockKey`'s registry ID string (or empty string).
pub fn block_name(host: &dyn Host, key: Option<BlockKey>) -> &'static str {
    key.and_then(|k| names(host).blocks.get(&k).copied()).unwrap_or("")
}

/// Set a single boolean property (`lit`, `open`, `powered`) on the block at `pos` in place.
pub fn set_bool_prop(host: &mut dyn ServerHost, pos: [i32; 3], prop: &str, value: bool) -> bool {
    let val_str = if value { "true" } else { "false" };
    host.set_block_property(pos, prop, val_str)
}

/// Consume one item from `player`'s held `hand` (unless creative).
pub fn use_one(host: &mut dyn ServerHost, player: u128, hand: Hand) -> bool {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else { return false };
    let Some(living) = host.living(entity) else { return false };
    let Some(held) = living.hand_item(host, hand) else { return false };
    if host.player(player).and_then(|p| p.is_creative(host)) == Some(true) {
        return true;
    }
    let left = held.shrink(1);
    living.set_hand_item(host, hand, left).is_ok_and(|c| c)
}

/// Give an item stack to a player via `ENTITY_ITEMS` transaction, or drop it at their feet if full.
pub fn give_or_drop(host: &mut dyn ServerHost, player: u128, item_id: &str, count: u32) -> bool {
    let Some(key) = item_key(host, item_id) else { return false };
    let Some(stack) = ItemStack::new(key, count.clamp(1, 64)) else { return false };
    let Some(entity) = host.player(player).map(PlayerRef::entity) else { return false };
    let inserted = if let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) {
        let resource = ItemResource::of(&stack);
        let amt = stack.count();
        host.transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, amt)))
            .unwrap_or(0)
    } else {
        0
    };
    if inserted >= count {
        return true;
    }
    let rem = count - inserted;
    if let Some(at) = entity.position(host) {
        let dim = host.dimension().to_string();
        return drop_at(host, &dim, at, item_id, rem);
    }
    false
}

/// Spawn an item entity in `dim` at `at`.
pub fn drop_at(host: &mut dyn ServerHost, dim: &str, at: [f64; 3], item_id: &str, count: u32) -> bool {
    let Some(key) = item_key(host, item_id) else { return false };
    let Some(stack) = ItemStack::new(key, count.clamp(1, 64)) else { return false };
    let Some(item_nbt) = stack.to_nbt(host) else { return false };
    let mut nbt = Compound::new();
    nbt.insert("Item".into(), Tag::Compound(item_nbt));
    nbt.insert("PickupDelay".into(), Tag::Short(10));
    host.summon(dim, "minecraft:item", at, nbt).is_some()
}

/// Remove `count` items of `item_id` from a player's inventory via `ENTITY_ITEMS` transaction.
pub fn consume_player_item(host: &mut dyn ServerHost, player: u128, item_id: &str, count: u32) -> bool {
    let Some(key) = item_key(host, item_id) else { return false };
    let Some(stack) = ItemStack::new(key, 1) else { return false };
    let Some(entity) = host.player(player).map(PlayerRef::entity) else { return false };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else { return false };
    let resource = ItemResource::of(&stack);
    let taken = host
        .transaction(|host, tx| Ok::<u32, ()>(items.extract_any(host, tx, &resource, count)))
        .unwrap_or(0);
    taken >= count
}

/// Snapshot a player's inventory into `item_id -> total_count`.
pub fn snapshot_inventory(host: &dyn ServerHost, player: u128) -> std::collections::BTreeMap<String, u32> {
    let mut map = std::collections::BTreeMap::new();
    let Some(p) = host.player(player) else { return map };
    let Some(inv) = p.inventory(host) else { return map };
    for stack in inv {
        let id = stack_id(host, &stack);
        if !id.is_empty() {
            *map.entry(id.to_string()).or_insert(0) += stack.count();
        }
    }
    map
}

/// Resolve an item tag (with or without `#`) into member registry IDs via Horizon's tag store.
pub fn tag_items(host: &dyn Host, tag: &str) -> Vec<String> {
    let clean = tag.strip_prefix('#').unwrap_or(tag);
    let Ok(id) = Identifier::parse(clean) else {
        return Vec::new();
    };
    let Some(key) = host.tags().key(&id) else {
        return Vec::new();
    };
    host.tags()
        .items(key)
        .unwrap_or_default()
        .into_iter()
        .map(|k| k.id(host))
        .collect()
}

/// Play a sound effect at a block position in `dim`.
pub fn play_sound(host: &mut dyn ServerHost, dim: &str, sound: &str, pos: [i32; 3], volume: f32, pitch: f32) {
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    if let Some(level) = host.level(dim) {
        let _ = level.play_sound(host, sound, at, SoundSource::Blocks, volume, pitch);
    }
}
