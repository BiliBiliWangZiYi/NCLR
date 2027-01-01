//! Thin helpers bridging pure rules and Horizon host traits.

use mod_api::*;
use std::sync::{Mutex, MutexGuard};

/// Acquire a mutex guard without panicking on poison.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Return the namespaced id of an item stack.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Returns true if the player is currently in creative mode.
pub fn is_player_creative(host: &dyn ServerHost, player: u128) -> bool {
    host.player(player)
        .and_then(|p| p.is_creative(host))
        .unwrap_or(false)
}

/// Returns the `(id, level)` enchantments present on an optional tool stack.
pub fn tool_enchantments(tool: Option<&ItemStack>) -> Vec<(String, u32)> {
    tool.map(ItemStack::enchantments).unwrap_or_default()
}

/// Set a block state by id at `pos`.
#[allow(dead_code)]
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

/// Summon an entity at block center `pos` in the current dimension.
pub fn summon_at_block(host: &mut dyn ServerHost, kind: &str, pos: [i32; 3]) -> Option<u32> {
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    let dim = host.dimension().to_string();
    host.summon(&dim, kind, at, Compound::new())
}

/// Extract a string argument from a command invocation, handling `String` and `Id`.
pub fn cmd_id_arg(command: &CommandInvocation, name: &str) -> Option<String> {
    match command.argument(name)? {
        CommandArgumentValue::String(s) => Some(s.clone()),
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        _ => None,
    }
}

/// Extract an integer argument from a command invocation.
pub fn cmd_int_arg(command: &CommandInvocation, name: &str) -> Option<i32> {
    match command.argument(name)? {
        CommandArgumentValue::Integer(v) => Some(*v),
        CommandArgumentValue::Long(v) => i32::try_from(*v).ok(),
        _ => None,
    }
}
