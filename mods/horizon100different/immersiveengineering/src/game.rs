//! Thin helpers bridging clean-room IE rules and Horizon 26.4.1 host traits.

use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct RegistryNames {
    blocks: HashMap<BlockKey, &'static str>,
    items: HashMap<ItemKey, &'static str>,
}

static NAMES: OnceLock<RegistryNames> = OnceLock::new();

fn names(host: &dyn Host) -> &'static RegistryNames {
    NAMES.get_or_init(|| {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let blocks = host
            .block_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        let items: HashMap<ItemKey, &'static str> = host
            .item_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        RegistryNames { blocks, items }
    })
}

/// Resolve a block's canonical id (`immersiveengineering:cokebrick`), or `""`.
pub fn block_name(host: &dyn Host, block: Option<BlockKey>) -> &'static str {
    block
        .and_then(|b| names(host).blocks.get(&b).copied())
        .unwrap_or("")
}

/// Resolve the block id at `pos` in the given level.
pub fn block_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> String {
    block_name(host, level.block(host, pos)).to_string()
}

/// Resolve an item's canonical id (`immersiveengineering:hammer`), or `""`.
pub fn item_name(host: &dyn Host, item: ItemKey) -> &'static str {
    names(host).items.get(&item).copied().unwrap_or("")
}

/// Resolve a stack's item id.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    item_name(host, stack.item())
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

/// Map a Horizon face normal `[i32; 3]` to IE face index `0..=5`.
pub const fn face_index(face: [i32; 3]) -> usize {
    match face {
        [0, -1, 0] => 0,
        [0, 1, 0] => 1,
        [0, 0, -1] => 2,
        [0, 0, 1] => 3,
        [-1, 0, 0] => 4,
        [1, 0, 0] => 5,
        _ => 1,
    }
}

/// Active dimension id string (`minecraft:overworld`, etc.).
pub fn dimension_id(host: &dyn ServerHost) -> String {
    host.dimension().to_string()
}

/// Read an unsigned integer tag from a block entity's compound data.
#[allow(dead_code)]
pub fn tag_u32(tag: &Compound, key: &str) -> u32 {
    let jkey = key.into();
    match tag.get(&jkey) {
        Some(Tag::Int(v)) => (*v).max(0) as u32,
        Some(Tag::Long(v)) => (*v).clamp(0, i64::from(u32::MAX)) as u32,
        _ => 0,
    }
}

/// Write an unsigned integer tag into a block entity's compound data.
#[allow(dead_code)]
pub fn set_tag_u32(tag: &mut Compound, key: &str, value: u32) {
    tag.insert(key.into(), Tag::Int(value.min(i32::MAX as u32) as i32));
}
