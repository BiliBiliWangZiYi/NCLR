//! Thin helpers bridging pure rules and Horizon host traits.
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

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

/// Resolve an item stack's namespaced id (`excessive_utilities:solar_panel`).
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    names(host)
        .items
        .get(&stack.item())
        .copied()
        .unwrap_or("")
}

/// Resolve a block key's namespaced id.
pub fn block_id(host: &dyn Host, block: Option<BlockKey>) -> &'static str {
    let Some(b) = block else { return "" };
    names(host).blocks.get(&b).copied().unwrap_or("")
}

/// Resolve the namespaced id of the block at `pos` in `level`.
pub fn block_at_id(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> &'static str {
    block_id(host, level.block(host, pos))
}

/// Resolve the bare block id string from a `BlockState` (strips `[prop=val,...]`).
pub fn state_block_name(host: &dyn Host, state: BlockState) -> String {
    let Some(full) = host.block_state_string(state) else {
        return String::new();
    };
    full.split('[').next().unwrap_or("").to_string()
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Set a block state by id at `pos`.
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

/// Check if a block at `pos` is air.
pub fn is_air(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    matches!(
        block_at_id(host, level, pos),
        "" | "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}
