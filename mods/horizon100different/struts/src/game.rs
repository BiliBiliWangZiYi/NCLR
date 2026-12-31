//! Thin helpers bridging `rules` and Horizon host traits.

use mod_api::*;
use std::sync::{Mutex, MutexGuard};

/// Lock a mutex, recovering from poisoning.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Set a block state by id at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else { return false };
    level
        .set_block(
            host,
            pos,
            state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false)
}

/// Clear a block at `pos` to `minecraft:air`.
pub fn clear_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    set_block(host, level, pos, "minecraft:air")
}

/// Check if a block state belongs to `expected_block_id`.
pub fn is_block(level: &dyn LevelHost, state: BlockState, expected_block_id: &str) -> bool {
    level.state_block(state) == Some(expected_block_id)
}

/// Return the command feedback line and emit it via `host.commands().feedback`.
pub fn reply(host: &mut dyn ServerHost, msg: impl Into<String>) {
    let text = Text::literal(msg.into());
    let _ = host.commands().feedback(text);
}
