//! Thin helpers bridging pure Mahou Tsukai rules and Horizon host traits.
use mod_api::*;
use std::sync::{Mutex, MutexGuard};

/// Lock a mutex recovering from poison.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Send a plain action-bar message to a player (falling back to chat if unavailable).
pub fn action_bar(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let msg = text.into();
        if p.action_bar(host, Text::literal(msg.clone())).is_err() {
            let _ = p.tell(host, Text::literal(msg));
        }
    }
}

/// Canonical id for an item stack (empty string if registry unavailable).
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Canonical id for a block key (empty string if none).
pub fn block_id(host: &dyn Host, key: Option<BlockKey>) -> String {
    key.map(|k| k.id(host)).unwrap_or_default()
}

/// Resolve an `ItemKey` by canonical id.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    host.item_keys().into_iter().find(|k| k.id(host) == id)
}

/// Build a plain `ItemStack` by canonical id.
pub fn make_stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, id)?, count)
}

/// Set a block state by id at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else { return false };
    level
        .set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS)
        .unwrap_or(false)
}

/// Check whether `player` is in creative mode.
pub fn is_creative(host: &dyn ServerHost, player: u128) -> bool {
    host.player(player).and_then(|p| p.is_creative(host)) == Some(true)
}

/// Get a player's `LivingRef`.
pub fn living(host: &dyn Host, player: u128) -> Option<LivingRef> {
    let entity = host.player(player)?.entity();
    host.living(entity)
}

/// Compute a player's normalized hunger ratio in `[0.0, 1.0]`.
pub fn hunger_ratio(host: &dyn ServerHost, player: u128) -> f64 {
    let Some(p) = host.player(player) else { return 1.0 };
    let Some(food) = p.food(host) else { return 1.0 };
    (f64::from(food.level) / 20.0).clamp(0.0, 1.0)
}

/// Read the item stack held in `player`'s `hand`.
pub fn held_item(host: &dyn Host, player: u128, hand: Hand) -> Option<ItemStack> {
    living(host, player)?.hand_item(host, hand)
}

/// Consume one item from `player`'s `hand` (unless in creative mode).
pub fn consume_one(host: &mut dyn ServerHost, player: u128, hand: Hand) -> bool {
    if is_creative(host, player) {
        return true;
    }
    let Some(l) = living(host, player) else { return false };
    let Some(held) = l.hand_item(host, hand) else { return false };
    let left = held.shrink(1);
    l.set_hand_item(host, hand, left).is_ok_and(|ok| ok)
}

/// Give `stack` to `player` via `ENTITY_ITEMS` capability.
pub fn give(host: &mut dyn ServerHost, player: u128, stack: ItemStack) -> bool {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else { return false };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else { return false };
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let inserted = host
        .transaction(|host, tx| {
            let mut left = count;
            let n = items.size(host);
            for slot in 0..n {
                if left == 0 {
                    break;
                }
                let put = items.insert(host, tx, slot, &resource, left);
                left = left.saturating_sub(put);
            }
            Ok::<u32, ()>(count - left)
        })
        .unwrap_or(0);
    inserted > 0
}

/// Give an item by canonical id to `player`.
pub fn give_id(host: &mut dyn ServerHost, player: u128, id: &str, count: u32) -> bool {
    let Some(stack) = make_stack(host, id, count) else { return false };
    give(host, player, stack)
}

/// Apply a mob effect to a living entity by canonical id.
pub fn add_effect(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    effect_id: &str,
    duration: i32,
    amplifier: i32,
) -> bool {
    let Some(key) = host.effect_key(effect_id) else { return false };
    let Some(l) = host.living(entity) else { return false };
    let eff = ActiveEffect::new(key, duration, amplifier, false, true, true);
    l.add_effect(host, &eff)
}

/// Clear all active mob effects on a living entity.
pub fn clear_effects(host: &mut dyn ServerHost, entity: EntityRef) -> bool {
    let Some(l) = host.living(entity) else { return false };
    l.remove_all_effects(host)
}

/// Heal a living entity.
pub fn heal(host: &mut dyn ServerHost, entity: EntityRef, amount: f32) -> bool {
    if amount <= 0.0 {
        return false;
    }
    let Some(l) = host.living(entity) else { return false };
    l.heal(host, amount)
}

/// Hurt an entity with a damage type id.
pub fn hurt(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    damage_type: &str,
    amount: f32,
    causing: Option<EntityRef>,
) -> bool {
    if amount <= 0.0 {
        return false;
    }
    entity
        .hurt(host, damage_type, amount, causing, causing)
        .unwrap_or(false)
}

/// Summon an entity by canonical id in `dimension` at `pos`.
pub fn summon(host: &mut dyn ServerHost, dimension: &str, kind: &str, pos: [f64; 3]) -> Option<u32> {
    host.summon(dimension, kind, pos, Compound::new())
}

/// Return player's level reference and block position.
pub fn player_level_pos(host: &dyn ServerHost, player: u128) -> Option<(LevelRef, [f64; 3], [i32; 3])> {
    let p = host.player(player)?;
    let e = p.entity();
    let level = e.level(host)?;
    let pos = e.position(host)?;
    let bpos = e.block_position(host)?;
    Some((level, pos, bpos))
}
