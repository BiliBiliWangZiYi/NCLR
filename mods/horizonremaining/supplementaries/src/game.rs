//! Thin helpers bridging Supplementaries rules and Horizon host traits.

use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Lock a mutex cleanly, recovering from poison instead of panicking.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct RegistryNames {
    items: HashMap<ItemKey, &'static str>,
    blocks: HashMap<BlockKey, &'static str>,
}

static NAMES: OnceLock<RegistryNames> = OnceLock::new();

fn names(host: &dyn Host) -> &'static RegistryNames {
    NAMES.get_or_init(|| {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let items = host
            .item_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        let blocks = host
            .block_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        RegistryNames { items, blocks }
    })
}

/// Resolve an item stack's registry id (`ns:path`), or `""` if unknown.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    names(host).items.get(&stack.item()).copied().unwrap_or("")
}

/// Resolve a `BlockKey`'s registry id (`ns:path`), or `""` if unknown.
#[allow(dead_code)]
pub fn block_id_from_key(host: &dyn Host, key: BlockKey) -> &'static str {
    names(host).blocks.get(&key).copied().unwrap_or("")
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Broadcast a plain chat message to all online players.
pub fn broadcast(host: &mut dyn ServerHost, text: impl Into<String>) {
    let _ = host.messages().broadcast(Text::literal(text.into()));
}

/// Set a block state by id/state string at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else {
        return false;
    };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}

/// Update a single property on the block currently at `pos`, preserving all other properties.
pub fn set_block_property(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    key: &str,
    value: &str,
) -> bool {
    let Some(current) = get_block_state_name(host, level, pos) else {
        return false;
    };
    let Some(updated) = crate::rules::with_state_property(&current, key, value) else {
        return false;
    };
    set_block(host, level, pos, &updated)
}

/// Read the block state at `pos`.
pub fn get_block_state(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<BlockState> {
    level.block_state(host, pos)
}

/// Read the block state name string at `pos` (via `BlockStatesHost::block_state_string`).
pub fn get_block_state_name(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let state = get_block_state(host, level, pos)?;
    host.block_state_string(state)
}

/// Read the canonical block ID (`ns:path`, stripped of `[props]`) at `pos`.
pub fn get_block_id(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let name = get_block_state_name(host, level, pos)?;
    Some(name.split('[').next().unwrap_or(&name).to_string())
}

/// Read the active level for the server's current dimension.
pub fn server_level(host: &dyn ServerHost) -> Option<LevelRef> {
    host.level(host.dimension())
}

/// Read the level for a `LevelDimension`.
pub fn level_for(host: &dyn ServerHost, dim: LevelDimension) -> Option<LevelRef> {
    host.level(dim.key().id())
}

/// Read the canonical dimension string (`minecraft:overworld`, etc.) from a `LevelDimension`.
pub fn dim_key_from(dim: LevelDimension) -> String {
    dim.key().id().to_string()
}

/// Read the server's current dimension string (`minecraft:overworld`, etc.).
pub fn dim_key(host: &dyn ServerHost) -> String {
    host.dimension().to_string()
}

/// Read the current level's `game_time` (ticks), defaulting to 0 if unavailable.
pub fn game_time(host: &dyn ServerHost) -> u64 {
    server_level(host)
        .and_then(|lvl| lvl.game_time(host))
        .unwrap_or(0)
        .max(0) as u64
}

/// Read the current level's `day_time` (ticks), defaulting to 0 if unavailable.
pub fn day_time(host: &dyn ServerHost) -> u64 {
    server_level(host)
        .and_then(|lvl| lvl.day_time(host))
        .unwrap_or(0)
        .max(0) as u64
}

/// Read the strongest redstone neighbor signal reaching `pos` (`0..=15`).
pub fn best_neighbor_signal(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> u8 {
    level
        .best_neighbor_signal(host, pos)
        .unwrap_or(0)
        .clamp(0, 15) as u8
}

/// Read `(is_raining, is_thundering)` for a level.
pub fn weather_flags(host: &dyn Host, level: LevelRef) -> (bool, bool) {
    (
        level.is_raining(host).unwrap_or(false),
        level.is_thundering(host).unwrap_or(false),
    )
}

/// Read a player's world position if online.
pub fn player_pos(host: &dyn Host, player: u128) -> Option<[f64; 3]> {
    host.player(player)?.entity().position(host)
}

/// Return true if the player is currently crouching/sneaking.
pub fn player_crouching(host: &dyn Host, player: u128) -> bool {
    host.player(player)
        .and_then(|p| p.entity().is_crouching(host))
        .unwrap_or(false)
}

/// Helper for turning a `BlockHit` face into a `[dx, dy, dz]` offset.
pub fn neighbor_pos(pos: [i32; 3], face: [i32; 3]) -> [i32; 3] {
    [pos[0] + face[0], pos[1] + face[1], pos[2] + face[2]]
}

/// Read an integer tag from an NBT compound.
#[allow(dead_code)]
pub fn nbt_int(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// Read a string tag from an NBT compound.
#[allow(dead_code)]
pub fn nbt_str(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Deterministic position key including dimension id (`minecraft:overworld`, etc.).
pub type PosKey = (String, [i32; 3]);
