//! Thin helpers bridging Rechiseled domain rules and Horizon host traits.

use crate::rules;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Cached registry lookup mapping item/block keys to their string identifiers.
pub struct Names {
    items: HashMap<ItemKey, &'static str>,
    item_keys: HashMap<&'static str, ItemKey>,
    blocks: HashMap<BlockKey, &'static str>,
}

static NAMES: OnceLock<Names> = OnceLock::new();

fn names(host: &dyn Host) -> &'static Names {
    NAMES.get_or_init(|| {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let items: HashMap<ItemKey, &'static str> =
            host.item_keys().into_iter().map(|k| (k, leak(k.id(host)))).collect();
        let item_keys = items.iter().map(|(k, n)| (*n, *k)).collect();
        let blocks: HashMap<BlockKey, &'static str> =
            host.block_keys().into_iter().map(|k| (k, leak(k.id(host)))).collect();
        Names { items, item_keys, blocks }
    })
}

/// An item's string ID (`minecraft:stone`), or `""` if unknown.
pub fn item_name(host: &dyn Host, item: ItemKey) -> &'static str {
    names(host).items.get(&item).copied().unwrap_or("")
}

/// A stack's item ID.
pub fn stack_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    item_name(host, stack.item())
}

/// Look up an `ItemKey` by string ID.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    names(host).item_keys.get(id).copied()
}

/// A block's string ID, or `""` if none/unknown.
pub fn block_name(host: &dyn Host, block: Option<BlockKey>) -> &'static str {
    block.and_then(|b| names(host).blocks.get(&b).copied()).unwrap_or("")
}

/// Create a plain `ItemStack` of `count` `id`.
pub fn stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    if count == 0 {
        return None;
    }
    ItemStack::new(item_key(host, id)?, count)
}

/// NBT string data component helper.
pub struct StrComponent(pub &'static str);

impl Component for StrComponent {
    type Value = String;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<String> {
        match value {
            Tag::String(s) => Some(s.to_string_lossy()),
            _ => None,
        }
    }

    fn encode(&self, value: String) -> Tag {
        Tag::String(value.as_str().into())
    }
}

/// Read persisted `ChiselState` from a chisel item stack.
pub fn load_chisel_state(stack: &ItemStack) -> rules::ChiselState {
    stack
        .get(&StrComponent(rules::STATE_COMPONENT))
        .map(|s| rules::ChiselState::decode(&s))
        .unwrap_or_default()
}

/// Write persisted `ChiselState` onto a chisel item stack.
pub fn save_chisel_state(stack: &mut ItemStack, state: &rules::ChiselState) {
    let _ = stack.set(&StrComponent(rules::STATE_COMPONENT), state.encode());
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Insert `stack` into `player`'s inventory via `ENTITY_ITEMS`. Returns leftover if full.
pub fn give(host: &mut dyn ServerHost, player: u128, stack: ItemStack) -> Option<ItemStack> {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return Some(stack);
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return Some(stack);
    };
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let went = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
        .unwrap_or(0);
    resource.to_stack(count - went.min(count))
}

/// Read the player's living entity ref.
pub fn living(host: &dyn Host, player: u128) -> Option<LivingRef> {
    let entity = host.player(player)?.entity();
    host.living(entity)
}

/// Whether the player is holding shift/sneaking.
pub fn is_sneaking(host: &dyn Host, player: u128) -> bool {
    host.player(player)
        .and_then(|p| p.entity().is_shift_key_down(host))
        .unwrap_or(false)
}

/// Set a block state at `pos` while preserving compatible properties (`axis`, `type`,
/// `facing`, `half`, `shape`) from the previous block state at `pos`.
pub fn set_block_preserving(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    old_shape: rules::BlockShape,
    new_block_id: &str,
) -> bool {
    let mut props: Vec<(&'static str, String)> = Vec::new();
    for &prop in old_shape.preserved_properties() {
        if let Some(val) = level.block_property(host, pos, prop) {
            props.push((prop, val));
        }
    }
    let state = if props.is_empty() {
        host.block_state_id(new_block_id)
    } else {
        let spec = props
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(",");
        host.block_state_id(&format!("{new_block_id}[{spec}]"))
            .or_else(|| host.block_state_id(new_block_id))
    };
    let Some(state) = state else {
        return false;
    };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}

/// Play the chiseling sound at `pos`.
pub fn play_chisel_sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    let _ = level.play_sound(
        host,
        "minecraft:ui.stonecutter.take_result",
        at,
        SoundSource::Blocks,
        0.7,
        1.1,
    );
}
