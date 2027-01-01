//! Thin helpers bridging pure rules and Horizon host traits.

use mod_api::*;
use std::sync::{Mutex, MutexGuard};

/// Lock a mutex cleanly, recovering from poison.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Get a block's registry name at `pos`, if loaded.
pub fn block_id_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let state = level.block_state(host, pos)?;
    let s = host.block_state_string(state)?;
    Some(base_block_id(&s).to_string())
}

/// Get a block's full state string at `pos`, if loaded.
pub fn block_state_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let state = level.block_state(host, pos)?;
    host.block_state_string(state)
}

/// Set a block state by id or full state string at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state_str: &str) -> bool {
    let Some(state) = host.block_state_id(state_str) else {
        return false;
    };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}

/// Parse a `namespace:path[k=v,...]` block state string into its base block id.
pub fn base_block_id(state_str: &str) -> &str {
    state_str.split('[').next().unwrap_or(state_str)
}

/// Extract a property value from a `namespace:path[k=v,...]` string.
pub fn state_prop<'a>(state_str: &'a str, key: &str) -> Option<&'a str> {
    let props = state_str.split('[').nth(1)?.trim_end_matches(']');
    for pair in props.split(',') {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            return Some(v);
        }
    }
    None
}

/// Read an `i64` from NBT compound with default.
pub fn nbt_i64(nbt: &Compound, key: &str, default: i64) -> i64 {
    match nbt.get(&key.into()) {
        Some(Tag::Long(v)) => *v,
        Some(Tag::Int(v)) => i64::from(*v),
        Some(Tag::Short(v)) => i64::from(*v),
        Some(Tag::Byte(v)) => i64::from(*v),
        _ => default,
    }
}

/// Deterministic simple hash PRNG step so ticks never depend on wall-clock time.
pub fn mix_u32(seed: u64) -> u32 {
    let mut x = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (x ^ (x >> 31)) as u32
}

/// Offset a block position by a facing direction string.
pub fn offset_by_facing(pos: [i32; 3], facing: &str) -> [i32; 3] {
    let d = match facing {
        "down" => [0, -1, 0],
        "up" => [0, 1, 0],
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        _ => [0, 0, 0],
    };
    [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]
}

/// Simple inventory slot container with uniform input/output access.
pub fn simple_container(slots: usize, inputs: Vec<usize>, outputs: Vec<usize>) -> ModContainer {
    let all: Vec<usize> = (0..slots).collect();
    let mut faces: [Vec<usize>; 6] = std::array::from_fn(|_| all.clone());
    if !outputs.is_empty() {
        faces[0] = outputs.clone();
    }
    if !inputs.is_empty() {
        faces[1] = inputs.clone();
    }
    ModContainer {
        slots,
        faces,
        inputs,
        outputs,
        menu: None,
        ..Default::default()
    }
}
