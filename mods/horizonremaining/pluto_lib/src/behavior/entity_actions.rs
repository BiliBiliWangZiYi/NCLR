//! The entity-action applier — the port of production's
//! `apply_entity_actions` / `apply_player_actions` / `give_effect`
//! (hooks.rs 2792–3348, pin 441f49d5), with the reshapes the new
//! API forces recorded here and in BEHAVIOR2-REPORT.md:
//!
//! - Heal: production split players (a status write) from mobs (an
//!   NBT Health read + `set_mob_health`); `LivingRef::set_health`
//!   (generated host impl L3102) is one handle for both.
//! - AddEffect on a mob went through the mob-effect pack transport
//!   and landed after the hook; `LivingRef::add_effect` (L3032)
//!   applies at the call.
//! - A mob's off-hand edit needed the `pluto_mob_offhand_access`
//!   transport because the old handle's off-hand read was lossy;
//!   `LivingRef::equipment(OffHand)` reads the real stack, so the
//!   edit is direct — an improvement, recorded.
//! - DropItem was pushed through the damage-facts transport and
//!   spawned at the entity on the next tick;
//!   `EntityRef::spawn_at_location` (L1300) spawns at the call.
//! - EditStackData on a player required the *acting* player of the
//!   hit on the old host; receivers on this API name their player
//!   explicitly, so the applier takes the target's uuid from the
//!   entity itself.
//! - PlaySound / Push arms exist only in this vendored pure (the
//!   production pin predates them); they follow the pure doc:
//!   `push_delta` for Push, `EntityRef::play_bound_sound` (L1462)
//!   with the vanilla source ordinals for PlaySound.

use super::convert;
use crate::pure::base::Identifier;
use crate::pure::block_entity_api_v1::ItemSlot;
use crate::pure::entity_events_v1::{
    can_freeze, carried_slot_number, edit_custom_data, facing_direction, fire_ticks_after,
    frozen_ticks_after, healed_health, knockback_delta, multiply_factor_applied,
    multiply_factor_changes, push_delta, ActionTarget, EntityAction, KnockbackDirection,
    StackSlot,
};
use crate::pure::player_api::StackData;

/// Gives a player an effect by uuid — production's `give_effect`
/// (hooks.rs 2792): nothing for a non-positive duration or a
/// negative amplifier; the native effect is ambient:false,
/// particles:true.
pub fn give_effect(
    host: &mut dyn mod_api::ServerHost,
    player: u128,
    effect: &str,
    amplifier: i32,
    duration: i32,
) -> bool {
    if duration <= 0 || amplifier < 0 {
        return false;
    }
    let Some(target) = host.player(player) else { return false };
    let host_ref: &dyn mod_api::Host = host;
    let Some(living) = host_ref.living(target.entity()) else { return false };
    let Some(key) = host_ref.effect_key(effect) else { return false };
    let active = mod_api::ActiveEffect::new(key, duration, amplifier, false, true, true);
    living.add_effect(host, &active)
}

fn entity_of(host: &mut dyn mod_api::ServerHost, id: i32) -> Option<mod_api::EntityRef> {
    if id < 0 {
        return None;
    }
    host.entity(id as u32)
}

fn kind_of(host: &dyn mod_api::Host, entity: mod_api::EntityRef) -> Option<String> {
    entity.kind(host).map(|key| key.id(host))
}

pub fn native_of(host: &dyn mod_api::Host, data: &StackData) -> Option<mod_api::ItemStack> {
    let mut slot = ItemSlot::new(Identifier::parse(&data.item).ok()?, data.count);
    slot.damage = data.damage;
    slot.max_damage = data.max_damage;
    slot.custom_data = data.custom_data.clone();
    slot.custom_model_data = data.custom_model_data.clone();
    slot.can_place_on = data.can_place_on.clone();
    slot.enchantments = Some(data.enchantments.clone());
    convert::native_stack(host, Some(slot))
}

fn equipment_slot(slot: StackSlot) -> mod_api::EquipmentSlot {
    match slot {
        StackSlot::MainHand => mod_api::EquipmentSlot::MainHand,
        StackSlot::OffHand => mod_api::EquipmentSlot::OffHand,
        StackSlot::Feet => mod_api::EquipmentSlot::Feet,
        StackSlot::Legs => mod_api::EquipmentSlot::Legs,
        StackSlot::Chest => mod_api::EquipmentSlot::Chest,
        StackSlot::Head => mod_api::EquipmentSlot::Head,
    }
}

/// The inventory number (PlayerRef numbering) for a host slot
/// number of the old `Inventory` form.
fn inventory_number(host_number: i32) -> Option<u32> {
    match host_number {
        0..=35 => Some(host_number as u32),
        100 => Some(36),
        101 => Some(37),
        102 => Some(38),
        103 => Some(39),
        -106 => Some(40),
        _ => None,
    }
}

fn edit_player_stack(
    host: &mut dyn mod_api::ServerHost,
    uuid: u128,
    slot: StackSlot,
    item: &str,
    edits: &[crate::pure::entity_events_v1::StackDataEdit],
) -> bool {
    let Some(target) = host.player(uuid) else { return false };
    let host_ref: &dyn mod_api::Host = host;
    let selected = target.selected_slot(host_ref).unwrap_or(0) as u8;
    let Some(number) = inventory_number(carried_slot_number(slot, selected)) else {
        return false;
    };
    let slots: std::collections::BTreeMap<u32, mod_api::ItemStack> =
        target.inventory_slots(host_ref).unwrap_or_default().into_iter().collect();
    let Some(current) = slots.get(&number) else { return false };
    let mut data = convert::read_stack(host_ref, current);
    if data.item != item {
        return false;
    }
    if !edit_custom_data(&mut data.custom_data, edits) {
        return false;
    }
    let host_ref: &dyn mod_api::Host = host;
    let Some(native) = native_of(host_ref, &data) else { return false };
    target.set_inventory_slot(host, number, Some(native)).is_ok()
}

fn sound_source(ordinal: u8) -> mod_api::SoundSource {
    match ordinal {
        1 => mod_api::SoundSource::Music,
        2 => mod_api::SoundSource::Records,
        3 => mod_api::SoundSource::Weather,
        4 => mod_api::SoundSource::Blocks,
        5 => mod_api::SoundSource::Hostile,
        6 => mod_api::SoundSource::Neutral,
        7 => mod_api::SoundSource::Players,
        8 => mod_api::SoundSource::Ambient,
        9 => mod_api::SoundSource::Voice,
        _ => mod_api::SoundSource::Master,
    }
}

/// Applies `actions` for a hit whose parties are `attacker` and
/// `victim` (entity ids; -1 for none) — production's
/// `apply_entity_actions` (hooks.rs 3170–3348), arm for arm.
pub fn apply_entity_actions(
    host: &mut dyn mod_api::ServerHost,
    dimension: &str,
    attacker: i32,
    victim: i32,
    actions: Vec<EntityAction>,
) {
    let _ = dimension;
    for action in actions {
        let target = match &action {
            EntityAction::SetFire { target, .. }
            | EntityAction::Heal { target, .. }
            | EntityAction::Freeze { target, .. }
            | EntityAction::Knockback { target, .. }
            | EntityAction::Push { target, .. }
            | EntityAction::AddEffect { target, .. }
            | EntityAction::EditStackData { target, .. }
            | EntityAction::Hurt { target, .. }
            | EntityAction::Teleport { target, .. }
            | EntityAction::SetEffectDuration { target, .. }
            | EntityAction::MultiplyAttribute { target, .. }
            | EntityAction::DropItem { target, .. }
            | EntityAction::Summon { target, .. }
            | EntityAction::PlaySound { target, .. } => *target,
        };
        let target_id = match target {
            ActionTarget::Attacker => attacker,
            ActionTarget::Victim => victim,
        };
        let Some(entity) = entity_of(host, target_id) else { continue };
        match action {
            EntityAction::SetFire { seconds, .. } => {
                let host_ref: &dyn mod_api::Host = host;
                let immune = entity.fire_immune(host_ref).unwrap_or(false);
                let current = entity.fire_ticks(host_ref).unwrap_or(0);
                if let Some(after) = fire_ticks_after(current, seconds, immune) {
                    entity.set_remaining_fire_ticks(host, after);
                }
            }
            EntityAction::Heal { amount, .. } => {
                let host_ref: &dyn mod_api::Host = host;
                let Some(living) = host_ref.living(entity) else { continue };
                let Some(current) = living.health(host_ref) else { continue };
                if let Some(after) = healed_health(current, amount) {
                    living.set_health(host, after);
                }
            }
            EntityAction::Freeze { ticks, .. } => {
                let host_ref: &dyn mod_api::Host = host;
                let Some(kind) = kind_of(host_ref, entity) else { continue };
                if kind == "minecraft:player" || !can_freeze(&kind) {
                    continue;
                }
                let current = entity.ticks_frozen(host_ref).unwrap_or(0);
                if let Some(after) = frozen_ticks_after(current, ticks) {
                    entity.set_ticks_frozen(host, after);
                    entity.set_remaining_fire_ticks(host, 0);
                }
            }
            EntityAction::Knockback { strength, direction, .. } => {
                let host_ref: &dyn mod_api::Host = host;
                let Some(kind) = kind_of(host_ref, entity) else { continue };
                if kind == "minecraft:player" {
                    continue;
                }
                let on_ground = entity.on_ground(host_ref).unwrap_or(false);
                let (x, z) = match direction {
                    KnockbackDirection::AgainstFacing => {
                        let yaw = entity.rotation(host_ref).map(|r| r[0]).unwrap_or(0.0);
                        facing_direction(yaw)
                    }
                    KnockbackDirection::AwayFromOther => {
                        let other_id = if target == ActionTarget::Attacker { victim } else { attacker };
                        let Some(other) = entity_of(host, other_id) else { continue };
                        let host_ref: &dyn mod_api::Host = host;
                        let (Some(mine), Some(theirs)) =
                            (entity.position(host_ref), other.position(host_ref))
                        else {
                            continue;
                        };
                        (theirs[0] - mine[0], theirs[2] - mine[2])
                    }
                    KnockbackDirection::Vector { x, z } => (x, z),
                };
                if let Some(delta) = knockback_delta(strength, x, z, on_ground) {
                    entity.push(host, delta);
                }
            }
            EntityAction::Push { velocity, .. } => {
                let host_ref: &dyn mod_api::Host = host;
                let Some(kind) = kind_of(host_ref, entity) else { continue };
                if kind == "minecraft:player" {
                    continue;
                }
                if let Some(delta) = push_delta(velocity) {
                    entity.push(host, delta);
                }
            }
            EntityAction::AddEffect { effect, amplifier, duration, .. } => {
                let uuid = entity.uuid(host);
                if let Some(uuid) = uuid {
                    give_effect(host, uuid, &effect, amplifier, duration);
                } else {
                    let host_ref: &dyn mod_api::Host = host;
                    let Some(living) = host_ref.living(entity) else { continue };
                    if duration <= 0 || amplifier < 0 {
                        continue;
                    }
                    let Some(key) = host_ref.effect_key(&effect) else { continue };
                    let active = mod_api::ActiveEffect::new(
                        key,
                        duration,
                        amplifier,
                        false,
                        true,
                        true,
                    );
                    living.add_effect(host, &active);
                }
            }
            EntityAction::EditStackData { slot, item, edits, .. } => {
                if let Some(uuid) = entity.uuid(host) {
                    edit_player_stack(host, uuid, slot, &item, &edits);
                } else {
                    let host_ref: &dyn mod_api::Host = host;
                    let Some(living) = host_ref.living(entity) else { continue };
                    let eq = equipment_slot(slot);
                    let Some(current) = living.equipment(host_ref, eq) else { continue };
                    let Some(mut slot_data) = convert::slot_of(host_ref, &current) else {
                        continue;
                    };
                    if slot_data.item.to_string() != item {
                        continue;
                    }
                    if !edit_custom_data(&mut slot_data.custom_data, &edits) {
                        continue;
                    }
                    let host_ref: &dyn mod_api::Host = host;
                    let Some(native) = convert::native_stack(host_ref, Some(slot_data)) else {
                        continue;
                    };
                    let _ = living.set_equipment(host, eq, Some(native));
                }
            }
            EntityAction::Hurt { amount, damage_type, .. } => {
                entity.hurt(host, &damage_type, amount, None, None);
            }
            EntityAction::Teleport { position, .. } => {
                let host_ref: &dyn mod_api::Host = host;
                let rotation = entity.rotation(host_ref);
                entity.teleport_to(host, position, rotation);
            }
            EntityAction::SetEffectDuration { effect, duration, .. } => {
                if duration <= 0 {
                    continue;
                }
                let Some(uuid) = entity.uuid(host) else { continue };
                let _ = uuid;
                let host_ref: &dyn mod_api::Host = host;
                let Some(living) = host_ref.living(entity) else { continue };
                let Some(key) = host_ref.effect_key(&effect) else { continue };
                let Some(current) = living.effect(host_ref, key) else { continue };
                if living.remove_effect(host, key) {
                    let active = mod_api::ActiveEffect::new(
                        key,
                        duration,
                        current.amplifier,
                        current.ambient,
                        current.visible,
                        current.show_icon,
                    );
                    living.add_effect(host, &active);
                }
            }
            EntityAction::MultiplyAttribute { attribute, factor, .. } => {
                if !factor.is_finite() || factor <= 0.0 {
                    continue;
                }
                let Some(uuid) = entity.uuid(host) else { continue };
                let changes =
                    multiply_factor_changes(uuid, &[(attribute.clone(), factor)]);
                let living = {
                    let host_ref: &dyn mod_api::Host = host;
                    host_ref.living(entity)
                };
                let Some(living) = living else { continue };
                for (name, ratio, total) in changes {
                    let base = {
                        let host_ref: &dyn mod_api::Host = host;
                        living.attribute_base(host_ref, &name)
                    };
                    let Some(base) = base else {
                        continue;
                    };
                    let additions =
                        crate::pure::entity_events_v1::attribute_applied_total(uuid, &name);
                    let folded = (base - additions) * ratio + additions;
                    if living.set_attribute_base(host, &name, folded) {
                        multiply_factor_applied(uuid, &name, total);
                    }
                }
            }
            EntityAction::DropItem { stack, .. } => {
                let host_ref: &dyn mod_api::Host = host;
                let Some(native) = native_of(host_ref, &stack) else { continue };
                let _ = entity.spawn_at_location(host, native, 0.0);
            }
            EntityAction::Summon { kind, .. } => {
                let host_ref: &dyn mod_api::Host = host;
                let Some(position) = entity.position(host_ref) else { continue };
                host.summon(dimension, &kind, position, horizon_core::nbt::Compound::default());
            }
            EntityAction::PlaySound { sound, volume, pitch, source, .. } => {
                entity.play_bound_sound(host, &sound, sound_source(source), volume, pitch);
            }
        }
    }
}

/// Applies the actions a callback queued for a player — production's
/// `apply_player_actions` (hooks.rs 2799): an AddEffect aimed at the
/// Attacker goes to the player by uuid; everything else goes through
/// the shared applier with the player as attacker and no victim.
pub fn apply_player_actions(
    host: &mut dyn mod_api::ServerHost,
    player: u128,
    actions: Vec<EntityAction>,
) {
    let mut rest: Vec<EntityAction> = Vec::new();
    for action in actions {
        match action {
            EntityAction::AddEffect { target: ActionTarget::Attacker, effect, amplifier, duration } => {
                give_effect(host, player, &effect, amplifier, duration);
            }
            other => rest.push(other),
        }
    }
    if rest.is_empty() {
        return;
    }
    let Some(target) = host.player(player) else { return };
    let entity_id = target.entity().id() as i32;
    let host_ref: &dyn mod_api::Host = host;
    let dimension = target
        .dimension(host_ref)
        .map(|id| id.to_string())
        .unwrap_or_else(|| "minecraft:overworld".to_owned());
    apply_entity_actions(host, &dimension, entity_id, -1, rest);
}
