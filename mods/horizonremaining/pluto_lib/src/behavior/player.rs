//! The player tick family: `player_tick_pre` (the production
//! `player_tick` port) and the wearer-state reader the damage
//! family will share.
//!
//! The production line had one player tick hook; the new API
//! splits pre/post. The whole ported body runs on **pre**: its
//! first job is remembering the armor a player wears "for the
//! damage hooks to find" during the same tick, which only works
//! before the tick's events. `player_tick_post` stays a no-op.
//!
//! Recorded divergences / remainders (BEHAVIOR-REPORT.md,
//! BEHAVIOR2-REPORT.md):
//! - **G-H21 corrected in pass 2**: the pass-1 record was wrong.
//!   `EntityRef::is_shift_key_down` / `is_crouching` exist at
//!   f1bb66f (vocab `src/host/entities.rs:454`/`:459`) and the game
//!   backend implements them (horizon-client
//!   `game/modding/native_entity_state.rs:82`/`:96`: the server
//!   reads the player body's shift flag, the client the local
//!   sneak key; crouching is the entity pose). The tick facts now
//!   carry the real `sneaking`, and the wearer state's `crouching`
//!   likewise.
//! - `on_climbable` is computed by the entity family's
//!   `entity_on_climbable` port.
//! - The entity scope is opened around the tick dispatch
//!   (`entities::scoped_full`: entity ops + player ops), and the
//!   tick's queued entity actions (its own, the wearer's, the
//!   attacker's) are applied through
//!   `entity_actions::apply_entity_actions`.
//! - The counter-hurt marker lives in the damage family
//!   (`damage::with_counter_hurt`) and is set around the thorns
//!   hurts in `land_tick_tails`.
//! - `flush_block_breaks` runs first in the tick, production's
//!   order (behavior::interaction).

use crate::pure::entity_events_v1;
use crate::pure::player_api::StackData;

use super::{convert, entities, entity_actions};

/// The production `player_tick` body, ported: remember what the
/// player wears and holds, then run the pure tick callbacks and
/// land what they queued.
///
/// Borrow discipline: `host_ref` bindings are block-scoped —
/// a `&dyn Host` reborrow is taken for a group of reads and
/// dropped before any `&mut` use of the host.
pub fn player_tick(host: &mut dyn mod_api::ServerHost, player_ref: mod_api::PlayerRef) {
    let uuid = player_ref.uuid();
    // Production's order: the queued break completions run first.
    super::interaction::flush_block_breaks(host, uuid);
    let entity = player_ref.entity();
    let entity_id = entity.id() as i32;
    let (position, dimension, _armor, worn, hands, main_hand, rotation, creative, spectator, game_mode, effects, living) = {
        let host_ref: &dyn mod_api::Host = host;
        let Some(position) = entity.position(host_ref) else { return };
        let dimension = player_ref
            .dimension(host_ref)
            .map(|id| id.to_string())
            .unwrap_or_else(|| "minecraft:overworld".to_owned());
        // Equipment by inventory numbering (the PlayerRef doc):
        // 36 feet, 37 legs, 38 chest, 39 head, 40 offhand; the main
        // hand is the selected main-inventory slot.
        let slots: std::collections::BTreeMap<u32, mod_api::ItemStack> =
            player_ref.inventory_slots(host_ref).unwrap_or_default().into_iter().collect();
        let mut armor: Vec<(String, StackData)> = Vec::new();
        for (name, slot) in [("feet", 36u32), ("legs", 37), ("chest", 38), ("head", 39)] {
            let Some(stack) = slots.get(&slot) else { continue };
            let data = convert::read_stack(host_ref, stack);
            if !data.custom_data.is_empty() {
                armor.push((name.to_owned(), data));
            }
        }
        let mut hands: Vec<(String, StackData)> = Vec::new();
        let mut main_hand = String::new();
        if let Some(selected) = player_ref.selected_slot(host_ref) {
            if let Some(stack) = slots.get(&(selected as u32)) {
                let data = convert::read_stack(host_ref, stack);
                main_hand.clone_from(&data.item);
                if !data.custom_data.is_empty() {
                    hands.push(("mainhand".to_owned(), data));
                }
            }
        }
        if let Some(stack) = slots.get(&40) {
            let data = convert::read_stack(host_ref, stack);
            if !data.custom_data.is_empty() {
                hands.push(("offhand".to_owned(), data));
            }
        }
        let worn = armor.clone();
        let wearer_state = (!armor.is_empty()).then(|| player_entity_state(host_ref, player_ref, &slots, position));
        entity_events_v1::remember_wearer_state(entity_id, wearer_state);
        entity_events_v1::remember_armor(uuid, entity_id, armor.clone());
        entity_events_v1::note_attack_tick(uuid, &main_hand);
        entity_events_v1::remember_offhand(
            uuid,
            entity_id,
            hands.iter().find(|(name, _)| name == "offhand").map(|(_, stack)| stack.clone()),
        );
        let rotation = entity.rotation(host_ref).unwrap_or([0.0, 0.0]);
        let creative = player_ref.is_creative(host_ref).unwrap_or(false);
        let spectator = player_ref.is_spectator(host_ref).unwrap_or(false);
        // The pure surface numbers modes as vanilla's GameType
        // ids, which is exactly what GameMode::id returns.
        let game_mode = player_ref
            .game_mode(host_ref)
            .map(|mode| mode.id())
            .unwrap_or(if spectator { 3 } else if creative { 1 } else { 0 });
        let living = host_ref.living(entity);
        let effects: Vec<(String, i32, i32)> = living
            .and_then(|living| living.effects(host_ref))
            .unwrap_or_default()
            .into_iter()
            .map(|effect| (effect.id.id(host_ref), i32::from(effect.amplifier), effect.duration))
            .collect();
        (position, dimension, armor, worn, hands, main_hand, rotation, creative, spectator, game_mode, effects, living)
    };
    let _ = main_hand;
    let look = {
        let yaw = f64::from(rotation[0]).to_radians();
        let pitch = f64::from(rotation[1]).to_radians();
        [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
    };
    entity_events_v1::remember_aim(
        uuid,
        entity_id,
        entity_events_v1::PlayerAim { dimension: dimension.clone(), position, look, creative },
    );
    if !entity_events_v1::tick_wanted(uuid, !(worn.is_empty() && hands.is_empty()) || !effects.is_empty()) {
        land_tick_tails(host, player_ref, entity_id, uuid);
        return;
    }
    let tick = {
        let host_ref: &dyn mod_api::Host = host;
        let light_pos = [
            position[0].floor() as i32,
            (position[1] + 0.5).floor() as i32,
            position[2].floor() as i32,
        ];
        let feet = [position[0].floor() as i32, position[1].floor() as i32, position[2].floor() as i32];
        let (block_light, sky_light, rain, thunder, day_time, in_water) = match player_ref.level(host_ref) {
            Some(level) => (
                u8::try_from(level.brightness(host_ref, mod_api::LightLayer::Block, light_pos).unwrap_or(0)).unwrap_or(0),
                u8::try_from(level.brightness(host_ref, mod_api::LightLayer::Sky, light_pos).unwrap_or(0)).unwrap_or(0),
                level.weather(host_ref).map(|(rain, _)| rain).unwrap_or(0.0),
                level.weather(host_ref).map(|(_, thunder)| thunder).unwrap_or(0.0),
                level.day_time(host_ref).unwrap_or(0),
                level.block(host_ref, feet).is_some_and(|key| {
                    let id = super::keys::block_id(host_ref, key);
                    let waterlogged =
                        level.block_property(host_ref, feet, "waterlogged").as_deref() == Some("true");
                    entity_events_v1::holds_water(&id, waterlogged)
                }),
            ),
            None => (0, 0, 0.0, 0.0, 0, false),
        };
        entity_events_v1::PlayerTick {
            player: uuid,
            entity: entity_id,
            dimension,
            position,
            look,
            creative,
            game_mode,
            on_ground: entity.on_ground(host_ref).unwrap_or(false),
            sneaking: entity.is_shift_key_down(host_ref).unwrap_or(false),
            gliding: living.and_then(|living| living.is_gliding(host_ref)).unwrap_or(false),
            spectator,
            in_water,
            on_climbable: {
                let climbing = living.and_then(|l| l.is_climbing(host_ref)).unwrap_or(false);
                let gliding = living.and_then(|l| l.is_gliding(host_ref)).unwrap_or(false);
                player_ref
                    .level(host_ref)
                    .map(|level| {
                        entities::entity_on_climbable(
                            host_ref,
                            level,
                            "minecraft:player",
                            feet,
                            climbing,
                            gliding,
                        )
                    })
                    .unwrap_or(false)
            },
            armor: worn,
            hands,
            block_light,
            sky_light,
            sky_darken: entity_events_v1::sky_darken(rain, thunder, day_time),
            effects,
            remove_effects: std::cell::RefCell::new(Vec::new()),
            attribute_additions: std::cell::RefCell::new(Vec::new()),
            actions: std::cell::RefCell::new(Vec::new()),
        }
    };
    let remove = entities::scoped_full(host, &tick.dimension, || {
        entity_events_v1::player_tick(&tick)
    });
    // What the callbacks queued for the ticking player themselves:
    // production applied these as Attacker actions through
    // apply_entity_actions, as Attacker actions with no victim.
    let own = entity_events_v1::take_tick_actions(&tick);
    if !own.is_empty() {
        entity_actions::apply_entity_actions(host, &tick.dimension, entity_id, -1, own);
    }
    // Effects the callbacks asked to end.
    if let Some(living) = living {
        for id in remove {
            let key = {
                let host_ref: &dyn mod_api::Host = host;
                host_ref.effect_key(&id)
            };
            if let Some(key) = key {
                living.remove_effect(host, key);
            }
        }
    }
    // The amounts the armor adds to the player's attributes move
    // the base value by the change since the last tick.
    let wanted = tick.attribute_additions.take();
    if let Some(living) = living {
        for (attribute, change, total) in entity_events_v1::attribute_changes(uuid, &wanted) {
            let base = {
                let host_ref: &dyn mod_api::Host = host;
                living.attribute_base(host_ref, &attribute)
            };
            let Some(base) = base else { continue };
            if living.set_attribute_base(host, &attribute, base + change) {
                entity_events_v1::attribute_applied(uuid, &attribute, total);
            }
        }
    }
    land_tick_tails(host, player_ref, entity_id, uuid);
}

/// What the tick's queues hold for other parties, landed after the
/// dispatch (and also on the not-wanted path, where the queues
/// from damage events still wait): thorns counter-damage and the
/// armor's self-effect grants are applied here, and the wearer's
/// and attacker's queued entity actions go through the shared
/// applier.
fn land_tick_tails(
    host: &mut dyn mod_api::ServerHost,
    player_ref: mod_api::PlayerRef,
    entity_id: i32,
    uuid: u128,
) {
    let entity = player_ref.entity();
    // Damage the armor's thorns deal to the mobs that hit the
    // wearer, as hurt by the player. Targets are resolved under a
    // read borrow first; the hurts themselves need the host mutably.
    let targets: Vec<(mod_api::EntityRef, entity_events_v1::CounterDamage)> = {
        let host_ref: &dyn mod_api::Host = host;
        entity_events_v1::take_counter_damage(entity_id)
            .into_iter()
            .filter_map(|(mob, damage)| {
                let target_id = u32::try_from(mob).ok()?;
                host_ref.entity(target_id).map(|target| (target, damage))
            })
            .collect()
    };
    for (target, counter) in targets {
        crate::behavior::damage::with_counter_hurt(|| {
            target.hurt(host, &counter.damage_type, counter.amount, None, Some(entity))
        });
    }
    // Effects the armor's counters put on the wearer.
    let (living, grants) = {
        let host_ref: &dyn mod_api::Host = host;
        let living = host_ref.living(entity);
        let grants: Vec<mod_api::ActiveEffect> = entity_events_v1::take_self_effects(entity_id)
            .into_iter()
            .filter(|grant| grant.duration > 0 && grant.amplifier >= 0)
            .filter_map(|grant| {
                host_ref.effect_key(&grant.effect).map(|key| {
                    mod_api::ActiveEffect::new(key, grant.duration, grant.amplifier, false, true, true)
                })
            })
            .collect();
        (living, grants)
    };
    if let Some(living) = living {
        for instance in &grants {
            living.add_effect(host, instance);
        }
    }
    let _ = uuid;
    let dimension = {
        let host_ref: &dyn mod_api::Host = host;
        player_ref
            .dimension(host_ref)
            .map(|id| id.to_string())
            .unwrap_or_else(|| "minecraft:overworld".to_owned())
    };
    // Entity actions queued by the wearer counters (the mob is the
    // attacker, this player the victim) and by the player's own
    // attacks (this player the attacker).
    for (mob, action) in entity_events_v1::take_wearer_actions(entity_id) {
        entity_actions::apply_entity_actions(host, &dimension, mob, entity_id, vec![action]);
    }
    for (victim, action) in entity_events_v1::take_attacker_actions(entity_id) {
        entity_actions::apply_entity_actions(host, &dimension, entity_id, victim, vec![action]);
    }
}

/// The state of a server player for the damage events (production
/// `player_entity_state` + `read_surroundings`): their effects,
/// health, armor coverage, equipment and surroundings.
fn player_entity_state(
    host: &dyn mod_api::Host,
    player_ref: mod_api::PlayerRef,
    slots: &std::collections::BTreeMap<u32, mod_api::ItemStack>,
    position: [f64; 3],
) -> entity_events_v1::EntityState {
    let host_ref = host;
    let entity = player_ref.entity();
    let living = host_ref.living(entity);
    let effects = living.and_then(|living| living.effects(host_ref)).unwrap_or_default();
    let worn_count = [39u32, 38, 37, 36].into_iter().filter(|slot| slots.contains_key(slot)).count();
    let mut equipment: Vec<String> = Vec::new();
    if player_ref.selected_slot(host_ref).is_some_and(|selected| slots.contains_key(&(selected as u32))) {
        equipment.push("mainhand".to_owned());
    }
    for (name, slot) in [("offhand", 40u32), ("head", 39), ("chest", 38), ("legs", 37), ("feet", 36)] {
        if slots.contains_key(&slot) {
            equipment.push(name.to_owned());
        }
    }
    let mut enchantments: Vec<String> = Vec::new();
    for slot in [40u32, 39, 38, 37, 36] {
        if let Some(stack) = slots.get(&slot) {
            for id in convert::read_stack(host_ref, stack).enchantments.into_keys() {
                if !enchantments.contains(&id) {
                    enchantments.push(id);
                }
            }
        }
    }
    if let Some(selected) = player_ref.selected_slot(host_ref) {
        if let Some(stack) = slots.get(&(selected as u32)) {
            for id in convert::read_stack(host_ref, stack).enchantments.into_keys() {
                if !enchantments.contains(&id) {
                    enchantments.push(id);
                }
            }
        }
    }
    let mut state = entity_events_v1::EntityState {
        kind: "minecraft:player".to_owned(),
        sprinting: entity.is_sprinting(host_ref).unwrap_or(false),
        on_ground: entity.on_ground(host_ref).unwrap_or(false),
        effects: effects.iter().map(|effect| effect.id.id(host_ref)).collect(),
        effect_levels: effects
            .iter()
            .map(|effect| (effect.id.id(host_ref), i32::from(effect.amplifier)))
            .collect(),
        health: living.and_then(|living| living.health(host_ref)),
        max_health: living
            .and_then(|living| living.attribute_base(host_ref, "minecraft:max_health"))
            .map(|value| value as f32),
        armor_coverage: Some(entity_events_v1::armor_coverage(worn_count)),
        crouching: entity.is_crouching(host_ref).unwrap_or(false),
        ..entity_events_v1::EntityState::default()
    };
    state.equipment = Some(equipment);
    state.enchantments = enchantments;
    // Surroundings (production read_surroundings at the feet block,
    // eyes 1.62 above).
    let block = [position[0].floor() as i32, position[1].floor() as i32, position[2].floor() as i32];
    if let Some(level) = player_ref.level(host_ref) {
        let biome = level.biome_at(host_ref, block);
        let (rain, thunder) = level.weather(host_ref).unwrap_or((0.0, 0.0));
        let raining = rain > 0.2;
        let block_light = level.brightness(host_ref, mod_api::LightLayer::Block, block).unwrap_or(0);
        let sky_light = level.brightness(host_ref, mod_api::LightLayer::Sky, block).unwrap_or(0);
        state.block_light = Some(u8::try_from(block_light).unwrap_or(0));
        state.sky_light = Some(u8::try_from(sky_light).unwrap_or(0));
        state.sky_darken = entity_events_v1::sky_darken(rain, thunder, level.day_time(host_ref).unwrap_or(0));
        state.y = Some(f64::from(block[1]));
        state.rain_exposed = entity_events_v1::rain_exposed(raining, u8::try_from(sky_light).unwrap_or(0), biome.as_deref(), block[1]);
        state.thundering = thunder > 0.2;
        state.biome_temperature = biome
            .as_deref()
            .and_then(entity_events_v1::biome_climate)
            .map(|(base, _)| entity_events_v1::temperature_at(base, block[1]));
        state.biome = biome;
        let eye_block = [block[0], (position[1] + 1.62).floor() as i32, block[2]];
        if let Some(eye_key) = level.block(host_ref, eye_block) {
            let eye_id = super::keys::block_id(host_ref, eye_key);
            let waterlogged =
                level.block_property(host_ref, eye_block, "waterlogged").as_deref() == Some("true");
            state.eyes_in_water = entity_events_v1::holds_water(&eye_id, waterlogged);
        }
        state.in_water = level.block(host_ref, block).is_some_and(|key| {
            let id = super::keys::block_id(host_ref, key);
            let waterlogged =
                level.block_property(host_ref, block, "waterlogged").as_deref() == Some("true");
            entity_events_v1::holds_water(&id, waterlogged)
        });
    }
    state.y = Some(position[1]);
    state
}
