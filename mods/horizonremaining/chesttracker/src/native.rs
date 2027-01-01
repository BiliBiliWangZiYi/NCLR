//! What only the game's own code can answer; the module in `src/game` fills these in.
use mod_api::*;
use std::sync::OnceLock;

pub struct Bridge {
    /// How many bytes one `ItemStack.STREAM_CODEC` value takes.
    pub stack_length: fn(&[u8]) -> Option<usize>,
    /// `Block.BLOCK_STATE_REGISTRY.getId` of each block's default state.
    pub block_states: std::collections::HashMap<String, u32>,
}
static BRIDGE: OnceLock<Bridge> = OnceLock::new();

pub fn connect(bridge: Bridge) {
    _ = BRIDGE.set(bridge);
}
pub fn stack_length(_h: &dyn Host, bytes: &[u8]) -> Option<usize> {
    (BRIDGE.get()?.stack_length)(bytes)
}
pub fn block_state_network_id(_h: &dyn Host, block: &str) -> Option<u32> {
    BRIDGE.get()?.block_states.get(block).copied()
}
