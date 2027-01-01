// Simple Blood inside Horizon's client: `LivingEntityMixin`, `ClientPacketListenerMixin`,
// `PlayerMixin`, `PendingHits`, `Blasts`, `SimpleBloodClient.clientTick` and the particle group.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

use horizon_client::collisions::SceneCollisions;
use horizon_client::gfx::TRANSLUCENT_PARTICLE_OVERLAY;
use horizon_client::mesher::Vertex;
use horizon_client::particles::{ParticleOptions, ParticleType};
use horizon_core::geometry::{Aabb, Vec3};
use horizon_core::random::{LegacyRandom, RandomSource};
use horizon_items::items::ItemStack;
use horizon_protocol::entity_data::Value;
use horizon_protocol::packets::play::Clientbound;
use horizon_world::fluid::{FluidKind, FluidState};
use mod_api::{SoundPlay, SoundSource};
use mod_simpleblood::api;
use mod_simpleblood::body::{Body, Who};
use mod_simpleblood::config;
use mod_simpleblood::emit::{Burst, Emitter, Kind, Sound, Spawn, State as Born, drips_now};
use mod_simpleblood::gui::{self, Ask};
use mod_simpleblood::hit::{
    Attacker, Blast, Held, HitContext, Living, Source, Swing, bleeds_from, nearest_blast, player_may_bleed, weapon_kind,
};
use mod_simpleblood::kinds::BloodKind;
use mod_simpleblood::gore::{self, Coughing};
use mod_simpleblood::mob::{self, Landed, Mobs, Seen};
use mod_simpleblood::mob_table;
use mod_simpleblood::particle::{Box3, Cue, Level, Lying, Particle, Tick, dripped, splashed};
use mod_simpleblood::sound::{self, Budget, HEAR_RANGE, Play};
use mod_simpleblood::surface::Surfaces;
use mod_simpleblood::surface::environment::Thorn;
use mod_simpleblood::surface::footprints::{Footprints, Walker};
use mod_simpleblood::surface::geom::Aabb as Bounds;
use mod_simpleblood::vec::{Rng, V3, v3};

use super::simpleblood_mobs as mobs;
use super::simpleblood_skin as skins;
use super::simpleblood_surface as surface;
use crate::game::{Game, Screen};

struct Random(LegacyRandom);

impl Rng for Random {
    fn float(&mut self) -> f32 {
        self.0.next_float()
    }
    fn double(&mut self) -> f64 {
        self.0.next_double()
    }
    fn int(&mut self, bound: i32) -> i32 {
        self.0.next_int_bound(bound).unwrap_or(0)
    }
}

/// What the mod keeps on a living entity (`BloodEntityAccess`).
#[derive(Default)]
struct Track {
    /// The tick it was first heard of.
    born: i64,
    health: Option<f32>,
    /// `lastHealth`
    last_health: Option<f32>,
    before_drop: Option<f32>,
    last_damage: Option<Instant>,
    source: Option<(Source, i64)>,
    crit: Option<i64>,
    context: Option<(HitContext, i64)>,
    /// `pendingDamage`, `pendingPrevious`, `pendingHealth`
    pending: Option<[f32; 3]>,
    /// A damage event whose health has not come.
    event: Option<i64>,
    /// `lastDropTick`: when its health last fell.
    last_drop: Option<i64>,
    /// `lastAbsorption`, when it last fell, and what it was at the event.
    absorption: Option<f32>,
    absorption_drop: Option<i64>,
    event_absorption: f32,
    /// `woundLocal`
    wound: Option<V3>,
    air: Option<i32>,
    /// `hurtDir`
    hurt_dir: f32,
    /// When `hurtTime` was last set to 10: any damage event does that, only the own tilt turns `hurtDir`.
    hurt_at: Option<i64>,
    held: Option<Held>,
    /// The items on its head, chest, legs and feet.
    worn: [Option<String>; 4],
    /// `hurtSeen`
    hurt_seen: bool,
    /// Where it was a tick ago, and is.
    steps: Option<[V3; 2]>,
}

/// A creeper about to blow: itself as last seen, where, how far it reaches and when it was heard.
struct Creeper {
    body: Body,
    centre: V3,
    radius: f32,
    heard: i64,
}

/// `Splatter`: its blood on the blocks, a little later.
struct Splatter {
    centre: V3,
    radius: f32,
    colour: i32,
    due: i64,
}

struct State {
    rng: Random,
    /// The mod's clock: client ticks that were not paused.
    now: i64,
    level: Option<String>,
    tracks: HashMap<i32, Track>,
    bursts: Vec<Burst>,
    blasts: Vec<Blast>,
    creepers: Vec<Creeper>,
    splatters: Vec<Splatter>,
    coughing: Coughing,
    /// `rememberLocalCharge`
    swing: Option<(i32, Instant, Swing)>,
    fog_count: u32,
    particles: Vec<Particle>,
    next: u64,
    lying: HashMap<u64, Lying>,
    budget: Budget,
    surfaces: Surfaces,
    prints: Footprints,
    mobs: Mobs,
    /// `Washing.POTIONS`: where each was, and how fast.
    potions: HashMap<i32, [V3; 2]>,
    /// Projectiles that just went, as the client last saw them, for `shot_that_hit`.
    shots: Vec<(Attacker, i64)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(state.get_or_insert_with(|| {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x5342, |d| d.as_nanos() as i64);
        State {
            rng: Random(LegacyRandom::new(seed)),
            now: 0,
            level: None,
            tracks: HashMap::new(),
            bursts: Vec::new(),
            blasts: Vec::new(),
            creepers: Vec::new(),
            splatters: Vec::new(),
            coughing: Coughing::default(),
            swing: None,
            fog_count: 0,
            particles: Vec::new(),
            next: 0,
            lying: HashMap::new(),
            budget: Budget::default(),
            surfaces: Surfaces::default(),
            prints: Footprints::default(),
            mobs: Mobs::default(),
            potions: HashMap::new(),
            shots: Vec::new(),
        }
    }))
}

pub(super) fn v(p: Vec3) -> V3 {
    v3(p.x, p.y, p.z)
}

pub(super) fn own(game: &Game<'_>) -> Option<i32> {
    game.remote.as_ref().map(|r| r.entity_id)
}

// ---- the level ----

pub(super) fn block_name<'a>(game: &'a Game<'_>, [x, y, z]: [i32; 3]) -> Option<&'a str> {
    let state = game.world.block(x, y, z);
    game.pack.assets.registry.state(state).map(|s| s.name.as_ref())
}

pub(super) fn fluid(game: &Game<'_>, [x, y, z]: [i32; 3]) -> Option<FluidState> {
    let info = game.pack.assets.registry.state(game.world.block(x, y, z))?;
    FluidState::from_block(info).ok().filter(|f| f.amount() > 0)
}

fn is_water(game: &Game<'_>, block: [i32; 3]) -> bool {
    block_name(game, block) == Some("minecraft:water")
}

fn wet(game: &Game<'_>, block: [i32; 3]) -> bool {
    fluid(game, block).is_some_and(|f| f.kind().same_family(FluidKind::Water))
}

pub(super) struct View<'a, 'g>(pub(super) &'a Game<'g>);

impl View<'_, '_> {
    /// `sways`, of the kinds of block a shader pack moves; a cross model has no box anyway.
    fn sways(&self, at: [i32; 3]) -> bool {
        use mod_simpleblood::surface::World;
        mod_simpleblood::surface::World::shaders(self) && config::get().surfaces.skip_swaying_blocks && self.info(self.state(at)).plant
    }
}

impl Level for View<'_, '_> {
    fn solids(&self, at: [i32; 3]) -> Vec<Box3> {
        let game = self.0;
        if self.air(at) || self.sways(at) {
            return Vec::new();
        }
        let shape = game.block_collision_shape(at);
        if shape.is_empty() {
            return Vec::new();
        }
        let base = at.map(f64::from);
        let top = game.outline_boxes(at).iter().map(|b| b[4]).reduce(f64::max).unwrap_or(f64::MAX);
        let world = |b: &Aabb| {
            let (min, max) = (b.min, b.max);
            [
                min.x + base[0],
                min.y + base[1],
                min.z + base[2],
                max.x + base[0],
                (max.y + base[1]).min(top),
                max.z + base[2],
            ]
        };
        shape.boxes().iter().map(world).filter(|b| b[1] < top).collect()
    }
    fn collide(&self, b: Box3, d: V3) -> V3 {
        let mut scene = SceneCollisions { world: &self.0.world, binding: self.0.collision, subject: None };
        let bounds = Aabb::new(Vec3::new(b[0], b[1], b[2]), Vec3::new(b[3], b[4], b[5]));
        scene.resolve(bounds, Vec3::new(d.x(), d.y(), d.z()), 0.0, false).map_or(d, v)
    }
    fn water(&self, block: [i32; 3]) -> bool {
        is_water(self.0, block)
    }
    fn in_water(&self, block: [i32; 3]) -> bool {
        wet(self.0, block)
    }
    fn shader_pack(&self) -> bool {
        mod_simpleblood::surface::World::shaders(self)
    }
    fn in_lava(&self, block: [i32; 3]) -> bool {
        fluid(self.0, block).is_some_and(|f| f.kind().same_family(FluidKind::Lava))
    }
    fn air(&self, [x, y, z]: [i32; 3]) -> bool {
        self.0.world.is_air(self.0.world.block(x, y, z))
    }
}

// ---- entities ----

/// Its feet, box and eye height; None when it is not a living entity here.
struct Shape {
    pos: V3,
    bounds: [[f64; 3]; 2],
    eye: f64,
}

fn shape(game: &Game<'_>, id: i32) -> Option<Shape> {
    if own(game) == Some(id) {
        let p = game.player.as_ref()?;
        let b = p.bounds();
        let bounds = [[b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z]];
        return Some(Shape { pos: v(p.position), bounds, eye: f64::from(p.dimensions.eye_height) });
    }
    if let Some(m) = game.mobs.iter().find(|m| m.id == id as u32) {
        let b = m.bounds();
        let bounds = [[b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z]];
        return Some(Shape { pos: v(m.position), bounds, eye: m.eye_height() });
    }
    let mut found = None;
    game.for_each_debug_hitbox(1.0, |other, _, parent, s| {
        if other as i32 == id && s.living && parent.is_none() {
            found = Some(Shape { pos: V3(s.position), bounds: s.bounds, eye: f64::from(s.eye) });
        }
    });
    found
}

fn max_health(game: &Game<'_>, id: i32) -> f32 {
    if let Some(m) = game.mobs.iter().find(|m| m.id == id as u32) {
        horizon_client::mobs::finalize::max_health(m)
    } else if let Some(p) = game.player.as_ref().filter(|_| own(game) == Some(id)) {
        p.attributes.computed_value_of("minecraft:max_health").map_or(20.0, |v| v as f32)
    } else if game.dragon.as_ref().is_some_and(|d| d.id as i32 == id) {
        200.0
    } else {
        20.0
    }
}

/// `Entity.isInWater`: water reaches into its box.
fn in_water(game: &Game<'_>, bounds: [[f64; 3]; 2]) -> bool {
    let low = bounds[0].map(|c| (c + 0.001).floor() as i32);
    let high = bounds[1].map(|c| (c - 0.001).floor() as i32);
    (low[0]..=high[0]).any(|x| {
        (low[1]..=high[1]).any(|y| {
            (low[2]..=high[2]).any(|z| {
                fluid(game, [x, y, z]).is_some_and(|f| {
                    f.kind().same_family(FluidKind::Water)
                        && (wet(game, [x, y + 1, z]) || f64::from(y) + f64::from(f.own_height()) > bounds[0][1])
                })
            })
        })
    })
}

fn body(game: &Game<'_>, state: &State, id: i32) -> Option<Body> {
    let shape = shape(game, id)?;
    let me = own(game) == Some(id);
    let kind_id = if me {
        "minecraft:player".to_owned()
    } else {
        game.remote.as_ref()?.tracked_entity(id)?.0.to_owned()
    };
    let track = state.tracks.get(&id);
    let max_health = max_health(game, id);
    let mob = game.mobs.iter().find(|m| m.id == id as u32);
    let own_health = game.player.as_ref().filter(|_| me).map(|p| p.health.health());
    let (y_rot, y_body_rot) = match mob {
        Some(m) => (m.yaw, m.body_yaw),
        None => (game.yaw, game.yaw),
    };
    Some(Body {
        id,
        who: match kind_id.as_str() {
            "minecraft:player" if me => Who::Me,
            "minecraft:player" => Who::OtherPlayer,
            _ => Who::Mob,
        },
        kind_id,
        pos: shape.pos,
        moved: track.and_then(|t| t.steps).map_or_else(V3::default, |[before, now]| now - before),
        width: shape.bounds[1][0] - shape.bounds[0][0],
        height: shape.bounds[1][1] - shape.bounds[0][1],
        health: track.and_then(|t| t.health).or(own_health).unwrap_or(max_health),
        max_health,
        in_water: in_water(game, shape.bounds),
        hurt_time: track.and_then(|t| t.hurt_at).map_or(0, |at| (10 - (state.now - at)).clamp(0, 10) as i32),
        hurt_dir: track.map_or(0.0, |t| t.hurt_dir),
        y_rot,
        y_body_rot,
        skin: Some(id)
            .filter(|_| !me && mob.is_some_and(|m| m.skin.is_some()) && config::get().player.colour_from_skins)
            .and_then(|id| skins::carried_by(game, id)),
    })
}

/// What the blood on a body asks of it; None once it left the level.
fn seen(game: &Game<'_>, tracks: &HashMap<i32, Track>, id: i32) -> Option<Seen> {
    use mod_simpleblood::surface::World;
    let shape = shape(game, id)?;
    let mob = game.mobs.iter().find(|m| m.id == id as u32);
    let me = game.player.as_ref().filter(|_| own(game) == Some(id));
    let health = me.map(|p| p.health.health()).or_else(|| tracks.get(&id).and_then(|t| t.health));
    let death_time = mob.or(game.player_model.as_ref().filter(|_| me.is_some())).map_or(0, |m| m.death_time);
    let [low, high] = shape.bounds;
    let in_water = in_water(game, shape.bounds);
    let eye = shape.pos + v3(0.0, shape.eye, 0.0);
    let feet = shape.pos.block();
    let view = View(game);
    let top = v3(shape.pos.x(), high[1], shape.pos.z()).block();
    Some(Seen {
        pos: shape.pos,
        height: high[1] - low[1],
        on_ground: me.map(|p| p.ground.on_ground).or(mob.map(|m| m.on_ground)).unwrap_or(true),
        death_time,
        dead: death_time > 0 || health.is_some_and(|h| h <= 0.0),
        under_water: in_water && wet(game, eye.block()),
        in_water,
        in_cauldron: block_name(game, feet) == Some("minecraft:water_cauldron"),
        in_rain: view.raining_at(feet) || view.raining_at(top),
    })
}

/// Whether the game mode lets this player bleed; only the own one's is known.
fn untouchable(game: &Game<'_>, body: &Body) -> bool {
    use horizon_client::command::args::GameMode;
    body.who == Who::Me && matches!(game.mode, GameMode::Creative | GameMode::Spectator)
}

/// `SimpleBlood.isEnvironmentalNoBleed`
fn environmental(game: &Game<'_>, state: &State, body: &Body) -> bool {
    if body.api().is_some_and(|s| s.bleed_when_asphyxiating == Some(true)) {
        return false;
    }
    let mob = game.mobs.iter().find(|m| m.id == body.id as u32);
    // an axolotl has 6000, a dolphin 4800
    let most = mob.map_or(300, |m| m.max_air_supply());
    let air = state.tracks.get(&body.id).and_then(|t| t.air).unwrap_or(most);
    if mob.is_some_and(|m| m.kind.flags.breathes_water) && !body.in_water && air < most || air <= 0 {
        return true;
    }
    let eye = shape(game, body.id).map_or(0.0, |s| s.eye);
    let [x, y, z] = (body.pos + v3(0.0, eye, 0.0)).block();
    game.block_state_is_suffocating(game.world.block(x, y, z)) == Some(true)
}

fn held(game: &Game<'_>, stack: &ItemStack) -> Held {
    let items = game.items();
    let view = horizon_client::item_render::stack_view_shared(stack);
    let parts = game.pack.item_renderer.models.components_view(&view);
    let pierces = ["minecraft:kinetic_weapon", "minecraft:piercing_weapon"].iter().any(|c| parts.contains_key(c));
    let weapon =
        weapon_kind(&stack.item, |tag| items.item_in_tag(tag, &stack.item), pierces, stack.max_stack_size(items) as i32);
    Held { id: stack.item.to_string(), weapon }
}

fn attacker(game: &Game<'_>, state: &State, id: i32) -> Option<Attacker> {
    let me = own(game) == Some(id);
    if let Some(s) = shape(game, id) {
        let mob = game.mobs.iter().find(|m| m.id == id as u32);
        let player = game.player.as_ref().filter(|_| me);
        let living = Living {
            eye_y: s.pos.y() + s.eye,
            on_ground: player.map(|p| p.ground.on_ground).or(mob.map(|m| m.on_ground)).unwrap_or(true),
            fall_flying: player.is_some_and(|p| p.fall_flying),
            held: if me {
                game.held().map(|stack| held(game, stack))
            } else {
                state.tracks.get(&id).and_then(|t| t.held.clone())
            },
        };
        return Some(Attacker { id, pos: s.pos, me, living: Some(living), flight: None });
    }
    let (_, at) = game.remote.as_ref()?.tracked_entity(id)?;
    let shot = game.creatures.projectiles.iter().find(|p| p.id == id as u32).map(|p| v(p.velocity));
    let flight = shot.or_else(|| game.tridents.iter().find(|t| t.id == id as u32).map(|t| v(t.velocity)));
    Some(Attacker { id, pos: V3(at), me, living: None, flight })
}

// ---- hits ----

fn in_damage_tag(game: &Game<'_>, kind: &str, tag: &str) -> bool {
    game.items().damage_type_in_tag(kind, tag).unwrap_or(false)
}

fn draws_blood(game: &Game<'_>, body: &Body, source: &Source) -> bool {
    bleeds_from(body, source, |tag| in_damage_tag(game, &source.kind, tag))
}

fn age(state: &State, id: i32) -> i64 {
    state.tracks.get(&id).map_or(0, |t| state.now - t.born)
}

/// Packets, before the game applies them.
pub(crate) fn packet(game: &Game<'_>, packet: &Clientbound) {
    if game.remote.is_none() {
        return;
    }
    with(|s| {
        let now = s.now;
        match packet {
            Clientbound::AddEntity(p) => {
                s.tracks.insert(p.id, Track { born: now, ..Track::default() });
            }
            Clientbound::RemoveEntities(p) => {
                s.shots.retain(|(_, at)| now - at <= 2);
                for id in &p.ids {
                    if let Some(shot) = attacker(game, s, *id).filter(|a| a.flight.is_some()) {
                        s.shots.push((shot, now));
                    }
                    s.tracks.remove(id);
                }
            }
            Clientbound::SetEquipment(p) => {
                for (_, stack) in p.slots.iter().filter(|(slot, _)| *slot == 0) {
                    let stack = game.to_stack(stack);
                    s.tracks.entry(p.id).or_default().held = stack.map(|stack| held(game, &stack));
                }
                for (slot, stack) in p.slots.iter().filter(|(slot, _)| (2..=5).contains(slot)) {
                    let item = game.to_stack(stack).map(|stack| stack.item.to_string());
                    s.tracks.entry(p.id).or_default().worn[5 - *slot as usize] = item;
                }
            }
            Clientbound::SetEntityData(p) => {
                for (index, _, value) in &p.values {
                    match (*index, value) {
                        (1, Value::Int(air)) => s.tracks.entry(p.id).or_default().air = Some(*air),
                        (9, Value::Float(health)) => health_is(game, s, p.id, *health),
                        (17, Value::Float(absorption)) if is_player(game, p.id) => {
                            let track = s.tracks.entry(p.id).or_default();
                            if track.absorption.replace(*absorption).is_some_and(|before| *absorption < before) {
                                track.absorption_drop = Some(now);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Clientbound::SetHealth(p) => {
                if let Some(id) = own(game) {
                    let before = s.tracks.get(&id).and_then(|t| t.last_health);
                    health_is(game, s, id, p.health);
                    // `LocalPlayer.hurtTo`
                    if before.is_some_and(|b| p.health < b) {
                        s.tracks.entry(id).or_default().hurt_at = Some(now);
                    }
                }
            }
            // `handleEntityEvent(3)`: anyone but a player loses all health and dies.
            Clientbound::EntityEvent(p) if p.event == 3 => {
                if body(game, s, p.id).is_some_and(|b| !b.is_player()) {
                    health_is(game, s, p.id, 0.0);
                    died(game, s, p.id);
                }
            }
            Clientbound::DamageEvent(p) => {
                let Some(remote) = game.remote.as_ref() else { return };
                let kind = remote.registries.name("minecraft:damage_type", p.source_type);
                let kind = kind.map_or_else(String::new, |k| k.to_string());
                let is_explosion = in_damage_tag(game, &kind, "minecraft:is_explosion");
                let is_projectile = in_damage_tag(game, &kind, "minecraft:is_projectile");
                let shot = if p.direct.is_none() && is_projectile && !is_explosion {
                    shot_that_hit(game, s, p.id)
                } else {
                    None
                };
                let direct = p.direct.or(p.cause);
                let source = Source {
                    is_explosion,
                    is_projectile,
                    kind,
                    position: p.position.map(V3),
                    direct: shot.or_else(|| direct.and_then(|id| attacker(game, s, id))),
                    attacker: p.cause.and_then(|id| attacker(game, s, id)),
                };
                let track = s.tracks.entry(p.id).or_default();
                track.source = Some((source, now));
                if track.pending.is_some() {
                    flush(game, s, p.id);
                } else if !track.last_drop.is_some_and(|at| now - at <= HEALTH_WAIT_TICKS) {
                    track.event = Some(now);
                    track.event_absorption = track.absorption.unwrap_or(0.0);
                }
                s.tracks.entry(p.id).or_default().hurt_at = Some(now);
            }
            Clientbound::HurtAnimation(p) => {
                let track = s.tracks.entry(p.id).or_default();
                (track.hurt_dir, track.hurt_at) = (p.yaw, Some(now));
            }
            // The two critical-hit animations.
            Clientbound::Animate(p) if matches!(p.action, 1 | 2) => {
                s.tracks.entry(p.id).or_default().crit = Some(now);
            }
            Clientbound::Explode(p) => {
                s.blasts.push(Blast { centre: V3(p.center), radius: p.radius.max(0.5), tick: now });
                creeper_heard(game, s, V3(p.center), p.radius);
            }
            _ => {}
        }
    });
}

/// Horizon's own server leaves the projectile out of its damage event and takes
/// it away just before, where the Java server names it: the one whose way led
/// into this body, at the point where it met it.
fn shot_that_hit(game: &Game<'_>, s: &State, id: i32) -> Option<Attacker> {
    let body = body(game, s, id)?;
    let ids = game.creatures.projectiles.iter().map(|p| p.id).chain(game.tridents.iter().map(|t| t.id));
    let live = ids.filter_map(|id| attacker(game, s, id as i32));
    let gone = s.shots.iter().filter(|(_, at)| s.now - at <= 2).map(|(shot, _)| shot.clone());
    let half = body.width * 0.5 + 0.3;
    let min = body.pos - v3(half, 0.3, half);
    let max = body.pos + v3(half, body.height + 0.3, half);
    live.chain(gone)
        .filter_map(|shot| {
            let flight = shot.flight.filter(|f| f.length_sqr() > 1e-6)?;
            let (mut from, mut to) = (-1.0f64, 2.0f64);
            for ([p, f], [lo, hi]) in [
                ([shot.pos.x(), flight.x()], [min.x(), max.x()]),
                ([shot.pos.y(), flight.y()], [min.y(), max.y()]),
                ([shot.pos.z(), flight.z()], [min.z(), max.z()]),
            ] {
                if f.abs() < 1e-9 {
                    if p < lo || p > hi {
                        return None;
                    }
                    continue;
                }
                let (a, b) = ((lo - p) / f, (hi - p) / f);
                from = from.max(a.min(b));
                to = to.min(a.max(b));
            }
            (from <= to).then(|| (from.abs(), Attacker { pos: shot.pos + flight * from, ..shot }))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, shot)| shot)
}

/// `HEALTH_WAIT_TICKS`
const HEALTH_WAIT_TICKS: i64 = 3;

fn is_player(game: &Game<'_>, id: i32) -> bool {
    own(game) == Some(id)
        || game.remote.as_ref().and_then(|r| r.tracked_entity(id)).is_some_and(|(kind, _)| kind == "minecraft:player")
}

/// `takenWhole`: the hit cost no health, as absorption or resistance took it.
fn taken_whole(game: &Game<'_>, track: &Track, id: i32, event: i64) -> bool {
    let has = |effect: &str| match game.mobs.iter().find(|m| m.id == id as u32) {
        Some(m) => m.has_effect(&format!("minecraft:{effect}")),
        None => own(game) == Some(id) && game.potions.effects.list.iter().any(|e| e.id == effect),
    };
    track.absorption_drop.is_some_and(|at| at >= event - 1)
        || track.event_absorption > 0.0
        || track.absorption.is_some_and(|a| a > 0.0)
        || has("resistance")
        || has("absorption")
}

/// `onHealthChanged`
fn health_is(game: &Game<'_>, s: &mut State, id: i32, health: f32) {
    if game.is_paused() {
        return;
    }
    let now = s.now;
    let track = s.tracks.entry(id).or_default();
    track.health = Some(health);
    let Some(previous) = track.last_health.replace(health).filter(|p| health < *p) else { return };
    let damage = previous - health;
    track.before_drop = Some(previous);
    track.event = None;
    track.last_drop = Some(now);
    let fresh = track.source.as_ref().is_some_and(|(_, at)| now - at <= 2);
    if age(s, id) < 10 || health >= max_health(game, id) {
        return;
    }
    s.tracks.entry(id).or_default().hurt_seen = true;
    if !fresh {
        let track = s.tracks.entry(id).or_default();
        match &mut track.pending {
            Some([sum, _, last]) => {
                *sum += damage;
                *last = health;
            }
            None => track.pending = Some([damage, previous, health]),
        }
        return;
    }
    hit(game, s, id, damage, previous, health);
}

fn flush(game: &Game<'_>, s: &mut State, id: i32) {
    if let Some([damage, previous, health]) = s.tracks.get_mut(&id).and_then(|t| t.pending.take()) {
        hit(game, s, id, damage, previous, health);
    }
}

fn context(s: &State, body: &Body, damage: f32, source: Option<&Source>, before: f32) -> HitContext {
    let crit = s.tracks.get(&body.id).and_then(|t| t.crit).is_some_and(|at| s.now - at <= 3);
    let swing = s.swing.as_ref().filter(|(id, at, _)| *id == body.id && at.elapsed().as_millis() <= 400);
    let blast = nearest_blast(&s.blasts, s.now, body.middle());
    HitContext::of(body, damage, source, crit, before, swing.map(|w| w.2.clone()), blast)
}

/// `LivingEntityMixin.hit`
fn hit(game: &Game<'_>, s: &mut State, id: i32, damage: f32, previous: f32, health: f32) {
    let Some(body) = body(game, s, id) else { return };
    let source = s.tracks.get(&id).and_then(|t| t.source.clone()).filter(|(_, at)| s.now - at <= 10);
    match &source {
        Some((source, at)) if s.now - at <= 2 => {
            if !draws_blood(game, &body, source) {
                return;
            }
        }
        _ if environmental(game, s, &body) => return,
        _ => {}
    }
    let config = config::get();
    let fresh = source.as_ref().filter(|(_, at)| s.now - at <= 2);
    if let Some(thorn) = fresh.and_then(|(source, _)| Thorn::of(&source.kind))
        && body.bleeds()
        && body.kind() == BloodKind::Liquid
        && let Some(shape) = shape(game, id)
    {
        let bounds = Bounds { min: shape.bounds[0], max: shape.bounds[1] };
        let colour = body.colour(&mut s.rng).cut();
        s.surfaces.stain_thorn(&View(game), thorn, body.pos, bounds, colour, damage, config.surface_amount());
    }
    let died = health <= 0.0 && previous > 0.0;
    let (now, player) = (s.now, body.is_player());
    let track = s.tracks.entry(id).or_default();
    let since = track.last_damage.map_or(u128::MAX, |at| at.elapsed().as_millis());
    if !died && since < config.hit_burst.damage_cooldown.max(0) as u128 {
        return;
    }
    track.last_damage = Some(Instant::now());
    if !config.general.mod_enabled
        || !config.particles.hit_burst
        || !player_may_bleed(&body, untouchable(game, &body))
        || !body.bleeds()
    {
        return;
    }
    let ctx = context(s, &body, damage, source.as_ref().map(|(source, _)| source), previous);
    let track = s.tracks.entry(id).or_default();
    track.context = Some((ctx.clone(), now));
    track.wound = ctx.wound.map(|w| (w - body.pos).y_rot(body.y_body_rot.to_radians()));
    s.mobs.anchors.mark(id, ctx.wound);
    if !died {
        s.mobs.bullets.hit(&mut s.mobs.anchors, &body, &ctx, now);
    }
    let worn = match own(game) == Some(id) {
        true => std::array::from_fn(|i| game.armor[i].as_ref().map(|stack| stack.item.to_string())),
        false => s.tracks.get(&id).map(|t| t.worn.clone()).unwrap_or_default(),
    };
    let by = source.as_ref().map(|(source, _)| source);
    let through =
        emit(game, s, &body, |e, body| e.armour_hit(body, &ctx, by, &worn, &|at| wet(game, at.block())));
    let burst = Burst::new(&body, ctx.clone(), through, &mut s.rng);
    s.bursts.push(burst);
    if !died && through >= 1.0 {
        emit(game, s, &body, |e, body| e.giblets(body, Some(&ctx), false, &|| mobs::texture_colour(game, id)));
    }
    if !(died && player) {
        s.mobs.splat(&body, Some(&ctx), false);
    } else if config.particles.death_burst {
        dies(game, s, &body, &ctx);
    }
}

/// `onDied`: the cause a client gives itself is `generic`.
fn died(game: &Game<'_>, s: &mut State, id: i32) {
    if game.is_paused() {
        return;
    }
    flush(game, s, id);
    let Some(body) = body(game, s, id) else { return };
    let track = s.tracks.entry(id).or_default();
    let recent = track.source.clone().filter(|(_, at)| s.now - at <= 2).map(|(source, _)| source);
    let fresh = recent.is_some();
    let cause = recent.unwrap_or_else(|| Source { kind: "minecraft:generic".into(), ..Source::default() });
    let before = track.before_drop;
    let last = track.context.clone().filter(|(_, at)| s.now - at <= 2);
    if !draws_blood(game, &body, &cause) || !fresh && environmental(game, s, &body) {
        return;
    }
    let config = config::get();
    if !config.general.mod_enabled || !config.particles.death_burst || !body.bleeds() {
        return;
    }
    let ctx = last.map(|(ctx, _)| ctx).unwrap_or_else(|| {
        let before = before.unwrap_or(body.max_health);
        context(s, &body, before.max(1.0), Some(&cause), before)
    });
    dies(game, s, &body, &ctx);
}

/// `spawnBloodOnDeath`
fn dies(game: &Game<'_>, s: &mut State, body: &Body, ctx: &HitContext) {
    emit(game, s, body, |e, body| e.death(body, Some(ctx)));
    emit(game, s, body, |e, body| e.giblets(body, Some(ctx), true, &|| mobs::texture_colour(game, body.id)));
    s.mobs.splat(body, Some(ctx), true);
    s.mobs.corpse(body);
}

/// `CreeperBlast.heard`
fn creeper_heard(game: &Game<'_>, s: &mut State, centre: V3, radius: f32) {
    use horizon_client::mobs::Species;
    if radius < 1.5 || s.creepers.len() >= 8 {
        return;
    }
    let near = |m: &&horizon_client::mobs::Mob| {
        let b = m.bounds();
        let beside = [(b.min.x, b.max.x), (b.min.y, b.max.y), (b.min.z, b.max.z)];
        let swelling = m.swell as f32 / (m.max_swell - 2) as f32;
        m.species() == Species::Creeper
            && !m.removed
            && m.death_time == 0
            && (m.extra.flag || swelling >= 0.5)
            && (0..3).all(|i| beside[i].0 < centre.0[i] + 1.5 && beside[i].1 > centre.0[i] - 1.5)
    };
    let far = |m: &horizon_client::mobs::Mob| v(m.position).distance_sqr(centre);
    let best = game.mobs.iter().filter(near).min_by(|a, b| far(a).total_cmp(&far(b)));
    let Some(body) = best.and_then(|m| body(game, s, m.id as i32)) else { return };
    if !s.creepers.iter().any(|c| c.body.id == body.id) {
        s.creepers.push(Creeper { body, centre, radius, heard: s.now });
    }
}

/// `CreeperBlast.tick`: only a creeper that is gone did blow up.
fn creepers(game: &Game<'_>, s: &mut State) {
    let now = s.now;
    for mut c in std::mem::take(&mut s.creepers) {
        let id = c.body.id;
        if let Some(body) = body(game, s, id) {
            c.body = body;
            if (0..=3).contains(&(now - c.heard)) {
                s.creepers.push(c);
            }
            continue;
        }
        let texture = || {
            let image = surface::picture(game, "entity/creeper/creeper")?;
            mobs::middle_colour(&image.rgba)
        };
        let colour = emit(game, s, &c.body, |e, body| e.creeper(body, c.centre, c.radius, &texture));
        if let Some(colour) = colour.filter(|_| s.splatters.len() < 16) {
            s.splatters.push(Splatter { centre: c.centre, radius: c.radius, colour, due: now + 3 });
        }
    }
    let (due, later) = std::mem::take(&mut s.splatters).into_iter().partition(|p| now >= p.due);
    s.splatters = later;
    let due: Vec<Splatter> = due;
    for p in due {
        gore::splatter(&mut s.surfaces, &View(game), &mut s.rng, p.centre, p.radius, p.colour);
    }
}

/// `Coughing.tick`
fn coughing(game: &Game<'_>, s: &mut State) {
    if !Coughing::wanted() {
        s.coughing.clear();
        return;
    }
    let others = config::get().cough.other_players;
    let mut ids: Vec<i32> = own(game).into_iter().collect();
    if others {
        ids.extend(game.mobs.iter().filter(|m| m.skin.is_some()).map(|m| m.id as i32).filter(|id| {
            is_player(game, *id) && s.tracks.get(id).is_some_and(|t| t.hurt_seen)
        }));
    }
    let players: Vec<gore::Player> = ids
        .into_iter()
        .filter_map(|id| {
            let body = body(game, s, id)?;
            let mob = game.mobs.iter().find(|m| m.id == id as u32);
            let hidden = match mob {
                Some(m) => m.is_invisible(),
                None => game.potions.effects.list.iter().any(|e| e.id == "invisibility"),
            };
            let look = match mob {
                None => game.aim().map_or(v3(0.0, 0.0, 1.0), |(_, look)| V3(look)),
                Some(m) => {
                    let (yaw, pitch) = (f64::from(m.head_yaw).to_radians(), f64::from(m.head_pitch).to_radians());
                    v3(-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos())
                }
            };
            Some(gore::Player {
                able: body.health > 0.0
                    && !hidden
                    && !untouchable(game, &body)
                    && !environmental(game, s, &body)
                    && body.kind() != BloodKind::Powder,
                eye: body.pos + v3(0.0, shape(game, id)?.eye, 0.0),
                look,
                body,
            })
        })
        .collect();
    let mut coughs = std::mem::take(&mut s.coughing);
    let (_, sounds) = make(game, s, |e| coughs.tick(&players, e));
    s.coughing = coughs;
    for sound in sounds {
        if let Sound::Cough(at) = sound
            && near(game, at)
        {
            let plays = sound::cough(&mut s.rng);
            play(game, at, plays);
        }
    }
}

/// `PlayerMixin.rememberCharge`
pub(crate) fn attack(game: &Game<'_>, id: i32, distance: f64) {
    let charge = game.hand_strength.scale(0.5, game.main_hand_attack_speed());
    let point = game.aim().map(|(eye, look)| V3(eye) + V3(look) * distance);
    let smash = game.player.as_ref().is_some_and(|p| p.fall_distance > 1.5 && !p.fall_flying)
        && game.held().is_some_and(|stack| &*stack.item == "minecraft:mace");
    with(|s| s.swing = Some((id, Instant::now(), Swing { charge, point, smash })));
}

// ---- blood ----

/// Runs a spawner and makes its particles; its sounds are left.
fn make<R>(game: &Game<'_>, s: &mut State, f: impl FnOnce(&mut Emitter<'_>) -> R) -> (R, Vec<Sound>) {
    let water = |block: [i32; 3]| is_water(game, block);
    let mut emitter = Emitter::new(&mut s.rng, &water, s.particles.len(), &mut s.fog_count);
    let result = f(&mut emitter);
    let (spawns, sounds) = (std::mem::take(&mut emitter.out), std::mem::take(&mut emitter.sounds));
    let stains = std::mem::take(&mut emitter.stains);
    drop(emitter);
    let world = View(game);
    for row in stains {
        for stain in row {
            let (from, to) = (stain.at.plus(0.0, 0.3, 0.0), stain.at.plus(0.0, -1.2, 0.0));
            let Some(hit) = s.surfaces.shapes.trace(&world, from, to) else { break };
            s.surfaces.deposit(&world, &hit, stain.colour, stain.pixels, stain.travel, false);
        }
    }
    for spawn in &spawns {
        spawn_one(game, s, spawn);
    }
    (result, sounds)
}

/// Runs a spawner on a body, then makes its particles and sounds.
fn emit<R>(game: &Game<'_>, s: &mut State, body: &Body, f: impl FnOnce(&mut Emitter<'_>, &Body) -> R) -> R {
    let (result, sounds) = make(game, s, |e| f(e, body));
    let api = body.api();
    let custom = api.as_ref().and_then(|s| s.blood_sound);
    let silent = api.is_some_and(|s| s.sound_enabled == Some(false));
    for sound in sounds {
        if silent && matches!(sound, Sound::Hit { .. } | Sound::WoundDrip(_)) {
            continue;
        }
        let (at, plays) = match sound {
            Sound::Hit { volume, death } => {
                (body.middle(), sound::hit(body.kind(), custom, volume, death, body.in_water, &mut s.rng))
            }
            Sound::Splat(size) => (body.pos, near(game, body.pos).then(|| sound::splat(size, &mut s.rng)).unwrap_or_default()),
            Sound::SplatAt(at, size) => {
                (at, near(game, at).then(|| sound::splat(size, &mut s.rng)).unwrap_or_default())
            }
            Sound::Clank { at, projectile, dull } => {
                (at, near(game, at).then(|| sound::clank(projectile, dull, &mut s.rng)).unwrap_or_default())
            }
            Sound::Cough(at) => (at, sound::cough(&mut s.rng)),
            Sound::WoundDrip(at) => (at, sound::wound_drip(custom, &mut s.rng)),
        };
        play(game, at, plays);
    }
    result
}

fn spawn_one(game: &Game<'_>, s: &mut State, spawn: &Spawn) {
    s.next += 1;
    let mut spawn = *spawn;
    spawn.state.clears = s.surfaces.clears;
    let particle = Particle::new(s.next, &spawn, s.now, &View(game), &mut s.rng);
    let drowned = particle.drowned;
    s.particles.push(particle);
    if let Some(vel) = drowned {
        // `mergedFog`: one cloud for four
        let merge = s.fog_count.is_multiple_of(4);
        s.fog_count = s.fog_count.wrapping_add(1);
        if merge {
            spawn_one(game, s, &Spawn { what: Kind::Fog, pos: spawn.pos, vel, state: spawn.state, fog_scale: 1.8 });
        }
    }
}

fn near(game: &Game<'_>, at: V3) -> bool {
    game.player.as_ref().is_some_and(|p| (v(p.position) - at).length_sqr() <= HEAR_RANGE * HEAR_RANGE)
}

fn play(game: &Game<'_>, at: V3, plays: Vec<Play>) {
    for (name, volume, pitch) in plays {
        let mut sound = SoundPlay::at(name, SoundSource::Players, at.0);
        sound.volume = volume;
        sound.pitch = pitch;
        game.play_local_sound(&sound, 0);
    }
}

fn write_log(level: u8, line: &str) {
    match level {
        1 => log::error!("{line}"),
        2 => log::warn!("{line}"),
        _ => log::info!("{line}"),
    }
}

/// `SimpleBloodClient.clientTick`, and the particles' own tick.
pub(crate) fn tick(game: &mut Game<'_>) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        mod_simpleblood::connect_log(write_log);
        let _ = mod_simpleblood::STOPPING.set(|| with(|s| surface::stopping(&mut s.surfaces)));
        let _ = gui::ANY_BLOOD_SAVED.set(|| with(|s| s.surfaces.any_blood_saved()));
    });
    skins::tick(game);
    surface::show_blocks(game);
    if gui::scene::wanted() {
        skins::show_own(game);
    }
    for ask in gui::take_asks() {
        answer(game, ask);
    }
    let effects = api::take_effects();
    if !effects.is_empty() {
        with(|s| effects.into_iter().for_each(|effect| on_demand(game, s, effect)));
    }
    let world = game.integrated.as_ref().map(|server| server.save_folder.as_str());
    let Some(level) = game.remote.as_ref().map(|r| format!("{:?} {world:?} {}", r.level_key, r.session.address)) else {
        with(|s| {
            s.level = None;
            unload(s);
        });
        return;
    };
    let mut smoke = Vec::new();
    with(|s| {
        let game_ref: &Game<'_> = game;
        if s.level.as_ref() != Some(&level) {
            s.level = Some(level);
            unload(s);
            s.bursts.clear();
            s.blasts.clear();
            s.creepers.clear();
            s.splatters.clear();
            s.coughing.clear();
            s.particles.clear();
            s.lying.clear();
            s.prints.clear();
            s.potions.clear();
            s.tracks.retain(|id, _| own(game_ref) == Some(*id));
            for track in s.tracks.values_mut() {
                (track.pending, track.event) = (None, None);
            }
            sync_mobs(game_ref);
        }
        smoke = tick_level(game_ref, s);
        let (bodies, tracks) = (&mut s.mobs, &s.tracks);
        let mut falling = Vec::new();
        let more = bodies.has_coats();
        let left = surface::tick(game, &mut s.surfaces, s.particles.len(), more, &mut |game, surfaces, still| {
            falling = bodies.tick(surfaces, &View(game), still, &|id| seen(game, tracks, id));
        });
        for spawn in left.spawns {
            spawn_one(game, s, &spawn);
        }
        for (id, at, colour) in falling {
            let carry = body(game, s, id).map(|b| b.moved).filter(|m| m.length_sqr() <= 1.5 * 1.5);
            if s.particles.len() < config::get().particle_budget() as usize {
                spawn_one(game, s, &dripped(at, colour, carry));
            }
        }
        play_cues(game, s, left.cues);
        smoke.extend(left.smoke);
        washing(game, s);
        if !game.is_paused() && game.clock.runs_normally() {
            footprints(game, s);
        }
    });
    if let Some(kind) = ParticleType::from_name("smoke") {
        let options = ParticleOptions::simple(kind);
        for (at, speed) in smoke {
            game.particles.add(&options, at.0, speed.0);
        }
    }
}

/// `unloadAll`: the blood on blocks into the files, that on bodies away.
fn unload(s: &mut State) {
    surface::drop_all(&mut s.surfaces);
    s.mobs.clear(&mut s.surfaces.atlas);
}

// ---- the settings and `/simpleblood` ----

/// The screen the settings were opened from.
static PARENT: Mutex<Option<Screen>> = Mutex::new(None);

pub(crate) fn open_config(game: &mut Game<'_>) {
    let mut modded: Vec<String> =
        game.res.mob_types().keys().filter(|id| id.contains(':') && !id.starts_with("minecraft:")).cloned().collect();
    modded.sort();
    *gui::MODDED_MOBS.write().unwrap_or_else(|e| e.into_inner()) = modded;
    let parent = game.screen;
    game.native_mod_screen = Some(mod_simpleblood::ID.to_owned());
    game.native_replaced_screen = None;
    game.set_screen(Screen::Mod);
    if game.screen == Screen::Mod {
        *PARENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(parent);
    } else {
        game.native_mod_screen = None;
    }
}

fn answer(game: &mut Game<'_>, ask: Ask) {
    match ask {
        Ask::Open => open_config(game),
        Ask::Close => {
            if let Some(parent) = PARENT.lock().unwrap_or_else(|e| e.into_inner()).take()
                && game.screen == Screen::Mod
            {
                game.native_mod_screen = None;
                game.set_screen(parent);
            }
        }
        Ask::Unload => with(unload),
        Ask::Clear => with(|s| {
            s.surfaces.clear(&View(game));
            s.mobs.clear(&mut s.surfaces.atlas);
        }),
        Ask::OtherSizes { resize } => with(|s| s.surfaces.saved.set_resizes(resize)),
        Ask::Drip | Ask::Spray => with(|s| test_effect(game, s, ask == Ask::Spray)),
        Ask::Skin { colour, upload } => skins::put(game, colour, upload),
        Ask::ClearLooking => {
            let (key, args) = clear_looking(game);
            gui::reply(key, args);
        }
        Ask::ClearAround(radius) => {
            let (faces, bodies) = game.player.as_ref().map_or((0, 0), |p| {
                let at = v(p.position);
                with(|s| {
                    let faces = s.surfaces.clear_around(at, radius);
                    let tracks = &s.tracks;
                    let gone = |id| seen(game, tracks, id);
                    (faces, s.mobs.clear_around(at, radius, &mut s.surfaces.atlas, &gone))
                })
            });
            if faces + bodies == 0 {
                gui::reply("simpleblood.command.cleared.nothing", Vec::new());
            } else {
                let args = vec![faces.to_string(), bodies.to_string(), format!("{radius:.0}")];
                gui::reply("simpleblood.command.cleared.around", args);
            }
        }
    }
}

/// `SimpleBloodAPI`'s effects on demand.
fn on_demand(game: &Game<'_>, s: &mut State, effect: api::Effect) {
    use api::Effect;
    let enabled = config::get().general.mod_enabled;
    match effect {
        Effect::Hit { entity, damage } => {
            let Some(body) = body(game, s, entity).filter(|b| enabled && damage > 0.0 && b.health > 0.0 && b.bleeds())
            else {
                return;
            };
            let ctx = context(s, &body, damage, None, body.health);
            s.bursts.push(Burst::new(&body, ctx, 1.0, &mut s.rng));
        }
        Effect::Death { entity } => {
            if let Some(body) = body(game, s, entity).filter(|b| enabled && b.bleeds()) {
                emit(game, s, &body, |e, body| e.death(body, None));
            }
        }
        Effect::Paint { from, to, rgb, pixels } => {
            if let Some(hit) = s.surfaces.shapes.trace(&View(game), from, to) {
                s.surfaces.deposit(&View(game), &hit, rgb, pixels, Some(to - from), false);
            }
        }
        Effect::Sparks { at, towards } => {
            if let Some(me) = own(game).and_then(|id| body(game, s, id)).filter(|_| enabled) {
                emit(game, s, &me, |e, _| e.strike(at, towards, wet(game, at.block())));
            }
        }
        Effect::StainBody { entity, at, direction, rgb } => {
            if let Some(body) = body(game, s, entity) {
                let drop = Landed { id: entity, at, dir: direction, colour: rgb, size: 1.2, carried: 0 };
                s.mobs.landed(&body, &drop);
            }
        }
        Effect::Pool { entity } => {
            if let Some(body) = body(game, s, entity) {
                s.mobs.pool_now(&body, &mut s.surfaces, &View(game));
            }
        }
        Effect::Clear => s.surfaces.clear(&View(game)),
        Effect::Explosion { centre, radius } => {
            if enabled {
                s.blasts.push(Blast { centre, radius, tick: s.now });
                creeper_heard(game, s, centre, radius);
            }
        }
    }
}

/// `LocalPlayer.pick`: the block along the view.
fn picked(game: &Game<'_>, reach: f64) -> Option<([i32; 3], [i32; 3], [f64; 3])> {
    let (eye, look) = game.aim()?;
    game.clip_ray(eye, look, reach).map(|hit| (hit.pos, hit.face, hit.point))
}

/// `BloodClearing.clearLooking`
fn clear_looking(game: &Game<'_>) -> (&'static str, Vec<String>) {
    use mod_api::CrosshairTarget;
    if let Some(CrosshairTarget::Entity { entity, .. }) = game.crosshair_target() {
        return if with(|s| s.mobs.clear_of(entity.id() as i32, &mut s.surfaces.atlas)) {
            ("simpleblood.command.cleared.mob", vec![game.entity_name(entity).unwrap_or_default()])
        } else {
            ("simpleblood.command.cleared.nothing", Vec::new())
        };
    }
    let key = match picked(game, 32.0) {
        None => "simpleblood.command.cleared.miss",
        Some(hit) if with(|s| s.surfaces.clear_block(hit.0)) > 0 => "simpleblood.command.cleared.block",
        Some(_) => "simpleblood.command.cleared.nothing",
    };
    (key, Vec::new())
}

/// `TestEffects.drops` and `burst`
fn test_effect(game: &Game<'_>, s: &mut State, spray: bool) {
    let (Some((_, face, point)), Some((_, look))) = (picked(game, 8.0), game.aim()) else { return };
    let Some(me) = own(game).and_then(|id| body(game, s, id)) else { return };
    let (point, n, dir) = (V3(point), V3(face.map(f64::from)), V3(look));
    let state = Born { colour: me.colour(&mut s.rng), ..Born::default() };
    let amount = config::get().master_amount();
    emit(game, s, &me, |e, _| {
        e.state = state;
        let kind = |splash: bool| if splash { Kind::Splash } else { Kind::Drip };
        if !spray {
            let origin = point + n * 0.05;
            for i in 0..14 {
                let mut off = |spread: f64| (e.rng.double() - 0.5) * spread;
                let (x, z) = (off(0.5), off(0.5));
                let (vx, vz) = (off(0.06), off(0.06));
                let at = origin + v3(x, 0.5 + e.rng.double() * 0.5, z);
                let vel = v3(vx, -0.3 - e.rng.double() * 0.4, vz);
                e.emit(kind(i % 3 == 0), at, vel);
            }
            return;
        }
        let centre = point + n * 0.6 + v3(0.0, 0.3, 0.0);
        let side = v3(-dir.z(), 0.0, dir.x()).normalize();
        let way = |a: f64| (dir * a.cos() + side * a.sin()).normalize();
        for i in 0..mod_simpleblood::kinds::java_round(26.0 * amount) {
            let d = way((e.rng.double() - 0.5) * 1.6);
            let speed = 0.15 + e.rng.double() * 0.35;
            let vel = d * speed + v3(0.0, 0.05 + e.rng.double() * 0.12, 0.0);
            let jitter = V3(std::array::from_fn(|_| (e.rng.double() - 0.5) * 0.3));
            e.emit(kind(i % 2 == 0), centre + jitter, vel);
        }
        for _ in 0..mod_simpleblood::kinds::java_round(5.0 * amount) {
            let d = way((e.rng.double() - 0.5) * 1.2);
            let vel = d * (0.45 + e.rng.double() * 0.3) + v3(0.0, 0.03, 0.0);
            e.emit(Kind::Streak, centre, vel);
        }
    });
}

/// `Washing.tick`: clouds of an effect and broken potions take the blood off.
fn washing(game: &Game<'_>, s: &mut State) {
    if !config::get().general.mod_enabled || game.is_paused() {
        return;
    }
    let (Some(remote), Some(player)) = (game.remote.as_ref(), game.player.as_ref()) else { return };
    let (mut clouds, mut flying) = (Vec::new(), HashMap::new());
    game.for_each_debug_hitbox(1.0, |id, _, parent, shape| {
        if shape.living || parent.is_some() {
            return;
        }
        let Some((kind, _)) = remote.tracked_entity(id as i32) else { return };
        if kind == "minecraft:area_effect_cloud" {
            clouds.push((V3(shape.position), (shape.bounds[1][0] - shape.bounds[0][0]) / 2.0));
        } else if kind.contains("potion") {
            flying.insert(id as i32, V3(shape.position));
        }
    });
    for (at, radius) in clouds {
        wash(game, s, at, radius, 6);
    }
    let gone: Vec<[V3; 2]> = s.potions.iter().filter(|(id, _)| !flying.contains_key(id)).map(|(_, f)| *f).collect();
    s.potions.retain(|id, _| flying.contains_key(id));
    for (id, at) in flying {
        let before = s.potions.get(&id).map_or(at, |f| f[0]);
        s.potions.insert(id, [at, at - before]);
    }
    for [at, motion] in gone {
        if (v(player.position) - at).length_sqr() < 96.0 * 96.0 && broke_on_something(game, at, motion) {
            wash(game, s, at, 4.0, 20 * 60);
        }
    }
}

fn broke_on_something(game: &Game<'_>, at: V3, motion: V3) -> bool {
    let end = at + motion * 3.0;
    let path = Bounds {
        min: std::array::from_fn(|i| at.0[i].min(end.0[i]) - 0.5),
        max: std::array::from_fn(|i| at.0[i].max(end.0[i]) + 0.5),
    };
    let [low, high] = [V3(path.min).block(), V3(path.max).block()];
    let view = View(game);
    for x in low[0]..=high[0] {
        for y in low[1] - 1..=high[1] {
            for z in low[2]..=high[2] {
                if view.solids([x, y, z]).into_iter().any(|b| Bounds::new(b).intersects(&path)) {
                    return true;
                }
            }
        }
    }
    let mut met = false;
    game.for_each_debug_hitbox(1.0, |_, _, parent, shape| {
        met |= shape.living && parent.is_none() && Bounds { min: shape.bounds[0], max: shape.bounds[1] }.intersects(&path);
    });
    met
}

/// `Washing.wash`
fn wash(game: &Game<'_>, s: &mut State, at: V3, radius: f64, ticks: i32) {
    s.surfaces.wash_around(at, radius, ticks);
    let tracks = &s.tracks;
    s.mobs.wash_around(at, radius, if ticks > 60 { 60 } else { 4 }, &|id| seen(game, tracks, id));
    s.prints.wash_around(at, radius, |id| shape(game, id).map(|shape| shape.pos));
}

/// `Footprints.tick`
fn footprints(game: &Game<'_>, s: &mut State) {
    let config = config::get();
    let mut walkers = Vec::new();
    if s.prints.wants(&s.surfaces) {
        let eye = game.player.as_ref().map_or(V3::default(), |p| v(p.position));
        let far = f64::from(config.surfaces.render_distance).powi(2);
        let mine = game.camera_type.is_first_person() && config.surfaces.view_bob_steps;
        let near = |m: &&horizon_client::mobs::Mob| {
            !m.extra.passenger && !m.extra.spectator && !m.no_gravity && (v(m.position) - eye).length_sqr() <= far
        };
        let leaves_prints = |kind: &str| {
            api::entity_blood_settings(kind).is_none_or(|s| s.leaves_footprints != Some(false))
        };
        for m in game.mobs.iter().filter(near).filter(|m| leaves_prints(&m.kind.id)) {
            let b = m.bounds();
            let feet = v(m.position).block();
            walkers.push(Walker {
                id: m.id as i32,
                pos: v(m.position),
                width: (b.max.x - b.min.x) as f32,
                height: (b.max.y - b.min.y) as f32,
                player: &*m.kind.id == "minecraft:player",
                grounded: m.on_ground,
                bathing: bathing(game, feet, [[b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z]]),
                yaw: m.body_yaw,
                walk: horizon_client::mobs::anim::walk_position(m, 1.0),
                speed: m.limb_speed,
                own_view: None,
            });
        }
        if let (Some(p), Some(id)) = (game.player.as_ref(), own(game))
            && game.riding.is_none()
            && !game.spectator()
        {
            let b = p.bounds();
            let model = game.player_model.as_ref();
            walkers.push(Walker {
                id,
                pos: v(p.position),
                width: (b.max.x - b.min.x) as f32,
                height: (b.max.y - b.min.y) as f32,
                player: true,
                grounded: p.ground.on_ground,
                bathing: bathing(game, v(p.position).block(), [[b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z]]),
                yaw: model.map_or(game.yaw, |m| m.body_yaw),
                walk: model.map_or(0.0, |m| horizon_client::mobs::anim::walk_position(m, 1.0)),
                speed: model.map_or(0.0, |m| m.limb_speed),
                own_view: mine.then_some(game.avatar.walk_dist),
            });
        }
    }
    let steps = s.prints.tick(&mut s.surfaces, &View(game), &config, &walkers);
    for (id, foot, colour, units) in steps.stepped {
        if let Some(body) = body(game, s, id) {
            s.mobs.stepped_in(&body, foot, colour, units);
        }
    }
    if !steps.drops.is_empty() {
        // through `emit`: within the budget, and a cloud where there is water
        make(game, s, |e| {
            for (at, vel, colour) in steps.drops {
                let spray = splashed(at, vel, colour);
                e.state = spray.state;
                e.emit(spray.what, spray.pos, spray.vel);
            }
        });
    }
    for q in steps.squelches {
        if near(game, q.at) {
            let plays = sound::squelch(q.wetness, q.tacky, q.snow, &mut s.rng);
            play(game, q.at, plays);
        }
    }
}

/// In water, or in lava.
fn bathing(game: &Game<'_>, feet: [i32; 3], bounds: [[f64; 3]; 2]) -> bool {
    in_water(game, bounds) || View(game).in_lava(feet)
}

/// `MobTable.sync` with the living mobs this game has.
fn sync_mobs(game: &Game<'_>) {
    let mut config = (*config::get()).clone();
    let mut kinds: Vec<&str> =
        game.res.mob_types().keys().map(|id| id.strip_prefix("minecraft:").unwrap_or(id)).filter(|id| !id.contains(':')).collect();
    // the dragon is not among this game's mob types
    if !kinds.contains(&"ender_dragon") {
        kinds.push("ender_dragon");
    }
    let (dropped, added) = mob_table::sync(&mut config.vanilla_entities.entities, &kinds);
    if (dropped, added) != (0, 0) {
        config::set(config);
    }
}

fn tick_level(game: &Game<'_>, s: &mut State) -> Vec<(V3, V3)> {
    let waiting: Vec<i32> = s.tracks.iter().filter(|(_, t)| t.pending.is_some()).map(|(id, _)| *id).collect();
    for id in waiting {
        flush(game, s, id);
    }
    let late: Vec<i32> =
        s.tracks.iter().filter(|(_, t)| t.event.is_some_and(|at| s.now - at > HEALTH_WAIT_TICKS)).map(|(id, _)| *id).collect();
    for id in late {
        // `settleEventWithoutHealth`: a server that keeps healths to itself.
        let Some(track) = s.tracks.get_mut(&id) else { continue };
        let absorbed = track.event.take().is_some_and(|at| taken_whole(game, track, id, at));
        let damage = if absorbed { 1.0 } else { 4.0 };
        let Some(hurt) = body(game, s, id).filter(|b| b.health > 0.0) else { continue };
        let (now, health) = (s.now, hurt.health);
        let bleeds = s.tracks.get(&id).and_then(|t| t.source.as_ref()).is_some_and(|(src, _)| draws_blood(game, &hurt, src));
        if bleeds {
            if let Some((_, at)) = s.tracks.get_mut(&id).and_then(|t| t.source.as_mut()) {
                *at = now;
            }
            hit(game, s, id, damage, health + damage, health);
        }
    }
    if game.is_paused() || !game.clock.runs_normally() {
        return Vec::new();
    }
    s.now += 1;
    let now = s.now;
    s.blasts.retain(|b| now - b.tick <= 60);
    let ids: Vec<i32> = s.tracks.keys().copied().collect();
    for id in ids {
        if let (Some(shape), Some(track)) = (shape(game, id), s.tracks.get_mut(&id)) {
            let before = track.steps.map_or(shape.pos, |[_, now]| now);
            track.steps = Some([before, shape.pos]);
        }
    }
    creepers(game, s);
    pump(game, s);
    let mut bursts = std::mem::take(&mut s.bursts);
    bursts.retain_mut(|burst| {
        let Some(body) = body(game, s, burst.entity) else { return false };
        let wound = wound(s, &body);
        emit(game, s, &body, |e, body| burst.tick(e, body, wound))
    });
    s.bursts.append(&mut bursts);
    low_health(game, s);
    coughing(game, s);
    tick_particles(game, s)
}

/// `wound()`: it turns with the body.
fn wound(s: &State, body: &Body) -> Option<V3> {
    let local = s.tracks.get(&body.id)?.wound?;
    s.mobs.anchors.at(body.id).or(Some(body.pos + local.y_rot(-body.y_body_rot.to_radians())))
}

/// `BulletWounds.tick`
fn pump(game: &Game<'_>, s: &mut State) {
    let shot: HashMap<i32, Body> =
        s.mobs.bullets.mobs().into_iter().filter_map(|id| body(game, s, id)).map(|b| (b.id, b)).collect();
    let mut mobs = std::mem::take(&mut s.mobs);
    let now = s.now;
    let live = |id: i32| shot.get(&id).filter(|b| b.health > 0.0).cloned();
    make(game, s, |e| mobs.bullets.tick(&mut mobs.anchors, now, e, &live));
    s.mobs = mobs;
}

/// `dripLowHealth`
fn low_health(game: &Game<'_>, s: &mut State) {
    let hurt: Vec<(i32, i64)> =
        s.tracks.iter().filter_map(|(id, t)| Some((*id, t.last_damage?.elapsed().as_millis() as i64))).collect();
    for (id, since) in hurt {
        let Some(body) = body(game, s, id) else { continue };
        let may = player_may_bleed(&body, untouchable(game, &body));
        if drips_now(&body, since, may, environmental(game, s, &body)) {
            let wound = wound(s, &body);
            let limb = s.mobs.anchors.at(id).is_some();
            let mut mobs = std::mem::take(&mut s.mobs);
            emit(game, s, &body, |e, body| e.low_health(body, wound, limb, &mut |units| mobs.seep(id, units)));
            s.mobs = mobs;
        }
    }
}

fn tick_particles(game: &Game<'_>, s: &mut State) -> Vec<(V3, V3)> {
    let mut live = std::mem::take(&mut s.particles);
    let view = View(game);
    let bodies = if live.is_empty() || !mob::catches_drops(&config::get()) { Vec::new() } else { living(game) };
    let mut t = Tick {
        level: &view,
        world: &view,
        surfaces: &mut s.surfaces,
        bodies: &bodies,
        met: Vec::new(),
        rng: &mut s.rng,
        config: config::get(),
        now: s.now,
        blasts: &s.blasts,
        lying: &mut s.lying,
        cues: Vec::new(),
        smoke: Vec::new(),
        clouds: Vec::new(),
        drops: Vec::new(),
    };
    for p in &mut live {
        p.tick(&mut t);
    }
    let (cues, smoke, clouds, met, drops) = (t.cues, t.smoke, t.clouds, t.met, t.drops);
    live.retain(|p| !p.removed);
    s.particles = live;
    for drop in met {
        if let Some(body) = body(game, s, drop.id) {
            s.mobs.landed(&body, &drop);
        }
    }
    let water = |block: [i32; 3]| is_water(game, block);
    let mut emitter = Emitter::new(&mut s.rng, &water, s.particles.len(), &mut s.fog_count);
    for (pos, vel, state) in clouds {
        emitter.state = state;
        emitter.fog(pos, vel);
    }
    for (what, pos, vel, state) in drops {
        emitter.state = state;
        emitter.emit(what, pos, vel);
    }
    for spawn in std::mem::take(&mut emitter.out) {
        spawn_one(game, s, &spawn);
    }
    play_cues(game, s, cues);
    smoke
}

/// The boxes of everyone alive in the level, and of the dying.
fn living(game: &Game<'_>) -> Vec<(i32, Bounds)> {
    let mut found = Vec::new();
    game.for_each_debug_hitbox(1.0, |id, _, parent, shape| {
        if shape.living && parent.is_none() {
            found.push((id as i32, Bounds { min: shape.bounds[0], max: shape.bounds[1] }));
        }
    });
    if let Some(id) = own(game).filter(|id| found.iter().all(|(other, _)| other != id))
        && let Some(shape) = shape(game, id)
    {
        found.push((id, Bounds { min: shape.bounds[0], max: shape.bounds[1] }));
    }
    found
}

fn play_cues(game: &Game<'_>, s: &mut State, cues: Vec<(Cue, V3)>) {
    for (cue, at) in cues {
        if near(game, at) {
            let plays = sound::cue(cue, s.now, &mut s.budget, &mut s.rng);
            play(game, at, plays);
        }
    }
}

// ---- drawing ----

/// The atlas name of a particle's sprite (`particles/*.json`).
fn sprite(what: Kind, frame: usize) -> String {
    let (name, _) = what.sprites();
    match what {
        Kind::BoneChip | Kind::WoodSplinter | Kind::Giblet => format!("simpleblood:particle/{name}_{}_{}", frame / 4, frame % 4),
        Kind::MetalFlake => format!("simpleblood:particle/{name}_{}_{}", frame / 6, frame % 6),
        Kind::Drop => format!("simpleblood:particle/{name}"),
        _ => format!("simpleblood:particle/{name}_{frame}"),
    }
}

/// The frame's quads.
pub(crate) fn draw(game: &Game<'_>, camera: glam::DVec3, alpha: f64, out: &mut Vec<Vertex>) {
    let (right, up, _) = game.name_tag_camera_basis();
    with(|s| {
        surface::draw(game, &mut s.surfaces, camera, alpha as f32, out);
        let tracks = &s.tracks;
        mobs::draw(game, &mut s.mobs, &|id| seen(game, tracks, id), camera, alpha as f32, out);
        out.reserve(s.particles.len() * 4);
        for p in &mut s.particles {
            let at = p.previous + (p.pos - p.previous) * alpha;
            let centre = (glam::DVec3::from_array(at.0) - camera).as_vec3();
            let size = p.quad_size();
            if let Some(frustum) = game.view_frustum.as_ref()
                && !frustum.intersects_sphere(centre, size * 2.0 + 0.05)
            {
                continue;
            }
            p.align(V3(right.to_array()), V3(up.to_array()));
            let name = sprite(p.what, p.sprite);
            let Some((rect, _)) = game.particles.atlas.get(&name).or_else(|| game.particles.atlas.get("missingno")) else {
                continue;
            };
            let [x, y, z] = p.pos.block();
            let stored = game.world.light(x, y, z);
            let block = if p.bright { 0xF0 } else { u32::from(stored & 0x0F) * 16 };
            let sky = if p.bright { 0xF0 } else { u32::from(stored & 0xF0) };
            let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32;
            let color = c(p.alpha) << 24 | c(p.rgb[2]) << 16 | c(p.rgb[1]) << 8 | c(p.rgb[0]);
            // The quad's right and up: the camera's, or its own when it lies flat.
            let (r, u) = match p.flat {
                Some(q) => {
                    let q = glam::Quat::from_array(q);
                    (q * glam::Vec3::X, q * glam::Vec3::Y)
                }
                // `LOOKAT_Y`: a falling drop stays upright.
                None if p.what == Kind::Drop => {
                    let level = glam::Vec3::new(right.x as f32, 0.0, right.z as f32);
                    (level.normalize_or(glam::Vec3::X), glam::Vec3::Y)
                }
                None => (right.as_vec3(), up.as_vec3()),
            };
            let (r, u) = (r * size, u * size);
            let corners = [
                (centre + r - u, [rect.u1, rect.v1]),
                (centre + r + u, [rect.u1, rect.v0]),
                (centre - r + u, [rect.u0, rect.v0]),
                (centre - r - u, [rect.u0, rect.v1]),
            ];
            for (pos, uv) in corners {
                out.push(Vertex {
                    normal: [0; 4],
                    pos: pos.to_array(),
                    uv,
                    layer: TRANSLUCENT_PARTICLE_OVERLAY,
                    color,
                    light: sky | block << 8,
                    glint_uv: [0.0, 0.0],
                });
            }
        }
    });
}
