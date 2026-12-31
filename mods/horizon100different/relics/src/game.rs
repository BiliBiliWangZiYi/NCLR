//! Thin helpers bridging `rules` and Horizon host traits.

use crate::rules::{self, RelicSpec, RelicState, RELIC_DATA_COMPONENT};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Cached mapping between Horizon registry keys and string IDs.
struct Names {
    items: HashMap<ItemKey, &'static str>,
    item_keys: HashMap<&'static str, ItemKey>,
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
        Names { items, item_keys }
    })
}

/// Resolve an item key to its string ID (`relics:leafy_mantle`).
pub fn item_name(host: &dyn Host, key: ItemKey) -> &'static str {
    names(host).items.get(&key).copied().unwrap_or("")
}

/// Resolve an item string ID to its registry key.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    names(host).item_keys.get(id).copied()
}

/// Resolve a stack's item string ID.
pub fn stack_id(host: &dyn Host, stack: &ItemStack) -> &'static str {
    item_name(host, stack.item())
}

/// Create a plain stack by item string ID.
pub fn make_stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, id)?, count)
}

/// Data component wrapper storing serialized [`RelicState`] as a string NBT tag.
pub struct RelicDataComponent;

impl Component for RelicDataComponent {
    type Value = Tag;

    fn id(&self) -> &str {
        RELIC_DATA_COMPONENT
    }

    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }

    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// Read [`RelicState`] from an ItemStack, or synthesize a deterministic default from `seed`.
pub fn read_relic_state(stack: &ItemStack, spec: &RelicSpec, seed: u64) -> RelicState {
    if let Some(Tag::String(raw)) = stack.get(&RelicDataComponent)
        && let Some(mut state) = RelicState::decode(&raw.to_string_lossy())
    {
        state.ensure_schema(spec, seed);
        return state;
    }
    RelicState::new_rolled(spec, seed)
}

/// Read [`RelicState`] only if already serialized on the stack.
pub fn try_read_relic_state(stack: &ItemStack) -> Option<RelicState> {
    if let Some(Tag::String(raw)) = stack.get(&RelicDataComponent) {
        RelicState::decode(&raw.to_string_lossy())
    } else {
        None
    }
}

/// Write [`RelicState`] onto an ItemStack.
pub fn write_relic_state(stack: &mut ItemStack, state: &RelicState) {
    let encoded = state.encode();
    let _ = stack.set(&RelicDataComponent, Tag::String(encoded.as_str().into()));
}

/// Create a freshly rolled relic ItemStack.
pub fn make_relic_stack(host: &dyn Host, spec: &RelicSpec, seed: u64) -> Option<ItemStack> {
    let mut stack = make_stack(host, &spec.item_id(), 1)?;
    let state = RelicState::new_rolled(spec, seed);
    write_relic_state(&mut stack, &state);
    Some(stack)
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Find the player's currently held relic (selected hotbar slot first, then offhand slot 40).
pub fn held_relic_slot(
    host: &dyn Host,
    player: PlayerRef,
) -> Option<(u32, ItemStack, &'static RelicSpec)> {
    let selected = player.selected_slot(host).unwrap_or(0) as u32;
    let slots = player.inventory_slots(host)?;
    // Check selected hotbar slot first
    for (idx, stack) in &slots {
        if *idx == selected
            && let Some(spec) = rules::find_relic(stack_id(host, stack))
        {
            return Some((*idx, stack.clone(), spec));
        }
    }
    // Fall back to offhand (slot 40)
    for (idx, stack) in slots {
        if idx == 40
            && let Some(spec) = rules::find_relic(stack_id(host, &stack))
        {
            return Some((idx, stack, spec));
        }
    }
    None
}

/// Find the first slot in a player's inventory containing `relic_id` (hotbar, main, armor, or offhand).
pub fn find_player_relic(
    host: &dyn Host,
    player: PlayerRef,
    relic_id: &str,
) -> Option<(u32, ItemStack, &'static RelicSpec)> {
    let spec = rules::find_relic(relic_id)?;
    let target = spec.item_id();
    let slots = player.inventory_slots(host)?;
    for (idx, stack) in slots {
        if stack_id(host, &stack) == target {
            return Some((idx, stack, spec));
        }
    }
    None
}

/// Apply a vanilla status effect to a player's living entity by id.
pub fn add_effect(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    effect_id: &str,
    duration_ticks: i32,
    amplifier: i32,
) -> bool {
    let Some(key) = host.effect_key(effect_id) else {
        return false;
    };
    let eff = ActiveEffect::new(key, duration_ticks, amplifier, false, true, true);
    let Some(living) = host.living(EntityRef::from(player)) else {
        return false;
    };
    living.add_effect(host, &eff)
}

/// Return a deterministic seed derived from player UUID and a salt.
pub fn player_seed(player: u128, salt: u64) -> u64 {
    let lo = player as u64;
    let hi = (player >> 64) as u64;
    lo ^ hi.rotate_left(17) ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}
