//! Thin helpers bridging Expanded AE rules and Horizon host traits.
use crate::rules::ExpTier;
use mod_api::*;
use std::collections::{HashSet, VecDeque};

/// Maximum blocks scanned when summing a connected crafting CPU cluster.
pub const MAX_CLUSTER_SCAN: usize = 128;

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

/// Return the namespaced item id of a stack, if readable.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Return the namespaced block id at `pos` in the given level, if loaded.
pub fn block_id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level
        .block_state(host, pos)
        .map(|s| s.block().id(host))
}

/// Read a string field from a block entity's saved NBT compound.
pub fn read_nbt_string(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => s.to_string().ok(),
        _ => None,
    }
}

/// Write a string field into a block entity's saved NBT compound.
pub fn write_nbt_string(nbt: &mut Compound, key: &str, value: String) {
    nbt.insert(key.into(), Tag::String(value.as_str().into()));
}

/// BFS flood-fill over adjacent `expandedae:exp_crafting_*` blocks to aggregate cluster tiers.
pub fn scan_crafting_cluster(host: &dyn Host, level: LevelRef, start: [i32; 3]) -> Vec<ExpTier> {
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    let mut tiers = Vec::new();
    queue.push_back(start);
    visited.insert(start);

    while let Some(pos) = queue.pop_front() {
        if tiers.len() >= MAX_CLUSTER_SCAN {
            break;
        }
        let Some(id) = block_id_at(host, level, pos) else {
            continue;
        };
        let Some(tier) = ExpTier::from_block_id(&id) else {
            continue;
        };
        tiers.push(tier);
        let [x, y, z] = pos;
        for next in [
            [x + 1, y, z],
            [x - 1, y, z],
            [x, y + 1, z],
            [x, y - 1, z],
            [x, y, z + 1],
            [x, y, z - 1],
        ] {
            if visited.insert(next) {
                queue.push_back(next);
            }
        }
    }
    tiers
}
