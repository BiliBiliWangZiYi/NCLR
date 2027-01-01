//! Thin helpers bridging Draconic Evolution rules and Horizon host traits.
use mod_api::*;
use std::sync::{Mutex, MutexGuard};

/// Acquire a mutex guard cleanly even after poisoning.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Resolve an item key from a qualified identifier string.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    let parsed = Identifier::parse(id).ok()?;
    host.item_key(&parsed)
}

/// Read the qualified item id of an [`ItemStack`].
#[allow(dead_code)]
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Read the qualified block id of a block handle.
pub fn block_name(host: &dyn Host, block: Option<BlockKey>) -> String {
    block.map(|b| b.id(host)).unwrap_or_default()
}

/// Give a stack to a player if online using Horizon's `ENTITY_ITEMS` transaction capability.
#[allow(dead_code)]
pub fn give(host: &mut dyn ServerHost, player: u128, item: &str, count: u32) -> bool {
    let Some(key) = item_key(&*host, item) else {
        return false;
    };
    let Some(stack) = ItemStack::new(key, count) else {
        return false;
    };
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return false;
    };
    let resource = ItemResource::of(&stack);
    let total = stack.count();
    let moved = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, total)))
        .unwrap_or(0);
    moved == total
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

/// Format large FE/OP values cleanly for player feedback.
pub fn fmt_energy(v: i64) -> String {
    if v >= 1_000_000_000_000 {
        format!("{:.2}T OP", v as f64 / 1e12)
    } else if v >= 1_000_000_000 {
        format!("{:.2}B OP", v as f64 / 1e9)
    } else if v >= 1_000_000 {
        format!("{:.2}M OP", v as f64 / 1e6)
    } else if v >= 1_000 {
        format!("{:.1}K OP", v as f64 / 1e3)
    } else {
        format!("{v} OP")
    }
}
