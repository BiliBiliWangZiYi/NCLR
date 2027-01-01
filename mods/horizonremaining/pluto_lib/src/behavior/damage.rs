//! The damage family — the port of production's damage receivers
//! (hooks.rs 6065–6348, pin 441f49d5), merged and reshaped where
//! the new API forces it. Every reshape is recorded here and in
//! BEHAVIOR2-REPORT.md:
//!
//! - The damage receivers proper (`living_incoming_damage`,
//!   `living_damage_pre` / `post`, `living_knockback`) receive only
//!   a `LevelRandomHost` (vocab `src/world/types.rs:1430`): level
//!   reads and the level random, **no entity access, no player
//!   list, no entity mutation** — and production's v2 weapon-hit
//!   hook had a full host. So the pure dispatches run on the facts
//!   the events themselves carry, and everything host-shaped the
//!   callbacks queue (effect grants, hit actions) is stashed here
//!   and landed by `entity_tick_post`, the first receiver with a
//!   server host that names the entity. Timing reshape, recorded.
//! - The weapon hit's facts are therefore the event's own: the
//!   weapon stack crosses through the bridge's primed key cache
//!   (an unprimed key reads as no weapon), the attacker's uuid and
//!   game mode are unreachable (`attacker_player: None`,
//!   `attacker_game_mode: -1`, attack ticks read as charged — the
//!   mob-attacker answers), the attacker state is None, and the
//!   looting-slot note is skipped (it keys on the attacker's uuid).
//! - `note_damage_parties` is not called: the event carries no
//!   attacker-is-player fact (production's v3 hook had the
//!   attacker's uuid). Looting claims degrade to unnoted, exactly
//!   as when v3 did not fire.
//! - The wearer-hit note production's player-hurt *sink* built (a
//!   pack transport with a full hurt report) is rebuilt here from
//!   the incoming event's facts: the attacker kind and state are
//!   not on the event, so the WearerHit carries an empty kind and
//!   a default attacker state; its damage type, amount and direct
//!   entity are resolved by `resolve_wearer_hit` at the damage
//!   stage, as the pure design intends.
//! - `living_visibility` stays unimplemented: the pure dispatch
//!   keys on the wearer's uuid, and neither `LivingRef` nor the
//!   receiver's `&dyn Host` can produce it at f1bb66f (the uuid
//!   read is `EntityRef::uuid(&mut ServerHost)`, generated host
//!   impl L1139; the event hands over a LivingRef and a read-only
//!   host). Gap candidate, recorded in the report.
//! - `movement_input` dispatches with entity -1 and no using
//!   stack: the receiver's `&dyn ClientHost` names no local player
//!   at this pin (production read the acting player's). The pure
//!   callbacks still see and may scale the impulses, which are
//!   written back.

use std::cell::Cell;
use std::sync::Mutex;

use super::{entities, entity_actions, keys, lifecycle, player_ops};
use crate::pure::entity_events_v1::{
    self, ActionTarget, CriticalHit, EffectGrant, EntityAction, EntityInfo, KnockbackModification,
    LivingDamage, WeaponHit, WearerHit,
};
use crate::pure::living_fall_v1;
use crate::pure::player_api::StackData;

thread_local! {
    /// Production's COUNTER_HURT marker: while the armor's thorns
    /// damage is being dealt by the player tick, the damage hooks
    /// hear it but must not treat it as a fresh weapon hit.
    static COUNTER_HURT: Cell<bool> = const { Cell::new(false) };
}

/// Whether thorns counter-damage is currently being dealt.
pub fn counter_hurt_active() -> bool {
    COUNTER_HURT.with(Cell::get)
}

/// Runs `f` with the counter-hurt marker set (the player tick's
/// thorns hurts).
pub fn with_counter_hurt<R>(f: impl FnOnce() -> R) -> R {
    COUNTER_HURT.with(|flag| {
        let previous = flag.replace(true);
        let result = f();
        flag.set(previous);
        result
    })
}

static PENDING_GRANTS: Mutex<Vec<(i32, EffectGrant)>> = Mutex::new(Vec::new());
static PENDING_ACTIONS: Mutex<Vec<(i32, i32, i32, EntityAction)>> = Mutex::new(Vec::new());

fn stash_grants(entity: i32, grants: Vec<EffectGrant>) {
    if grants.is_empty() || entity < 0 {
        return;
    }
    if let Ok(mut queue) = PENDING_GRANTS.lock() {
        queue.extend(grants.into_iter().map(|grant| (entity, grant)));
    }
}

fn stash_actions(attacker: i32, victim: i32, actions: Vec<EntityAction>) {
    if let Ok(mut queue) = PENDING_ACTIONS.lock() {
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
            let lands_on = match target {
                ActionTarget::Attacker => attacker,
                ActionTarget::Victim => victim,
            };
            if lands_on >= 0 {
                queue.push((lands_on, attacker, victim, action));
            }
        }
    }
}

/// Lands everything the damage receivers stashed for `entity`,
/// plus the pure side's own late actions for it. Called at the head
/// of `entity_tick_post`, production's order for late actions.
pub fn drain_pending(host: &mut dyn mod_api::ServerHost, dimension: &str, entity: i32) {
    let grants: Vec<EffectGrant> = PENDING_GRANTS
        .lock()
        .map(|mut queue| {
            let (mine, rest): (Vec<_>, Vec<_>) =
                std::mem::take(&mut *queue).into_iter().partition(|(who, _)| *who == entity);
            *queue = rest;
            mine.into_iter().map(|(_, grant)| grant).collect()
        })
        .unwrap_or_default();
    for grant in grants {
        if grant.duration <= 0 || grant.amplifier < 0 {
            continue;
        }
        let Some(target) = host.entity(entity as u32) else { continue };
        let host_ref: &dyn mod_api::Host = host;
        let Some(living) = host_ref.living(target) else { continue };
        let Some(key) = host_ref.effect_key(&grant.effect) else { continue };
        let active = mod_api::ActiveEffect::new(
            key,
            grant.duration,
            grant.amplifier,
            false,
            true,
            true,
        );
        living.add_effect(host, &active);
    }
    let actions: Vec<(i32, i32, EntityAction)> = PENDING_ACTIONS
        .lock()
        .map(|mut queue| {
            let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *queue)
                .into_iter()
                .partition(|(who, _, _, _)| *who == entity);
            *queue = rest;
            mine.into_iter().map(|(_, attacker, victim, action)| (attacker, victim, action)).collect()
        })
        .unwrap_or_default();
    for (attacker, victim, action) in actions {
        entity_actions::apply_entity_actions(host, dimension, attacker, victim, vec![action]);
    }
    for (attacker, victim, action) in entity_events_v1::take_late_actions(entity) {
        entity_actions::apply_entity_actions(host, dimension, attacker, victim, vec![action]);
    }
}

/// The pure side's none-marker: the new API's HurtSource uses 0 for
/// "no entity" (vocab `src/entity/health.rs:191`), the pure side
/// uses a negative id.
fn named(id: i32) -> i32 {
    if id == 0 {
        -1
    } else {
        id
    }
}

fn damage_of(
    entity: i32,
    kind: &str,
    source: &mod_api::HurtSource,
    amount: f32,
) -> LivingDamage {
    LivingDamage {
        entity,
        kind: kind.to_owned(),
        damage_type: source.damage_type.to_owned(),
        attacker: named(source.causing),
        direct: named(source.direct),
        amount,
    }
}

/// A stack's pure data through the primed key cache only — the
/// damage receivers have no host to resolve an unprimed key with.
fn cached_stack(stack: &mod_api::ItemStack) -> Option<StackData> {
    let item = keys::item_id_cached(stack.item())?;
    Some(StackData { item, count: stack.count(), damage: stack.damage(), ..Default::default() })
}

/// `living_incoming_damage`: production's v1 (allow / modify_hurt),
/// v2 (weapon hit) and the player-hurt sink's wearer note, merged
/// into the one receiver this API offers, in production's order.
pub fn incoming_damage(
    _level: &mut dyn mod_api::LevelRandomHost,
    event: &mut mod_api::LivingIncomingDamageEvent<'_>,
) -> mod_api::Flow {
    let damage = damage_of(
        event.entity,
        event.kind,
        event.source,
        event.container.new_damage() as f32,
    );
    if !entity_events_v1::allow_damage(&damage) {
        event.cancelled = true;
        return mod_api::Flow::Cancel;
    }
    // The wearer note (production's player-hurt sink ran before the
    // damage events of the same call): only when the victim is the
    // one known wearer.
    if entity_events_v1::only_wearer_entity() == Some(event.entity) {
        let hit = WearerHit {
            attacker: damage.attacker,
            kind: String::new(),
            damage_type: damage.damage_type.clone(),
            amount: damage.amount,
            direct: -1,
            attacker_state: entity_events_v1::EntityState::default(),
            attacker_position: event.source.position,
            armor: entity_events_v1::armor_of_the_only_wearer(),
            effects: std::cell::RefCell::new(Vec::new()),
            self_effects: std::cell::RefCell::new(Vec::new()),
            counter_damage: std::cell::RefCell::new(Vec::new()),
            actions: std::cell::RefCell::new(Vec::new()),
        };
        entity_events_v1::hit_states(
            event.entity,
            Some(entity_events_v1::EntityState::default()),
            None,
        );
        entity_events_v1::note_wearer_hit(Some(event.entity), hit);
    }
    // The weapon hit (production's v2), on the event's own facts.
    if event.weapon.is_some() && !counter_hurt_active() {
        let weapon = event.weapon.and_then(cached_stack);
        let hit = WeaponHit {
            entity: event.entity,
            kind: event.kind.to_owned(),
            attacker: damage.attacker,
            attacker_player: None,
            dimension: String::new(),
            weapon,
            damage_dealt: damage.amount,
            attack_ticks: entity_events_v1::ATTACK_TICKS_CHARGED,
            attacker_game_mode: -1,
            attacker_state: None,
            target_state: Some(entity_events_v1::EntityState {
                kind: event.kind.to_owned(),
                y: Some(event.victim.position[1]),
                ..entity_events_v1::EntityState::default()
            }),
            target_position: Some(event.victim.position),
            attacker_position: event.source.position,
            armor: entity_events_v1::armor_worn_by(damage.attacker),
            effects: std::cell::RefCell::new(Vec::new()),
            actions: std::cell::RefCell::new(Vec::new()),
        };
        entity_events_v1::hit_positions(event.entity, event.source.position, Some(event.victim.position));
        entity_events_v1::note_weapon_hit(&hit, &damage.damage_type);
        let grants = entity_events_v1::weapon_hit(&hit);
        stash_grants(event.entity, grants);
        let actions = entity_events_v1::take_weapon_actions(&hit);
        stash_actions(damage.attacker, event.entity, actions);
    }
    let amount = entity_events_v1::modify_hurt(&damage);
    event.container.set_new_damage(amount);
    let resolved = LivingDamage { amount, ..damage.clone() };
    let grants = entity_events_v1::resolve_wearer_hit(&resolved);
    stash_grants(damage.attacker, grants);
    mod_api::Flow::Continue
}

/// `living_damage_pre`: production noted the killing direct entity
/// and ran `modify_damage`; the vendored pure pairs the weapon-hit
/// note at the incoming stage with `weapon_hit_dealt` here.
pub fn damage_pre(
    _level: &mut dyn mod_api::LevelRandomHost,
    event: &mut mod_api::LivingDamagePreEvent<'_>,
) {
    entity_events_v1::note_killing_direct(event.entity, named(event.source.direct));
    let damage = damage_of(
        event.entity,
        event.kind,
        event.source,
        event.container.new_damage() as f32,
    );
    let grants = entity_events_v1::weapon_hit_dealt(&damage);
    stash_grants(event.entity, grants);
    let amount = entity_events_v1::modify_damage(&damage);
    event.container.set_new_damage(amount);
}

/// `living_knockback`: production's `modify_knockback` writeback.
pub fn knockback(
    _level: &mut dyn mod_api::LevelRandomHost,
    event: &mut mod_api::LivingKnockbackEvent<'_>,
) -> mod_api::Flow {
    let modification = KnockbackModification {
        entity: event.entity,
        kind: event.kind.to_owned(),
        attacker: event.attacker,
        attacker_main: event.attacker_main.and_then(cached_stack),
        attacker_off: event.attacker_off.and_then(cached_stack),
        strength: Cell::new(event.strength),
        x: Cell::new(event.x),
        z: Cell::new(event.z),
        cancel: Cell::new(event.cancelled),
    };
    match entity_events_v1::modify_knockback(&modification) {
        Some((strength, x, z)) => {
            event.strength = strength;
            event.x = x;
            event.z = z;
            mod_api::Flow::Continue
        }
        None => {
            event.cancelled = true;
            mod_api::Flow::Cancel
        }
    }
}

/// `living_death`: production's `after_death` dispatch (attacker 0
/// reads as none, the direct entity is not named, amount 0).
pub fn death(
    host: &mut dyn mod_api::ServerHost,
    event: &mut mod_api::LivingDeathEvent<'_>,
) -> mod_api::Flow {
    let damage = LivingDamage {
        entity: event.entity as i32,
        kind: event.kind.to_owned(),
        damage_type: event.source.damage_type.to_owned(),
        attacker: named(event.source.causing),
        direct: -1,
        amount: 0.0,
    };
    let dimension = {
        let host_ref: &dyn mod_api::Host = host;
        host_ref
            .entity(event.entity)
            .and_then(|entity| entity.level(host_ref))
            .and_then(|level| level.dimension().id(host_ref))
    };
    match dimension {
        Some(dimension) => {
            entities::scoped_full(host, &dimension, || {
                entity_events_v1::after_death(&damage);
            });
        }
        None => {
            player_ops::scoped_server(host, || entity_events_v1::after_death(&damage));
        }
    }
    mod_api::Flow::Continue
}

/// `living_experience_drop`: production recovered the killer from
/// the loot report's note; this event names the attacking player
/// directly, and the note is the fallback.
pub fn experience_drop(
    host: &mut dyn mod_api::ServerHost,
    event: &mut mod_api::LivingExperienceDropEvent<'_>,
) -> mod_api::Flow {
    let entity = event.entity as i32;
    let mut player = event.attacking_player.map(|uuid| {
        let id = host
            .player(uuid)
            .map(|player| player.entity().id() as i32)
            .unwrap_or(0);
        (uuid, id)
    });
    if player.is_none() {
        if let Some(uuid) = entity_events_v1::take_experience_attacker(entity) {
            let id = host
                .player(uuid)
                .map(|player| player.entity().id() as i32)
                .unwrap_or(0);
            player = Some((uuid, id));
        }
    }
    let projectile_tool = entity_events_v1::take_killing_direct(entity)
        .and_then(|direct| u32::try_from(direct).ok())
        .and_then(entity_events_v1::projectile_tool);
    let looting_slot = player
        .and_then(|(uuid, _)| entity_events_v1::take_looting_slot(uuid, entity));
    let effects: Vec<(String, i32)> = {
        let host_ref: &dyn mod_api::Host = host;
        host_ref
            .entity(event.entity)
            .and_then(|entity_ref| host_ref.living(entity_ref))
            .and_then(|living| living.effects(host_ref))
            .unwrap_or_default()
            .into_iter()
            .map(|effect| (effect.id.id(host_ref), i32::from(effect.amplifier)))
            .collect()
    };
    let drop = entity_events_v1::ExperienceDrop {
        entity,
        kind: event.kind.to_owned(),
        player,
        effects,
        projectile_tool,
        looting_slot,
        experience: Cell::new(event.amount),
    };
    event.amount = player_ops::scoped_server(host, || {
        entity_events_v1::experience_drop(&drop)
    });
    mod_api::Flow::Continue
}

/// `critical_hit`: production read the acting player; this event
/// names no attacker, so the sole logged-in player stands in (the
/// production no-acting-player case otherwise).
pub fn critical_hit(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::CriticalHitEvent<'_>) {
    let mut attacker_entity = -1;
    let mut on_ground = false;
    let mut in_water = false;
    if let Some((uuid, _)) = lifecycle::sole_player() {
        if let Some(player) = host.player(uuid) {
            let entity = player.entity();
            attacker_entity = entity.id() as i32;
            let host_ref: &dyn mod_api::Host = host;
            on_ground = entity.on_ground(host_ref).unwrap_or(false);
            if let (Some(position), Some(level)) = (entity.position(host_ref), player.level(host_ref)) {
                let feet = [
                    position[0].floor() as i32,
                    position[1].floor() as i32,
                    position[2].floor() as i32,
                ];
                in_water = level.block(host_ref, feet).is_some_and(|key| {
                    let id = keys::block_id(host_ref, key);
                    let waterlogged =
                        level.block_property(host_ref, feet, "waterlogged").as_deref()
                            == Some("true");
                    entity_events_v1::holds_water(&id, waterlogged)
                });
            }
        }
    }
    let hit = CriticalHit {
        attacker_entity,
        attacker_on_ground: on_ground,
        attacker_in_water: in_water,
        target_kind: event.target_kind.to_owned(),
        vanilla_critical: event.vanilla_critical,
        critical: Cell::new(event.critical),
        damage_multiplier: Cell::new(event.damage_multiplier),
    };
    player_ops::scoped_server(host, || entity_events_v1::critical_hit(&hit));
    event.critical = hit.critical.get();
    event.damage_multiplier = hit.damage_multiplier.get();
}

/// `living_fall`: the pure fall dispatch with writeback.
pub fn fall(
    _context: &dyn mod_api::LoopContext,
    event: &mut mod_api::LivingFallEvent<'_>,
) -> mod_api::Flow {
    if !living_fall_v1::fall_heard() {
        return mod_api::Flow::Continue;
    }
    let fall = living_fall_v1::LivingFall {
        entity: event.entity,
        kind: event.kind.to_owned(),
        distance: Cell::new(event.distance),
        multiplier: Cell::new(event.multiplier),
    };
    let stands = living_fall_v1::fall(&fall);
    event.distance = fall.distance.get();
    event.multiplier = fall.multiplier.get();
    if stands {
        mod_api::Flow::Continue
    } else {
        event.cancelled = true;
        mod_api::Flow::Cancel
    }
}

/// `living_jump`: the pure dispatch only, as in production.
pub fn jump(_context: &dyn mod_api::LoopContext, event: &mut mod_api::LivingJumpEvent<'_>) {
    entity_events_v1::living_jump(&entity_events_v1::LivingJump {
        entity: event.entity as i32,
        kind: event.kind.to_owned(),
    });
}

/// `movement_input`: see the module doc for the recorded reshape.
pub fn movement_input(
    _host: &dyn mod_api::ClientHost,
    event: &mut mod_api::MovementInputEvent,
) {
    let input = entity_events_v1::MovementInput {
        entity: -1,
        forward: Cell::new(event.forward),
        strafe: Cell::new(event.strafe),
        jump: Cell::new(event.jump),
        sneak: Cell::new(event.sneak),
        using_item: false,
        using: None,
    };
    entity_events_v1::movement_input(&input);
    event.forward = input.forward.get();
    event.strafe = input.strafe.get();
    event.jump = input.jump.get();
    event.sneak = input.sneak.get();
}

/// `entity_tick_pre`: production's heard gate + `entity_tick_before`.
pub fn entity_tick_pre(
    host: &mut dyn mod_api::ServerHost,
    event: &mut mod_api::EntityTickPreEvent<'_>,
) -> mod_api::Flow {
    if !entity_events_v1::entity_tick_heard() {
        return mod_api::Flow::Continue;
    }
    let info = EntityInfo {
        id: event.entity,
        kind: event.kind.to_owned(),
        dimension: event.dimension.to_owned(),
    };
    let allowed = entities::scoped_full(host, event.dimension, || {
        entity_events_v1::entity_tick_before(&info)
    });
    if allowed {
        mod_api::Flow::Continue
    } else {
        event.cancelled = true;
        mod_api::Flow::Cancel
    }
}

/// `entity_tick_post`: production drained the entity's late
/// actions first, then ran the mob tick for non-player kinds, then
/// the after report.
pub fn entity_tick_post(
    host: &mut dyn mod_api::ServerHost,
    event: &mut mod_api::EntityTickPostEvent<'_>,
) {
    drain_pending(host, event.dimension, event.entity as i32);
    if event.kind != "minecraft:player" && entity_events_v1::mob_tick_heard() {
        let entity = {
            let host_ref: &dyn mod_api::Host = host;
            host_ref.entity(event.entity)
        };
        if let Some(entity) = entity {
            if let Some(tick) = entities::build_mob_tick(host, event.dimension, entity) {
                entities::scoped_full(host, event.dimension, || {
                    entity_events_v1::mob_tick(&tick);
                });
            }
        }
    }
    if entity_events_v1::entity_tick_heard() {
        let info = EntityInfo {
            id: event.entity,
            kind: event.kind.to_owned(),
            dimension: event.dimension.to_owned(),
        };
        entities::scoped_full(host, event.dimension, || {
            entity_events_v1::entity_tick_after(&info);
        });
    }
}
