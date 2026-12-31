//! Thin helpers bridging pure rules and Horizon 0342a42 host traits.

use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Acquire a mutex guard, recovering transparently from poisoning.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Cached registry names for fast id lookups.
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
        let blocks = host
            .block_keys()
            .into_iter()
            .map(|k| (k, leak(k.id(host))))
            .collect();
        Names { items, item_keys, blocks }
    })
}

/// Return an item's namespaced string id, or `""` if unknown.
pub fn item_id(host: &dyn Host, item: ItemKey) -> &'static str {
    names(host).items.get(&item).copied().unwrap_or("")
}

/// Return a block's namespaced string id, or `""` if unknown.
pub fn block_id(host: &dyn Host, block: BlockKey) -> &'static str {
    names(host).blocks.get(&block).copied().unwrap_or("")
}

/// Build an `ItemStack` by namespaced id.
pub fn stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    let key = names(host).item_keys.get(id).copied()?;
    ItemStack::new(key, count)
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Set a block state by id at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else { return false };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}

/// Drop an item stack at world position `(x, y, z)`.
pub fn drop_item(host: &mut dyn ServerHost, level: LevelRef, pos: [f64; 3], id: &str, count: u32) {
    if let Some(s) = stack(host, id, count) {
        let _ = level.spawn_item(host, pos[0], pos[1], pos[2], s, 10);
    }
}

/// Give a stack (optionally with custom display name) to a player, dropping at `fallback_pos` if refused.
pub fn give_or_drop_item(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    fallback_pos: [f64; 3],
    id: &str,
    count: u32,
    display_name: Option<&str>,
) {
    let Some(mut s) = stack(host, id, count) else {
        return;
    };
    if let Some(name) = display_name {
        let label = Text::literal(name.to_owned());
        let _ = s.set_display(host, Some(&label), &[]);
    }
    if player.give_stack(host, s.clone()).is_err() {
        let _ = level.spawn_item(host, fallback_pos[0], fallback_pos[1], fallback_pos[2], s, 10);
    }
}

/// Consume 1 item of `expected_id` from the player's selected hotbar slot (no-op in Creative).
/// Optionally grants `replacement_id` (e.g. empty `minecraft:bucket`).
pub fn consume_selected_item(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player_uuid: u128,
    expected_id: &str,
    replacement_id: Option<&str>,
    fallback_pos: [f64; 3],
) {
    let Some(player) = host.player(player_uuid) else {
        return;
    };
    if matches!(player.game_mode(host), Some(GameMode::Creative)) {
        return;
    }
    let Some(sel) = player.selected_slot(host) else {
        return;
    };
    let slot_idx = sel as u32;
    let current = player
        .inventory_slots(host)
        .and_then(|slots| slots.into_iter().find(|(i, _)| *i == slot_idx).map(|(_, s)| s));
    let Some(mut st) = current else {
        return;
    };
    if item_id(host, st.item()) != expected_id {
        return;
    }
    if st.count() <= 1 {
        let repl = replacement_id.and_then(|id| stack(host, id, 1));
        let _ = player.set_inventory_slot(host, slot_idx, repl);
    } else {
        let _ = st.set_count(st.count() - 1);
        let _ = player.set_inventory_slot(host, slot_idx, Some(st));
        if let Some(id) = replacement_id {
            give_or_drop_item(host, level, player, fallback_pos, id, 1, None);
        }
    }
}

/// Spawn a mob entity by id at `pos`.
pub fn spawn_mob(host: &mut dyn ServerHost, level: LevelRef, kind: &str, pos: [f64; 3]) -> bool {
    level.spawn_mob(host, kind, pos, SpawnReason::Spawner).is_some()
}

/// Give XP points to a player.
pub fn give_xp(host: &mut dyn ServerHost, player: u128, points: u32) -> bool {
    match host.player(player) {
        Some(p) => p.give_experience_points(host, points),
        None => false,
    }
}
