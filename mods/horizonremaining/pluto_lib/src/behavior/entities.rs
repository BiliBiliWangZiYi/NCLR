//! The entity adapter over the new API's handles — the port of
//! production's `HostEntities` (hooks.rs 2205–2467, pin 441f49d5),
//! with the reshapes the new API forces recorded here and in
//! BEHAVIOR2-REPORT.md:
//!
//! - Production merged three host lists (item entities, entities,
//!   and a player-list fallback with an entity-id-0 owner rule). The
//!   new API's `LevelRef::entities_in` (vocab
//!   `src/world/types.rs`, generated host impl L1781) is the single
//!   list; refs are direct, so the id-0 fallback has no counterpart.
//! - `discard` was an Age-6000 NBT merge on the old host (it had no
//!   remove call); `EntityRef::discard` (generated host impl L1281)
//!   removes directly.
//! - Teleport was a four-step chain (mob teleport → player direct →
//!   queued player teleport → move_entity transport);
//!   `EntityRef::teleport_to` (L1177) is one call for every kind.
//! - Knockback had no `LivingEntity.knockback` reach in the old
//!   action applier either — it computed the pure `knockback_delta`
//!   and pushed; the adapter does the same through
//!   `EntityRef::push` (L1253). The ops-level resistance scaling the
//!   trait doc describes is not reproduced (recorded).
//! - `leave_ground` and `ignite_creeper` keep the trait defaults
//!   (`false`): no move or fuse reach exists on EntityRef or
//!   LivingRef at f1bb66f (the `prime_fuse` in the generated file
//!   is MinecartRef's, L3514). Gap candidates. `spin_attack`, by
//!   contrast, is `LivingRef::set_riptiding` (vocab
//!   `src/host/living.rs:686`, `LivingEntity.startAutoSpinAttack`)
//!   with production's 20 ticks at 8 damage.
//! - `add_effect` applies through `LivingRef::add_effect` (L3032)
//!   directly; production pushed through the mob-effect pack
//!   transport so the effect landed after the hook returned.

use super::{convert, keys, scope};
use crate::pure::base::Identifier;
use crate::pure::entity_api_v1::{EntityOps, LivingFacts, WorldEntity};
use crate::pure::entity_events_v1::knockback_delta;

/// The entity adapter for one dimension, holding the server host as
/// the two words of its fat pointer (the scope module's pattern).
pub struct HostEntities {
    words: [usize; 2],
    dimension: String,
}

impl HostEntities {
    pub fn server(host: &mut dyn mod_api::ServerHost, dimension: &str) -> Self {
        // SAFETY: the words are only rejoined while the caller's
        // host borrow lives — the extent `scoped_server` installs
        // this adapter for.
        let words = unsafe {
            std::mem::transmute::<&mut dyn mod_api::ServerHost, [usize; 2]>(host)
        };
        Self { words, dimension: dimension.to_owned() }
    }

    fn host(&mut self) -> &mut dyn mod_api::ServerHost {
        // SAFETY: see `server`.
        unsafe { std::mem::transmute::<[usize; 2], &mut dyn mod_api::ServerHost>(self.words) }
    }

    fn entity(&mut self, id: u64) -> Option<mod_api::EntityRef> {
        let host = self.host();
        host.entity(u32::try_from(id).ok()?)
    }

    fn kind_of_ref(&mut self, entity: mod_api::EntityRef) -> Option<String> {
        let host = self.host();
        let host_ref: &dyn mod_api::Host = host;
        entity.kind(host_ref).map(|key| key.id(host_ref))
    }
}

/// Runs `f` with the server host scope and this adapter installed
/// as the pure surface's entity ops.
pub fn scoped_server<R>(
    host: &mut dyn mod_api::ServerHost,
    dimension: &str,
    f: impl FnOnce() -> R,
) -> R {
    let mut ops = HostEntities::server(host, dimension);
    scope::with_server_host(host, || {
        crate::pure::entity_api_v1::with_entities(&mut ops, f)
    })
}

/// Runs `f` with the entity ops and the player ops both installed
/// (plus the current-host scope) — the combined scope production's
/// `scoped` helper gave its entity-carrying dispatches. Both
/// adapters hold only the host's pointer words, so both are built
/// before either scope is installed.
pub fn scoped_full<R>(
    host: &mut dyn mod_api::ServerHost,
    dimension: &str,
    f: impl FnOnce() -> R,
) -> R {
    let mut entities = HostEntities::server(host, dimension);
    let mut players = super::player_ops::HostPlayerOps::server(host);
    scope::with_server_host(host, || {
        crate::pure::entity_api_v1::with_entities(&mut entities, || {
            crate::pure::player_api::with_ops(&mut players, f)
        })
    })
}

/// Whether the entity standing at `feet` in `level` counts as on a
/// climbable — the port of production's `entity_on_climbable`
/// (hooks.rs 1181). `tag` reads a block tag through the host.
pub fn entity_on_climbable(
    host: &dyn mod_api::Host,
    level: mod_api::LevelRef,
    kind: &str,
    feet: [i32; 3],
    climbing: bool,
    gliding: bool,
) -> bool {
    // Spiders climb by their own flag.
    if matches!(kind, "minecraft:spider" | "minecraft:cave_spider") {
        return climbing;
    }
    // The horse family never counts as climbing.
    if matches!(
        kind,
        "minecraft:horse"
            | "minecraft:donkey"
            | "minecraft:mule"
            | "minecraft:skeleton_horse"
            | "minecraft:zombie_horse"
            | "minecraft:llama"
            | "minecraft:trader_llama"
            | "minecraft:camel"
            | "minecraft:camel_husk"
            | "minecraft:ghast"
            | "minecraft:phantom"
            | "minecraft:happy_ghast"
    ) {
        return false;
    }
    let block_at = |pos: [i32; 3]| level.block(host, pos).map(|key| keys::block_id(host, key));
    if gliding {
        if let Some(key) = level.block(host, feet) {
            if host.block_in_tag(key, "minecraft:can_glide_through").unwrap_or(false) {
                return false;
            }
        }
    }
    if let Some(key) = level.block(host, feet) {
        if host.block_in_tag(key, "minecraft:climbable").unwrap_or(false) {
            return true;
        }
    }
    // An open trapdoor over a ladder with a matching facing counts.
    let above = [feet[0], feet[1] + 1, feet[2]];
    let ladder = block_at(feet).unwrap_or_default();
    if ladder == "minecraft:ladder" {
        let door = block_at(above).unwrap_or_default();
        if door.ends_with("_trapdoor")
            && level.block_property(host, above, "open").as_deref() == Some("true")
            && level.block_property(host, above, "facing")
                == level.block_property(host, feet, "facing")
        {
            return true;
        }
    }
    false
}

/// Builds the pure `MobTick` for one entity — the port of
/// production's `build_mob_tick` (hooks.rs 1207): armor and hands
/// list every piece with count > 0, effects in (id, amplifier,
/// ticks) order.
pub fn build_mob_tick(
    host: &mut dyn mod_api::ServerHost,
    dimension: &str,
    entity: mod_api::EntityRef,
) -> Option<crate::pure::entity_events_v1::MobTick> {
    let host_ref: &dyn mod_api::Host = host;
    let living = host_ref.living(entity)?;
    let kind = entity.kind(host_ref).map(|key| key.id(host_ref))?;
    let position = entity.position(host_ref)?;
    let mut armor: Vec<(String, crate::pure::player_api::StackData)> = Vec::new();
    for (name, slot) in [
        ("feet", mod_api::EquipmentSlot::Feet),
        ("legs", mod_api::EquipmentSlot::Legs),
        ("chest", mod_api::EquipmentSlot::Chest),
        ("head", mod_api::EquipmentSlot::Head),
    ] {
        if let Some(stack) = living.equipment(host_ref, slot) {
            let data = convert::read_stack(host_ref, &stack);
            if data.count > 0 {
                armor.push((name.to_owned(), data));
            }
        }
    }
    let mut hands: Vec<(String, crate::pure::player_api::StackData)> = Vec::new();
    for (name, hand) in [("mainhand", mod_api::Hand::Main), ("offhand", mod_api::Hand::Off)] {
        if let Some(stack) = living.hand_item(host_ref, hand) {
            let data = convert::read_stack(host_ref, &stack);
            if data.count > 0 {
                hands.push((name.to_owned(), data));
            }
        }
    }
    let effects: Vec<(String, i32, i32)> = living
        .effects(host_ref)
        .unwrap_or_default()
        .into_iter()
        .map(|effect| (effect.id.id(host_ref), i32::from(effect.amplifier), effect.duration))
        .collect();
    let feet = [
        position[0].floor() as i32,
        position[1].floor() as i32,
        position[2].floor() as i32,
    ];
    let climbing = living.is_climbing(host_ref).unwrap_or(false);
    let gliding = living.is_gliding(host_ref).unwrap_or(false);
    let on_climbable = entity
        .level(host_ref)
        .map(|level| entity_on_climbable(host_ref, level, &kind, feet, climbing, gliding))
        .unwrap_or(false);
    let _ = dimension;
    Some(crate::pure::entity_events_v1::MobTick {
        entity: entity.id() as i32,
        kind,
        dimension: dimension.to_owned(),
        position,
        velocity: entity.velocity(host_ref).unwrap_or([0.0, 0.0, 0.0]),
        on_ground: entity.on_ground(host_ref).unwrap_or(false),
        in_water: entity.is_in_water(host_ref).unwrap_or(false),
        on_climbable,
        climbing,
        gliding,
        armor,
        hands,
        effects,
    })
}

impl EntityOps for HostEntities {
    fn entities_in(&mut self, min: [f64; 3], max: [f64; 3]) -> Vec<WorldEntity> {
        let dimension = self.dimension.clone();
        let host = self.host();
        let Some(level) = host.level(&dimension) else { return Vec::new() };
        let host_ref: &dyn mod_api::Host = host;
        let Some(refs) = level.entities_in(host_ref, min, max) else { return Vec::new() };
        let mut out = Vec::new();
        for entity in refs {
            let Some(kind) = entity.kind(host_ref) else { continue };
            let kind_id = kind.id(host_ref);
            let item = host_ref
                .item_entity(entity)
                .and_then(|item| item.stack(host_ref))
                .and_then(|stack| convert::slot_of(host_ref, &stack));
            let living = host_ref.living(entity).map(|living| {
                let effects = living.effects(host_ref).unwrap_or_default();
                let fire_resistant = effects
                    .iter()
                    .any(|effect| effect.id.id(host_ref) == "minecraft:fire_resistance");
                // A player's invulnerability is its game mode; a
                // mob's is its Invulnerable flag. Players resolve
                // through their uuid, as production's player-list
                // fallback did.
                let mut invulnerable = false;
                let mut spectator = false;
                if kind_id == "minecraft:player" {
                    if let Some(player) = level
                        .online_players(host_ref)
                        .unwrap_or_default()
                        .into_iter()
                        .find(|player| player.entity() == entity)
                    {
                        invulnerable = player.is_creative(host_ref).unwrap_or(false)
                            || player.is_spectator(host_ref).unwrap_or(false);
                        spectator = player.is_spectator(host_ref).unwrap_or(false);
                    }
                }
                LivingFacts {
                    fire_immune: entity.fire_immune(host_ref).unwrap_or(false),
                    invulnerable,
                    fire_resistant,
                    spectator,
                }
            });
            if item.is_none() && living.is_none() {
                continue;
            }
            let Ok(kind) = Identifier::parse(&kind_id) else { continue };
            out.push(WorldEntity { id: u64::from(entity.id()), kind, item, living });
        }
        out
    }

    fn discard(&mut self, id: u64) -> bool {
        let Some(entity) = self.entity(id) else { return false };
        let host = self.host();
        if host.item_entity(entity).is_none() {
            return false;
        }
        entity.discard(host)
    }

    fn set_item(&mut self, id: u64, stack: &crate::pure::block_entity_api_v1::ItemSlot) -> bool {
        let Some(entity) = self.entity(id) else { return false };
        let host = self.host();
        let Some(item) = host.item_entity(entity) else { return false };
        let host_ref: &dyn mod_api::Host = host;
        let Some(native) = convert::native_stack(host_ref, Some(stack.clone())) else {
            return false;
        };
        item.set_stack(host, native).unwrap_or(false)
    }

    fn hurt(&mut self, id: u64, amount: f32, damage_type: &str) -> bool {
        let Some(entity) = self.entity(id) else { return false };
        let host = self.host();
        entity.hurt(host, damage_type, amount, None, None).unwrap_or(false)
    }

    fn position_of(&mut self, id: u64) -> Option<[f64; 3]> {
        let entity = self.entity(id)?;
        let host = self.host();
        entity.position(host)
    }

    fn effects_of(&mut self, id: u64) -> Vec<(String, i32, i32)> {
        let Some(entity) = self.entity(id) else { return Vec::new() };
        let host = self.host();
        let host_ref: &dyn mod_api::Host = host;
        host_ref
            .living(entity)
            .and_then(|living| living.effects(host_ref))
            .unwrap_or_default()
            .into_iter()
            .map(|effect| (effect.id.id(host_ref), i32::from(effect.amplifier), effect.duration))
            .collect()
    }

    fn velocity_of(&mut self, id: u64) -> Option<[f64; 3]> {
        let entity = self.entity(id)?;
        let host = self.host();
        entity.velocity(host)
    }

    fn bounds_of(&mut self, id: u64) -> Option<[[f64; 3]; 2]> {
        self.bounding_box_of(id)
    }

    fn set_velocity(&mut self, id: u64, velocity: [f64; 3]) -> bool {
        let Some(entity) = self.entity(id) else { return false };
        if self.kind_of_ref(entity).as_deref() == Some("minecraft:player") {
            return false;
        }
        let host = self.host();
        entity.set_velocity(host, velocity)
    }

    fn bounding_box_of(&mut self, id: u64) -> Option<[[f64; 3]; 2]> {
        let entity = self.entity(id)?;
        let host = self.host();
        entity.bounding_box(host)
    }

    fn teleport(&mut self, id: u64, pos: [f64; 3]) -> bool {
        let Some(entity) = self.entity(id) else { return false };
        let host = self.host();
        let rotation = entity.rotation(host);
        entity.teleport_to(host, pos, rotation)
    }

    fn passengers_of(&mut self, vehicle: u64) -> Vec<u64> {
        let Some(entity) = self.entity(vehicle) else { return Vec::new() };
        let host = self.host();
        entity
            .passengers(host)
            .unwrap_or_default()
            .into_iter()
            .map(|passenger| u64::from(passenger.id()))
            .collect()
    }

    fn vehicle_of(&mut self, passenger: u64) -> Option<u64> {
        let entity = self.entity(passenger)?;
        let host = self.host();
        entity.vehicle(host).map(|vehicle| u64::from(vehicle.id()))
    }

    fn start_riding(&mut self, passenger: u64, vehicle: u64) -> bool {
        let (Some(passenger), Some(vehicle)) = (self.entity(passenger), self.entity(vehicle))
        else {
            return false;
        };
        let host = self.host();
        passenger.start_riding(host, vehicle, false)
    }

    fn stop_riding(&mut self, passenger: u64) -> bool {
        let Some(entity) = self.entity(passenger) else { return false };
        let host = self.host();
        entity.stop_riding(host)
    }

    fn id_of_uuid(&mut self, uuid: u128) -> Option<u64> {
        let dimension = self.dimension.clone();
        let host = self.host();
        let level = host.level(&dimension)?;
        let host_ref: &dyn mod_api::Host = host;
        level
            .online_players(host_ref)?
            .into_iter()
            .find(|player| player.uuid() == uuid)
            .map(|player| u64::from(player.entity().id()))
    }

    fn kind_of(&mut self, id: u64) -> Option<Identifier> {
        let entity = self.entity(id)?;
        let host = self.host();
        let host_ref: &dyn mod_api::Host = host;
        let kind = entity.kind(host_ref)?;
        Identifier::parse(&kind.id(host_ref)).ok()
    }

    fn knockback(&mut self, id: u64, strength: f64, x: f64, z: f64) -> bool {
        let Some(entity) = self.entity(id) else { return false };
        let host = self.host();
        let host_ref: &dyn mod_api::Host = host;
        if host_ref.living(entity).is_none() {
            return false;
        }
        let on_ground = entity.on_ground(host_ref).unwrap_or(false);
        let Some(delta) = knockback_delta(strength, x, z, on_ground) else { return false };
        entity.push(host, delta)
    }

    fn push(&mut self, id: u64, delta: [f64; 3]) -> bool {
        let Some(entity) = self.entity(id) else { return false };
        let host = self.host();
        entity.push(host, delta)
    }

    fn spin_attack(&mut self, id: u64) -> bool {
        let Some(entity) = self.entity(id) else { return false };
        if self.kind_of_ref(entity).as_deref() != Some("minecraft:player") {
            return false;
        }
        let host = self.host();
        let host_ref: &dyn mod_api::Host = host;
        let Some(living) = host_ref.living(entity) else { return false };
        living.set_riptiding(host, 20, 8.0)
    }

    fn add_effect(&mut self, id: u64, effect: &str, duration: i32, amplifier: u8) -> bool {
        let Some(entity) = self.entity(id) else { return false };
        let host = self.host();
        let host_ref: &dyn mod_api::Host = host;
        let Some(living) = host_ref.living(entity) else { return false };
        let Some(key) = host_ref.effect_key(effect) else { return false };
        let active = mod_api::ActiveEffect::new(
            key,
            duration,
            i32::from(amplifier),
            false,
            true,
            true,
        );
        living.add_effect(host, &active)
    }
}
