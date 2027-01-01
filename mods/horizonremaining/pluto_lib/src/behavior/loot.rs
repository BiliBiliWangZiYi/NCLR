//! The loot family: `loot_drops`, `loot_function`, `loot_table_load`.
//!
//! Ported from the production crate's hooks of the same names and
//! its `loot_slot_of` / `write_loot_slot` / `loot_entity_facts` /
//! `apply_player_actions` helpers. Recorded reshapes:
//! - The old `LootStack.components` were (id, JSON) pairs; the new
//!   record's are (id, Option<Tag>) pairs, so the custom-data
//!   component crosses as NBT directly instead of through JSON —
//!   the pure slot sees the same compound either way.
//! - `loot_function` has no host on either API; the old stack
//!   carried its item id as a string, the new one carries an
//!   `ItemKey`, resolved through the bridge's primed key cache. An
//!   unprimed key leaves the stack untouched (no opinion), never a
//!   guessed id.
//! - `apply_player_actions` is the entity family's shared
//!   applier (pass 2): the AddEffect-to-attacker branch goes by
//!   uuid, the rest through `apply_entity_actions`, exactly as
//!   production consumed the pure side's actions list.

use crate::pure::block_entity_api_v1::ItemSlot;
use crate::pure::base::Identifier;
use crate::pure::{entity_events_v1, loot_api_v2};

use super::{convert, entity_actions, keys, player_ops};

/// `loot_drops`: the rolled drops, inspected and edited by the
/// pure loot callbacks.
pub fn loot_drops(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::LootDropsEvent<'_>) {
    // The experience report that follows in the same call names no
    // player; the killer this context names is remembered for it
    // (see entity_events_v1::take_experience_attacker).
    if let (Some((id, _)), Some(player)) = (event.context.entity, event.context.player) {
        entity_events_v1::note_experience_attacker(id as i32, player);
    }
    if !loot_api_v2::drops_heard() {
        return;
    }
    let Some(slots) = event
        .drops
        .iter()
        .map(|stack| convert::slot_of(host, stack))
        .collect::<Option<Vec<ItemSlot>>>()
    else {
        return;
    };
    let before = slots.clone();
    let context = event.context;
    let entity_facts = context
        .entity
        .as_ref()
        .and_then(|(id, kind)| loot_entity_facts(host, context.dimension, *id, kind));
    let tool = context.tool.map(|stack| convert::read_stack(host, stack));
    let drops = loot_api_v2::LootDrops {
        table: context.table.to_owned(),
        dimension: context.dimension.to_owned(),
        origin: context.origin,
        block: context.block.as_ref().map(|(pos, _)| *pos),
        entity: context.entity.as_ref().map(|(id, kind)| (*id, (*kind).to_owned())),
        entity_facts,
        player: context.player,
        tool,
        explosion: context.explosion,
        used: context.used,
        drops: std::cell::RefCell::new(slots),
        actions: std::cell::RefCell::new(Vec::new()),
    };
    let after = player_ops::scoped_server(host, || loot_api_v2::modify_drops(&drops));
    let actions = drops.actions.take();
    if let (Some(player), false) = (drops.player, actions.is_empty()) {
        entity_actions::apply_player_actions(host, player, actions);
    }
    if after != before {
        *event.drops = after
            .into_iter()
            .filter_map(|slot| convert::native_stack(host, Some(slot)))
            .collect();
    }
}

/// The dropping entity's own state for the loot callbacks
/// (production `loot_entity_facts`): a player's profile from the
/// player list; a mob's facts from its saved data.
fn loot_entity_facts(
    host: &mut dyn mod_api::ServerHost,
    dimension: &str,
    id: u32,
    kind: &str,
) -> Option<loot_api_v2::LootEntityFacts> {
    if kind == "minecraft:player" {
        let entity = {
            let host_ref: &dyn mod_api::Host = host;
            host_ref.entity(id)?
        };
        let uuid = entity.uuid(host)?;
        let host_ref: &dyn mod_api::Host = host;
        let player = host_ref.player(uuid)?;
        return Some(loot_api_v2::LootEntityFacts {
            player: Some(loot_api_v2::PlayerProfile { name: player.name(host_ref)?, uuid }),
            ..loot_api_v2::LootEntityFacts::default()
        });
    }
    let _ = dimension;
    let entity = {
        let host_ref: &dyn mod_api::Host = host;
        host_ref.entity(id)?
    };
    let data = entity.nbt(host)?;
    Some(loot_api_v2::facts_from_saved(&convert::compound_to_nbt(&data), kind))
}

/// The pure slot for a loot roll's stack (production `loot_slot_of`).
fn loot_slot_of(stack: &mod_api::LootStack) -> Option<ItemSlot> {
    let id = keys::item_id_cached(stack.item)?;
    let mut slot = ItemSlot::new(Identifier::parse(&id).ok()?, stack.count.max(0) as u32);
    slot.damage = stack.damage.max(0) as u32;
    if let Some((_, Some(tag))) = stack.components.iter().find(|(id, _)| id == "minecraft:custom_data") {
        slot.custom_data = convert::compound_tag_to_nbt(tag).unwrap_or_default();
    }
    if !stack.enchantments.is_empty() {
        slot.enchantments = Some(stack.enchantments.iter().cloned().collect());
    }
    Some(slot)
}

/// Writes an item slot back over a loot roll's stack, the fields
/// [`loot_slot_of`] read (production `write_loot_slot`).
fn write_loot_slot(stack: &mut mod_api::LootStack, slot: &ItemSlot) {
    if let Some(key) = keys::item_key_cached(&slot.item.to_string()) {
        stack.item = key;
    }
    stack.count = slot.count as i32;
    stack.damage = slot.damage as i32;
    stack.components.retain(|(id, _)| id != "minecraft:custom_data");
    if !slot.custom_data.is_empty() {
        stack.components.push((
            "minecraft:custom_data".to_owned(),
            Some(horizon_core::nbt::Tag::Compound(convert::nbt_to_compound(&slot.custom_data))),
        ));
    }
    if let Some(enchantments) = &slot.enchantments {
        stack.enchantments = enchantments.iter().map(|(id, level)| (id.clone(), *level)).collect();
    }
}

/// `loot_function`: a loot table named a function kind outside the
/// game's own; the pure callbacks answer the kinds they own and
/// change the stack.
pub fn loot_function(event: &mut mod_api::LootFunctionEvent<'_>) {
    if !loot_api_v2::functions_heard() {
        return;
    }
    let Some(slot) = loot_slot_of(event.stack) else { return };
    let place = event.ctx.place.as_ref();
    let context = loot_api_v2::LootFunctionContext {
        kind: event.kind.to_owned(),
        data: event.data.clone(),
        origin: place.and_then(|place| place.origin),
        dimension: place.and_then(|place| place.level.as_ref()).map(|level| level.dimension.clone()),
        seed: event.ctx.seed,
        block_entity: place
            .and_then(|place| place.block_entity.as_ref())
            .and_then(convert::compound_tag_to_nbt),
        stack: std::cell::RefCell::new(slot.clone()),
    };
    let after = loot_api_v2::apply_function(&context);
    if after != slot {
        write_loot_slot(event.stack, &after);
    }
}

/// `loot_table_load`: the pure surface's table edits, applied at
/// load.
pub fn loot_table_load(event: &mut mod_api::LootTableLoadEvent<'_>) {
    let edited = loot_api_v2::modify(event.id, event.table.clone());
    *event.table = edited;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_load_without_modifiers_keeps_the_table() {
        // No consumer has registered a table modifier in this
        // process: the load hook must hand the table back untouched.
        let mut table = serde_json::json!({"type": "minecraft:block", "pools": []});
        let mut event = mod_api::LootTableLoadEvent { id: "minecraft:blocks/stone", table: &mut table };
        loot_table_load(&mut event);
        assert_eq!(*event.table, serde_json::json!({"type": "minecraft:block", "pools": []}));
    }

}
