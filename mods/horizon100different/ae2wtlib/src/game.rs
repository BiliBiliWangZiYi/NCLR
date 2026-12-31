//! Thin Horizon host helpers bridging `rules.rs` and `mod_api`.

use crate::rules::{
    self, COMPONENT_TERMINAL_STATE, TAG_PREVENT_REMOTE_MOVEMENT, TerminalState, TerminalType,
};
use mod_api::*;
use std::sync::{Mutex, MutexGuard};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Return the namespaced id of `item` directly from the host registry.
pub fn item_id_of_key(host: &dyn Host, item: ItemKey) -> String {
    item.id(host)
}

/// Return the namespaced id of `stack`.
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    item_id_of_key(host, stack.item())
}

/// Custom NBT string component wrapper for `ae2wtlib:terminal_state`.
pub struct StateComponent;

impl Component for StateComponent {
    type Value = String;

    fn id(&self) -> &str {
        COMPONENT_TERMINAL_STATE
    }

    fn decode(&self, value: &Tag) -> Option<String> {
        match value {
            Tag::String(s) => s.to_string().ok(),
            _ => None,
        }
    }

    fn encode(&self, value: String) -> Tag {
        Tag::String(value.as_str().into())
    }
}

/// Read a stack's `TerminalState`, falling back to defaults for its item id.
pub fn read_state(host: &dyn Host, stack: &ItemStack) -> TerminalState {
    let id = item_id(host, stack);
    match stack.get(&StateComponent) {
        Some(raw) => TerminalState::decode(&raw, &id),
        None => TerminalState::new_for_item(&id),
    }
}

/// Persist `state` back onto `stack`.
pub fn write_state(stack: &mut ItemStack, state: &TerminalState) -> bool {
    stack.set(&StateComponent, state.encode()).is_ok()
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Send an action-bar overlay message to a player (matches `displayClientMessage(..., true)`).
pub fn action_bar(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal(text.into()));
    }
}

/// Find the first carried AE2WTLib terminal slot matching `required` (prefers selected slot, then offhand, then inventory).
pub fn find_terminal_slot(
    host: &dyn Host,
    player: PlayerRef,
    required: Option<TerminalType>,
) -> Option<(u32, ItemStack, TerminalState)> {
    let slots = player.inventory_slots(host)?;
    let selected = player.selected_slot(host).unwrap_or(0) as u32;

    let check = |stack: &ItemStack| -> Option<TerminalState> {
        let id = item_id(host, stack);
        if !rules::TERMINAL_ITEMS.contains(&id.as_str()) {
            return None;
        }
        let state = read_state(host, stack);
        if let Some(req) = required
            && !state.installed.has(req)
        {
            return None;
        }
        Some(state)
    };

    // Priority 1: currently selected hotbar slot.
    if let Some((slot, stack)) = slots.iter().find(|(s, _)| *s == selected)
        && let Some(state) = check(stack)
    {
        return Some((*slot, stack.clone(), state));
    }
    // Priority 2: offhand (slot 40).
    if let Some((slot, stack)) = slots.iter().find(|(s, _)| *s == 40)
        && let Some(state) = check(stack)
    {
        return Some((*slot, stack.clone(), state));
    }
    // Priority 3: rest of player inventory in slot order.
    for (slot, stack) in slots {
        if let Some(state) = check(&stack) {
            return Some((slot, stack, state));
        }
    }
    None
}

/// Find the first slot holding `card_item_id`.
pub fn find_item_slot(host: &dyn Host, player: PlayerRef, target_id: &str) -> Option<(u32, ItemStack)> {
    for (slot, stack) in player.inventory_slots(host)? {
        if item_id(host, &stack) == target_id && stack.count() > 0 {
            return Some((slot, stack));
        }
    }
    None
}

/// Run one magnet pull scan around `player` matching `MagnetHandler.handleMagnet`.
///
/// Returns the number of dropped item entities touched.
pub fn run_magnet_scan(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    state: &TerminalState,
    range: f64,
) -> usize {
    let sneaking = player.is_secondary_use_active(host).unwrap_or(false);
    let mode = state.effective_magnet_mode();
    if rules::should_skip_magnet_scan(sneaking, mode, state.pickup_mode, state.pickup_filter.len()) {
        return 0;
    }
    let Some(level) = player.level(host) else { return 0 };
    let Some(pos) = player.entity().position(host) else { return 0 };
    let (min, max) = rules::magnet_bounds(pos, range);
    let Some(entities) = level.entities_in(host, min, max) else { return 0 };

    let mut touched = 0usize;
    for entity in entities {
        if entity.kind(host).is_none_or(|k| k.id(host) != "minecraft:item") {
            continue;
        }
        // Respect PreventRemoteMovement tag (matches MagnetHandler).
        if entity
            .tags(host)
            .is_some_and(|tags| tags.iter().any(|t| t == TAG_PREVENT_REMOTE_MOVEMENT))
        {
            continue;
        }
        let Some(item_entity) = host.item_entity(entity) else {
            continue;
        };
        let Some(stack) = item_entity.stack(host) else {
            continue;
        };
        let dropped_id = item_id(host, &stack);
        if !rules::matches_filter(&dropped_id, &state.pickup_filter, state.pickup_mode) {
            continue;
        }
        if player.touch_item(host, item_entity).is_ok() {
            touched += 1;
        }
    }
    touched
}

/// Render a human-readable summary of `state` for `/ae2wtlib status` and tooltips.
pub fn summarize_state(item_id: &str, state: &TerminalState, range: f64) -> String {
    let installed: Vec<&str> = state.installed.list().into_iter().map(TerminalType::id).collect();
    let current = state.current.map_or("none", TerminalType::id);
    let sig = state
        .singularity_id
        .map_or_else(|| "none".to_string(), |s| s.to_string());
    let link = state.link_status(None, None, true).message();
    format!(
        "[AE2WTLib] {item_id} | installed=[{}] current={current} | magnet={} (range={range:.1}m, pickup={}:{}, insert={}:{}) | quantum={} (sig={sig}, {link}) | restock={} pick_block={} craft_missing={} | energy={:.0}/{:.0} AE",
        installed.join(", "),
        state.effective_magnet_mode().display_name(),
        state.pickup_mode.as_str(),
        state.pickup_filter.len(),
        state.insert_mode.as_str(),
        state.insert_filter.len(),
        if state.has_quantum_card { "yes" } else { "no" },
        if state.restock { "on" } else { "off" },
        if state.pick_block { "on" } else { "off" },
        if state.craft_if_missing { "on" } else { "off" },
        state.energy,
        state.max_energy,
    )
}
