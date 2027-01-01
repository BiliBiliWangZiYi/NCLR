// `ParticleInteractionsParticle`, `EventStack`, `ParticleSpawner` and `ParticleContext`: the mod's
// particles, kept in the mod's own list, ticked after the particle engine and drawn after its quads.

use std::sync::{Arc, Mutex};

use horizon_client::collisions::SceneCollisions;
use horizon_client::gfx::TRANSLUCENT_PARTICLE_OVERLAY;
use horizon_client::hud::Rect;
use horizon_client::mesher::Vertex;
use horizon_client::particles::ParticleLevel;
use horizon_core::geometry::{Aabb, Vec3};
use horizon_core::random::{LegacyRandom, RandomSource};
use horizon_items::items::ItemStack;
use horizon_world::fluid::FluidState;
use horizon_world::registry::BlockStateId;
use mod_eg_particle_interactions::config;
use mod_eg_particle_interactions::data::{
    Action, Angle, Appearance, AppearanceRef, Behaviour, Components, Cycle, Definition, Event, Rand, Texture,
    Trigger, Uv, in_range,
};

use super::pi_resources_eg_particle_interactions::Pack;
use super::{
    pi_emit_eg_particle_interactions as emit, pi_shapes_eg_particle_interactions as shapes,
    pi_types_eg_particle_interactions as types,
};
use crate::game::Game;

const MAX_COLLISION_VELOCITY_SQUARED: f64 = 100.0 * 100.0;
const MIN_BOUNCE_CUTOFF: f64 = 0.05;
const EPSILON: f64 = 1.0e-5;
/// `ParticleEngine`'s limit for one render type.
const LIMIT: usize = 16384;

/// `ParticleContext`
#[derive(Clone, Debug)]
pub(super) struct Context {
    pub pos: [i32; 3],
    pub block: Option<BlockStateId>,
    pub fluid: Option<FluidState>,
    pub item: Option<ItemStack>,
    pub entity: Option<String>,
}

impl Context {
    pub fn plain(pos: [i32; 3]) -> Self {
        Self { pos, block: None, fluid: None, item: None, entity: None }
    }
    pub fn block(state: BlockStateId, pos: [i32; 3]) -> Self {
        Self { block: Some(state), ..Self::plain(pos) }
    }
    pub fn fluid(state: FluidState, pos: [i32; 3]) -> Self {
        Self { fluid: Some(state), ..Self::plain(pos) }
    }
}

/// `level.getRandom()` for the mod.
pub(super) struct Random(LegacyRandom);

impl Rand for Random {
    fn float(&mut self) -> f32 {
        self.0.next_float()
    }
    fn int(&mut self, bound: i32) -> i32 {
        self.0.next_int_bound(bound).unwrap_or(0)
    }
}

/// `Math.random()`
pub(super) fn math_random() -> f64 {
    let mut r = RANDOM.lock().unwrap_or_else(|e| e.into_inner());
    r.get_or_insert_with(new_random).0.next_double()
}

fn new_random() -> Random {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x5049, |d| d.as_nanos() as i64);
    Random(LegacyRandom::new(seed))
}

/// Runs `f` with the level random.
pub(super) fn with_random<T>(f: impl FnOnce(&mut Random) -> T) -> T {
    let mut r = RANDOM.lock().unwrap_or_else(|e| e.into_inner());
    f(r.get_or_insert_with(new_random))
}

/// `MathHelper.randomBetween(float, float)`
pub(super) fn random_between(min: f32, max: f32) -> f32 {
    (math_random() * f64::from(max - min)) as f32 + min
}

/// `MathHelper.randomBetween(int, int)`
pub(super) fn random_between_int(min: i32, max: i32) -> i32 {
    (math_random() * f64::from(max - min) + f64::from(min)).round() as i32
}

static RANDOM: Mutex<Option<Random>> = Mutex::new(None);
/// `ParticleEngine.particlesToAdd`
static PENDING: Mutex<Vec<Particle>> = Mutex::new(Vec::new());
static PARTICLES: Mutex<Vec<Particle>> = Mutex::new(Vec::new());

pub(super) fn clear() {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).clear();
    PARTICLES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub(super) fn count() -> usize {
    PARTICLES.lock().unwrap_or_else(|e| e.into_inner()).len()
}

#[derive(Clone)]
pub(super) struct Particle {
    pub(super) position: [f64; 3],
    pub(super) previous: [f64; 3],
    pub velocity: [f64; 3],
    pub(super) min: [f64; 3],
    pub(super) max: [f64; 3],
    pub(super) width: f32,
    pub on_ground: bool,
    pub(super) on_ground_last: bool,
    pub(super) stopped: bool,
    pub(super) bypass_check: bool,
    pub removed: bool,
    pub age: i32,
    pub lifetime: i32,
    pub(super) gravity: f32,
    pub(super) gravity_decay: f32,
    pub(super) friction: f32,
    pub(super) velocity_decay: [f64; 3],
    pub(super) buoyancy: f32,
    pub(super) bounciness: f32,
    pub(super) bounciness_decay: f32,
    pub(super) intangible: (bool, bool),
    pub(super) on_fluid: bool,
    pub(super) empty_fluid_above: bool,
    pub(super) in_fluid: Option<FluidState>,
    pub(super) in_fluid_last: Option<FluidState>,
    pub(super) down_collision: [f64; 3],
    pub(super) swirl: Option<(f32, f32)>,
    pub(super) flow: [f32; 3],
    pub(super) max_flow: [f32; 3],
    pub context: Context,
    pub(super) appearance: Arc<Appearance>,
    pub(super) events: Arc<Vec<Event>>,
    pub(super) appearance_events: Arc<Vec<Event>>,
    pub(super) scale: f32,
    pub(super) prev_scale: f32,
    pub(super) initial_scale: f32,
    pub(super) model_offset: [f32; 3],
    /// r, g, b, a
    pub(super) rgba: [f32; 4],
    pub(super) prev_rgba: [f32; 4],
    pub(super) initial_alpha: f32,
    pub(super) min_light: i32,
    pub(super) initial_light: i32,
    pub(super) spin: f32,
    pub(super) prev_spin: f32,
    pub(super) spin_speed: f32,
    pub(super) max_spin: f32,
    pub(super) spin_acceleration: f32,
    pub(super) translucent: bool,
    pub(super) backface: bool,
    pub(super) update_sprites: bool,
    pub(super) sprite: Option<String>,
    pub(super) appearance_uv: Option<[f32; 4]>,
    pub(super) random_offset: f32,
    pub behaviour: shapes::State,
    pub(super) emitting: Option<Box<types::Emitting>>,
}

fn lerp(t: f32, a: f32, b: f32) -> f32 {
    a + t * (b - a)
}

/// The sprite's name in the game's atlas: particle textures are `ns:particle/<path>`.
pub(super) fn atlas_name(atlas: &str, id: &str) -> String {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    if path == "missingno" {
        return "missingno".to_owned();
    }
    let path = if atlas == "minecraft:particles" { format!("particle/{path}") } else { path.to_owned() };
    if ns == "minecraft" { path } else { format!("{ns}:{path}") }
}

/// The fluid at a block, `None` for empty.
pub(super) fn fluid_at_block(game: &Game<'_>, pos: [i32; 3]) -> Option<FluidState> {
    let state = game.world.block(pos[0], pos[1], pos[2]);
    fluid_of(game, state)
}

pub(super) fn fluid_of(game: &Game<'_>, state: BlockStateId) -> Option<FluidState> {
    let info = game.pack.assets.registry.state(state)?;
    let fluid = FluidState::from_block(info).ok()?;
    (fluid.amount() > 0).then_some(fluid)
}

/// `FluidState.getHeight`
pub(super) fn fluid_height(game: &Game<'_>, fluid: FluidState, pos: [i32; 3]) -> f32 {
    let above = fluid_at_block(game, [pos[0], pos[1] + 1, pos[2]]);
    if above.is_some_and(|a| fluid.kind().same_family(a.kind())) { 1.0 } else { fluid.own_height() }
}

/// `FluidHelpers.fluidAtPosition`
pub(super) fn fluid_at(game: &Game<'_>, p: [f64; 3]) -> Option<FluidState> {
    let pos = p.map(|c| c.floor() as i32);
    let fluid = fluid_at_block(game, pos)?;
    let bottom = f64::from(pos[1]);
    let top = bottom + f64::from(fluid_height(game, fluid, pos));
    (bottom <= p[1] && p[1] <= top).then_some(fluid)
}

fn same_type(a: Option<FluidState>, b: Option<FluidState>) -> bool {
    a.map(|f| f.kind()) == b.map(|f| f.kind())
}

impl Particle {
    /// The constructor; `None` only when a shape cannot be built.
    pub fn new(
        game: &mut Game<'_>,
        pack: &Arc<Pack>,
        components: &Components,
        behaviour: Behaviour,
        appearance: Arc<Appearance>,
        context: Context,
        position: [f64; 3],
        speed: [f64; 3],
    ) -> Self {
        fn get<T: Clone>(c: &Option<Option<T>>) -> Option<T> {
            c.as_ref().and_then(Clone::clone)
        }
        let randomness = get(&components.velocity_randomness).unwrap_or([f64::from(0.02f32); 3]);
        let velocity = with_random(|r| {
            std::array::from_fn(|i| speed[i] + f64::from((r.float() - 0.5) * 2.0) * randomness[i])
        });
        // `Particle`'s constructor: a 0.2 box standing on the position.
        let half = f64::from(0.2f32 / 2.0);
        let mut p = Particle {
            position,
            previous: position,
            velocity,
            min: [position[0] - half, position[1], position[2] - half],
            max: [position[0] + half, position[1] + f64::from(0.2f32), position[2] + half],
            width: 0.2,
            on_ground: false,
            on_ground_last: false,
            stopped: false,
            bypass_check: false,
            removed: false,
            age: 0,
            lifetime: 20,
            gravity: 0.0,
            gravity_decay: 1.0,
            friction: 0.98,
            velocity_decay: get(&components.velocity_decay).unwrap_or([1.0; 3]),
            buoyancy: -1.0,
            bounciness: 0.0,
            bounciness_decay: 1.0,
            intangible: get(&components.intangible).unwrap_or((false, false)),
            on_fluid: false,
            empty_fluid_above: false,
            in_fluid: None,
            in_fluid_last: None,
            down_collision: [0.0; 3],
            swirl: None,
            flow: [0.0; 3],
            max_flow: [0.0; 3],
            context,
            appearance: appearance.clone(),
            events: get(&components.events).unwrap_or_default(),
            appearance_events: Arc::default(),
            scale: 0.0,
            prev_scale: 0.0,
            initial_scale: 0.0,
            model_offset: [0.0; 3],
            rgba: [1.0; 4],
            prev_rgba: [1.0; 4],
            initial_alpha: 1.0,
            min_light: 0,
            initial_light: 0,
            spin: 0.0,
            prev_spin: 0.0,
            spin_speed: 0.0,
            max_spin: 0.0,
            spin_acceleration: 0.0,
            translucent: false,
            backface: false,
            update_sprites: true,
            sprite: None,
            appearance_uv: None,
            random_offset: 0.0,
            behaviour: shapes::State::None,
            emitting: None,
        };
        p.set_appearance(game, pack, appearance);
        with_random(|r| {
            if let Some(v) = get(&components.gravity) {
                p.gravity = v.get(r);
            }
            if let Some(v) = get(&components.gravity_decay) {
                p.gravity_decay = v.get(r);
            }
            if let Some(v) = get(&components.lifetime) {
                p.lifetime = v.get_int(r);
            }
            if let Some(v) = get(&components.buoyancy) {
                p.buoyancy = v.get(r);
            }
        });
        let size = with_random(|r| get(&components.collision_size).map_or(0.0, |v| v.get(r))) / 16.0;
        p.set_size(size);
        let friction = with_random(|r| get(&components.friction).map_or(0.98, |v| v.get(r)));
        p.friction = friction;
        if let Some(wind) = get(&components.wind) {
            if let Some((period, strength)) = &wind.swirl {
                p.swirl = Some(with_random(|r| (period.get(r), strength.get(r))));
            }
            p.flow = wind.flow.map(|c| c / 100.0);
            p.max_flow = wind.max_flow.map(|c| c / 100.0);
        }
        let bounce = config::with(|c| c.general.bounce_physics);
        with_random(|r| {
            p.bounciness = if bounce { get(&components.bounciness).map_or(0.0, |v| v.get(r)) } else { 0.0 };
            p.bounciness_decay = get(&components.bounciness_decay).map_or(1.0, |v| v.get(r));
            p.random_offset = r.float() * 0.005;
        });
        p.bypass_check = get(&components.bypass_collision).unwrap_or(f64::from(p.friction) < 0.99);
        p.behaviour = shapes::State::new(behaviour, &p, game);
        p
    }

    pub fn age_percent(&self) -> f32 {
        self.age as f32 / self.lifetime as f32
    }

    pub fn set_appearance(&mut self, game: &mut Game<'_>, pack: &Arc<Pack>, appearance: Arc<Appearance>) {
        self.appearance = appearance.clone();
        self.appearance_events = appearance.events.clone();
        self.initial_scale = with_random(|r| appearance.scale.get(r)) / 16.0;
        self.scale = self.initial_scale;
        self.prev_scale = self.initial_scale;
        self.model_offset = appearance.model_offset;
        let argb = emit::colour(game, pack, &appearance.colour, &self.context);
        self.rgba = [
            argb[1] as f32 / 255.0,
            argb[2] as f32 / 255.0,
            argb[3] as f32 / 255.0,
            argb[0] as f32 / 255.0,
        ];
        self.prev_rgba = self.rgba;
        self.initial_alpha = argb[0] as f32 / 255.0;
        self.min_light = appearance.light_emission;
        self.initial_light = self.min_light;
        with_random(|r| {
            self.spin = appearance.spin.rotation.get(r).to_radians();
            self.prev_spin = self.spin;
            self.spin_speed = appearance.spin.speed.get(r);
            self.max_spin = appearance.spin.max_speed.get(r);
            self.spin_acceleration = appearance.spin.acceleration.get(r);
        });
        // `ParticleLayer.fromAppearance`
        let (translucent, backface) = match &appearance.texture {
            Texture::Sprites { layer, .. } => (layer.translucent(), layer.backface()),
            Texture::Block { layer, .. } => match self.context.block {
                Some(state) => (emit::sprite_translucent(game, emit::block_sprite(game, state)), layer.backface()),
                None => (layer.translucent(), layer.backface()),
            },
            Texture::Fluid { layer, flowing, .. } => match self.context.fluid {
                Some(fluid) => {
                    (emit::sprite_translucent(game, Some(emit::fluid_sprite(fluid, *flowing))), layer.backface())
                }
                None => (layer.translucent(), layer.backface()),
            },
        };
        self.translucent = translucent;
        self.backface = backface;
        self.update_sprites = true;
        self.sprite = None;
        self.pick_sprite(game);
    }

    /// `pickSpriteAndUVForAppearance`
    pub fn pick_sprite(&mut self, game: &Game<'_>) {
        if self.removed || !self.update_sprites {
            return;
        }
        let appearance = self.appearance.clone();
        // At age percent `p`.
        let index = |p: f32, len: usize| ((p * len as f32) as i32).clamp(0, len as i32 - 1) as usize;
        let random = |len: usize| with_random(|r| r.int(len as i32)) as usize;
        let name = match &appearance.texture {
            Texture::Sprites { sprites, atlas, cycle, .. } => {
                let i = match cycle {
                    Cycle::RandomOnSpawn => {
                        self.update_sprites = false;
                        random(sprites.len())
                    }
                    Cycle::RandomPerTick => random(sprites.len()),
                    Cycle::Age => index(self.age_percent(), sprites.len()),
                };
                atlas_name(atlas, &sprites[i])
            }
            Texture::Block { fallback, atlas, .. } => {
                self.update_sprites = false;
                let i = random(fallback.len());
                match self.context.block {
                    Some(state) => emit::block_sprite(game, state).unwrap_or_else(|| "missingno".to_owned()),
                    None => atlas_name(atlas, &fallback[i]),
                }
            }
            Texture::Fluid { fallback, atlas, flowing, .. } => {
                self.update_sprites = false;
                let i = random(fallback.len());
                match self.context.fluid {
                    Some(fluid) => emit::fluid_sprite(fluid, *flowing),
                    None => atlas_name(atlas, &fallback[i]),
                }
            }
        };
        self.set_sprite(game, name);
    }

    fn set_sprite(&mut self, game: &Game<'_>, name: String) {
        if self.sprite.as_deref() == Some(name.as_str()) {
            return;
        }
        self.sprite = Some(name);
        self.modify_uv(game, &self.appearance.uv.clone());
    }

    pub fn modify_uv(&mut self, game: &Game<'_>, uv: &Uv) {
        self.appearance_uv = Some(match uv {
            Uv::Simple(c) => *c,
            Uv::Random { scale } => {
                let (w, h) = emit::sprite_size(game, self.sprite.as_deref());
                let max = f64::from(w.max(h));
                let pixels =
                    ((f64::from(self.initial_scale * scale * w.max(h) as f32) * max).ceil() / max) as f32;
                let mut u0 = random_between_int(0, w) as f32;
                if u0 + pixels > w as f32 {
                    u0 = (u0 - pixels).max(0.0);
                }
                let mut v0 = random_between_int(0, h) as f32;
                if v0 + pixels > h as f32 {
                    v0 = (v0 - pixels).max(0.0);
                }
                [
                    u0 / w as f32,
                    v0 / h as f32,
                    ((u0 + pixels) / w as f32).min(1.0),
                    ((v0 + pixels) / h as f32).min(1.0),
                ]
            }
        });
    }

    fn set_size(&mut self, size: f32) {
        if size != self.width {
            self.width = size;
            let w = f64::from(size);
            let x = (self.min[0] + self.max[0] - w) / 2.0;
            let y = self.min[1] - f64::from(size / 2.0);
            let z = (self.min[2] + self.max[2] - w) / 2.0;
            self.min = [x, y, z];
            self.max = [x + w, y + w, z + w];
        }
    }

    pub fn set_lifetime(&mut self, lifetime: i32) {
        self.lifetime = lifetime.max(0);
        self.age = self.age.min(self.lifetime);
        if self.lifetime <= 0 {
            self.removed = true;
        }
    }

    pub fn set_alpha(&mut self, a: f32, lerp: bool) {
        self.prev_rgba[3] = if lerp { self.rgba[3] } else { a };
        self.rgba[3] = a;
    }

    pub fn set_scale(&mut self, scale: f32, lerp: bool) {
        self.prev_scale = if lerp { self.scale } else { scale };
        self.scale = scale;
    }

    /// `Entity.collideBoundingBox`
    fn collide(&self, level: &ParticleLevel<'_>, d: [f64; 3]) -> [f64; 3] {
        if self.intangible.0 {
            return d;
        }
        let v = |a: [f64; 3]| Vec3::new(a[0], a[1], a[2]);
        if d == [0.0; 3] {
            return d;
        }
        let mut scene = SceneCollisions { world: level.world, binding: level.collision, subject: None };
        match scene.resolve(Aabb::new(v(self.min), v(self.max)), v(d), 0.0, false) {
            Ok(moved) => [moved.x, moved.y, moved.z],
            Err(_) => d,
        }
    }

    fn do_wind(&mut self) {
        if self.on_ground {
            return;
        }
        let strength = f64::from(self.age_percent()).powf(1.25) as f32;
        for i in 0..3 {
            if self.flow[i] != 0.0 {
                let power = f64::from(self.flow[i] * strength);
                if power.abs() <= f64::from(self.max_flow[i]) {
                    self.velocity[i] += power;
                }
            }
        }
        let Some((period, strength)) = self.swirl else { return };
        let multiplier = (self.age as f32 * 0.08).max(1.0);
        let angle = f64::from(multiplier) * f64::from(period);
        let x = f64::from(multiplier) * angle.cos() * f64::from(strength);
        let z = f64::from(multiplier) * angle.sin() * f64::from(strength);
        self.velocity[0] += x * f64::from(0.0025f32);
        self.velocity[2] += z * f64::from(0.0025f32);
    }

    fn apply_gravity(&mut self, game: &Game<'_>, reactivity: bool) {
        if !self.intangible.1 && reactivity && self.buoyancy >= 0.0 && self.empty_fluid_above {
            if self.age > 0
                && self.velocity[1] < 0.05
                && self.velocity[1] > -0.05
                && self.in_fluid.is_some()
                && self.in_fluid_last.is_none()
            {
                self.on_fluid = true;
            }
            let [x, y, z] = self.position;
            self.on_fluid = fluid_at(game, [x, y + 0.06, z]).is_none()
                && fluid_at(game, [x, y - 0.06, z]).is_some()
                && self.on_fluid;
        }
        if self.on_fluid {
            self.velocity[1] *= 0.5;
            return;
        }
        if self.on_ground && self.in_fluid.is_none() {
            return;
        }
        let pull = if self.in_fluid.is_some() { -f64::from(self.buoyancy) } else { 1.0 };
        self.velocity[1] -= 0.04 * f64::from(self.gravity) * pull;
    }

    fn do_collisions(&mut self, level: &ParticleLevel<'_>) -> bool {
        if self.age <= 0 {
            return false;
        }
        let v = self.velocity;
        if v[0] * v[0] + v[1] * v[1] + v[2] * v[2] > MAX_COLLISION_VELOCITY_SQUARED {
            return false;
        }
        let slow = v.map(|c| (-MIN_BOUNCE_CUTOFF..=MIN_BOUNCE_CUTOFF).contains(&c));
        self.down_collision =
            self.collide(level, [v[0] * 2.0, if v[1] <= EPSILON { -1.0 } else { v[1] * 2.0 }, v[2] * 2.0]);
        for i in 0..3 {
            if self.down_collision[i].abs() <= EPSILON && !slow[i] {
                self.velocity[i] = -v[i] * f64::from(self.bounciness) * 0.85;
            }
        }
        self.bounciness > 0.0 && (0..3).any(|i| !slow[i] && self.down_collision[i] == 0.0)
    }

    fn do_move(&mut self, level: &ParticleLevel<'_>) {
        self.on_ground_last = self.on_ground;
        if self.stopped {
            return;
        }
        let [mut x, mut y, mut z] = self.velocity;
        let original = y;
        if (x != 0.0 || y != 0.0 || z != 0.0) && x * x + y * y + z * z < MAX_COLLISION_VELOCITY_SQUARED {
            [x, y, z] = self.collide(level, [x, y, z]);
        }
        if x != 0.0 || y != 0.0 || z != 0.0 {
            let d = [x, y, z];
            for i in 0..3 {
                self.min[i] += d[i];
                self.max[i] += d[i];
                self.position[i] = (self.min[i] + self.max[i]) / 2.0;
            }
        }
        if !self.bypass_check && original.abs() >= EPSILON && y.abs() < EPSILON {
            self.stopped = true;
        }
        if self.on_ground && self.down_collision[1] == 0.0 {
            return;
        }
        self.on_ground = original != y && original < 0.0;
    }

    fn do_spin(&mut self) {
        let backward = self.spin_acceleration < 0.0;
        let reached =
            if backward { self.spin_speed <= -self.max_spin } else { self.spin_speed >= self.max_spin };
        if !reached {
            self.spin_speed += self.spin_acceleration / 2.0;
        }
        self.prev_spin = self.spin;
        if !self.on_ground && !self.stopped {
            self.spin += self.spin_speed / 6.5;
        }
    }

    pub fn tick(&mut self, game: &mut Game<'_>, pack: &Arc<Pack>) {
        if self.removed {
            return;
        }
        if self.emitting.is_some() {
            types::tick(self, game, pack);
            return;
        }
        if self.age == 0 {
            for events in [self.events.clone(), self.appearance_events.clone()] {
                for e in events.iter() {
                    if matches!(e.trigger, Trigger::OnSpawn) {
                        self.fire(game, pack, &e.action);
                    }
                }
            }
        }
        self.behaviour.before_tick(self.previous);
        self.base_tick(game, pack);
        shapes::after_tick(self);
    }

    /// `ParticleInteractionsParticle.tick` after the spawn events.
    pub fn base_tick(&mut self, game: &mut Game<'_>, pack: &Arc<Pack>) {
        self.prev_scale = self.scale;
        self.pick_sprite(game);
        self.previous = self.position;
        let age = self.age;
        self.age += 1;
        if age >= self.lifetime {
            self.removed = true;
            return;
        }
        let reactivity = config::with(|c| c.general.fluid_reactivity);
        if reactivity && !self.intangible.1 {
            self.in_fluid_last = self.in_fluid;
            let [x, y, z] = self.position;
            self.empty_fluid_above = fluid_at(game, [x, y + 0.875, z]).is_none();
            self.in_fluid = fluid_at(game, [x, y, z]);
        }
        self.do_wind();
        self.apply_gravity(game, reactivity);
        let bounced = {
            let level = ParticleLevel {
                world: &game.world,
                facts: game.res.facts(),
                collision: game.collision,
                player: None,
                cached_chunk: std::cell::Cell::new(None),
            };
            self.do_collisions(&level)
        };
        if bounced {
            for events in [self.events.clone(), self.appearance_events.clone()] {
                for e in events.iter() {
                    if matches!(e.trigger, Trigger::OnBounce) {
                        self.fire(game, pack, &e.action);
                    }
                }
            }
            self.bounciness *= self.bounciness_decay;
        }
        {
            let level = ParticleLevel {
                world: &game.world,
                facts: game.res.facts(),
                collision: game.collision,
                player: None,
                cached_chunk: std::cell::Cell::new(None),
            };
            self.do_move(&level);
        }
        // `speedUpWhenYMotionIsBlocked` is false.
        let v = self.velocity;
        if self.on_ground && (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() > EPSILON {
            let effective = f64::from(1.0 - self.friction);
            self.velocity[0] *= effective;
            self.velocity[2] *= effective;
        }
        self.do_spin();
        for i in 0..3 {
            self.velocity[i] *= self.velocity_decay[i];
        }
        self.gravity *= self.gravity_decay;
        for events in [self.events.clone(), self.appearance_events.clone()] {
            for e in events.iter() {
                if self.triggered(pack, &e.trigger) {
                    self.fire(game, pack, &e.action);
                }
            }
        }
    }

    /// `ParticleEventType.onParticleTick`
    fn triggered(&self, pack: &Pack, trigger: &Trigger) -> bool {
        match trigger {
            Trigger::Tick => true,
            Trigger::OnGround { oneshot } => self.on_ground && !(*oneshot && self.on_ground_last),
            Trigger::InAir { oneshot } => !self.on_ground && (!*oneshot || self.on_ground_last),
            Trigger::OnBounce | Trigger::OnSpawn => false,
            Trigger::InFluid { oneshot, min_age, predicate } => {
                if self.age < *min_age {
                    return false;
                }
                match predicate {
                    None => self.in_fluid.is_some() && (!*oneshot || !same_type(self.in_fluid, self.in_fluid_last)),
                    Some(p) => {
                        let now = emit::fluid_matches(pack, p, self.in_fluid);
                        if *oneshot { now != emit::fluid_matches(pack, p, self.in_fluid_last) } else { now }
                    }
                }
            }
            Trigger::ExitedFluid { predicate } => match predicate {
                None => self.in_fluid.is_none() && !same_type(self.in_fluid, self.in_fluid_last),
                Some(p) => {
                    self.in_fluid.is_none()
                        && emit::fluid_matches(pack, p, self.in_fluid)
                            != emit::fluid_matches(pack, p, self.in_fluid_last)
                }
            },
            Trigger::AfterTicks { oneshot, ticks } => {
                if *oneshot { self.age == *ticks } else { self.age >= *ticks }
            }
            Trigger::AfterLifetime { oneshot, percent } => {
                if *oneshot { self.age_percent() == *percent } else { self.age_percent() >= *percent }
            }
            Trigger::Random { chance, range } => {
                in_range(*range, self.age_percent()) && random_between(0.0, 1.0) <= *chance
            }
        }
    }

    /// `EventAction.onFire`
    pub fn fire(&mut self, game: &mut Game<'_>, pack: &Arc<Pack>, action: &Action) {
        match action {
            Action::Gravity(m) => self.gravity = m.apply(self.gravity),
            Action::Velocity(m) => self.velocity = m.apply(self.velocity),
            Action::Spawn { emitter, velocity, offset } => {
                if !config::with(|c| c.general.allow_emissions) {
                    return;
                }
                let v = velocity.get(self.velocity);
                let p: [f64; 3] = std::array::from_fn(|i| self.position[i] + offset[i]);
                let context = self.context.clone();
                emit::emit(game, pack, emitter, &context, p, v);
            }
            Action::Lifetime(m) => self.set_lifetime(m.apply_int(self.lifetime)),
            Action::Kill => self.removed = true,
            Action::SetAppearance(reference) => {
                let appearance = match reference {
                    AppearanceRef::Id(id) => pack.appearance(id),
                    AppearanceRef::Inline(a) => a.clone(),
                };
                self.set_appearance(game, pack, appearance);
            }
            Action::Scale(m) => self.set_scale(m.apply(self.scale * 16.0) / 16.0, true),
            Action::ModelOffset(m) => {
                self.model_offset = m.apply(self.model_offset.map(f64::from)).map(|c| c as f32);
            }
            Action::SetModelOffset(v) => self.model_offset = *v,
            Action::LightEmission(m) => self.min_light = m.apply_int(self.min_light),
            Action::AgeScale(a) => {
                if let Some(v) = a.value(self.age_percent(), self.initial_scale) {
                    self.set_scale(v, true);
                }
            }
            Action::AgeLight(a) => {
                if let Some(v) = a.value(self.age_percent(), self.initial_light as f32) {
                    self.min_light = (v as i32).clamp(0, 15);
                }
            }
            Action::AgeAlpha(a) => {
                if let Some(v) = a.value(self.age_percent(), self.initial_alpha) {
                    self.set_alpha(v, true);
                }
            }
            Action::SetUv(uv) => self.modify_uv(game, uv),
        }
    }

    /// The camera-facing quaternion of `facing_camera_mode`.
    fn facing(&self, camera: &Camera, at: [f64; 3]) -> glam::Quat {
        let angle = |a: Angle| {
            let d: [f32; 3] = std::array::from_fn(|i| (at[i] - camera.position[i]) as f32);
            match a {
                Angle::Degrees(d) => d,
                Angle::CameraPitch => 360.0 - camera.x_rot,
                Angle::CameraYaw => 180.0 - camera.y_rot,
                Angle::PointPitch => d[1].atan2((d[0] * d[0] + d[2] * d[2]).sqrt()).to_degrees(),
                Angle::PointYaw => (-d[0]).atan2(-d[2]).to_degrees(),
            }
        };
        let (pitch, yaw) = self.appearance.facing;
        glam::Quat::from_rotation_y(angle(yaw).to_radians())
            * glam::Quat::from_rotation_x(angle(pitch).to_radians())
    }

    /// The appearance's sub-rectangle within the sprite, in atlas coordinates.
    pub fn sprite_uv(&self, rect: Rect) -> [f32; 4] {
        let uv = self.appearance_uv.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let (du, dv) = (rect.u1 - rect.u0, rect.v1 - rect.v0);
        [rect.u0 + du * uv[0], rect.v0 + dv * uv[1], rect.u0 + du * uv[2], rect.v0 + dv * uv[3]]
    }

    fn lerped(&self, partial: f32) -> [f64; 3] {
        let t = f64::from(partial);
        std::array::from_fn(|i| self.previous[i] + (self.position[i] - self.previous[i]) * t)
    }

    /// `extract`
    fn extract(&self, game: &Game<'_>, camera: &Camera, partial: f32, out: &mut Vec<Vertex>) {
        // `ParticleRenderType.NO_RENDER`
        if self.emitting.is_some() {
            return;
        }
        let Some((rect, _)) = self.sprite.as_deref().and_then(|s| emit::sprite(game, s)) else { return };
        let mut at = self.lerped(partial);
        at[1] += f64::from(self.random_offset);
        let mut rotation = self.behaviour.facing().unwrap_or_else(|| self.facing(camera, at));
        if self.spin != 0.0 {
            rotation *= glam::Quat::from_rotation_z(lerp(partial, self.prev_spin, self.spin));
        }
        let camera_at = glam::DVec3::from_array(camera.position);
        let relative = (glam::DVec3::from_array(at) - camera_at).as_vec3();
        // `getLightCoords` reads where the particle is, not where it is drawn.
        let [x, y, z] = self.position.map(|c| c.floor() as i32);
        let block = game.world.light(x, y, z);
        let sky = u32::from(block & 0xF0);
        let block_light = (u32::from(block & 0x0F) * 16).max(self.min_light.clamp(0, 15) as u32 * 16);
        let c = |i: usize| (lerp(partial, self.prev_rgba[i], self.rgba[i]).clamp(0.0, 1.0) * 255.0) as u32;
        let mut draw = Draw {
            rect,
            scale: lerp(partial, self.prev_scale, self.scale),
            light: sky | (block_light << 8),
            color: (c(3) << 24) | (c(2) << 16) | (c(1) << 8) | c(0),
            layer: if self.translucent { TRANSLUCENT_PARTICLE_OVERLAY } else { 0 },
            backface: self.backface,
            out,
        };
        match &self.behaviour {
            shapes::State::Spark { prev_previous, .. } => {
                let t = f64::from(partial);
                let before: [f64; 3] = std::array::from_fn(|i| {
                    prev_previous[i] + (self.previous[i] - prev_previous[i]) * t
                });
                let before = (glam::DVec3::from_array(before) - camera_at).as_vec3();
                shapes::spark(self, &mut draw, relative, before, partial);
            }
            shapes::State::Shatter { .. } => shapes::shatter(self, &mut draw, relative, rotation),
            shapes::State::None => {
                let offset = glam::Vec3::new(self.model_offset[0], self.model_offset[1], 0.0);
                let center = relative + rotation * offset * draw.scale;
                let d0 = rotation * glam::Vec3::new(1.0, -1.0, 0.0) * (draw.scale * 0.5);
                let d1 = rotation * glam::Vec3::new(1.0, 1.0, 0.0) * (draw.scale * 0.5);
                let [u0, v0, u1, v1] = self.sprite_uv(rect);
                draw.face(
                    [center + d0, center + d1, center - d0, center - d1],
                    [[u1, v1], [u1, v0], [u0, v0], [u0, v1]],
                );
            }
        }
    }
}

/// One particle's quads, positions relative to the camera.
pub(super) struct Draw<'a> {
    pub rect: Rect,
    pub scale: f32,
    light: u32,
    color: u32,
    layer: u32,
    backface: bool,
    out: &'a mut Vec<Vertex>,
}

impl Draw<'_> {
    /// A quad wound anticlockwise from its front; the `backface` pipelines alone show the far side.
    pub fn face(&mut self, corners: [glam::Vec3; 4], uvs: [[f32; 2]; 4]) {
        if !self.backface {
            let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
            if normal.dot(corners[0]) >= 0.0 {
                return;
            }
        }
        for (pos, uv) in corners.into_iter().zip(uvs) {
            self.out.push(Vertex {
                normal: [0; 4],
                pos: pos.to_array(),
                uv,
                layer: self.layer,
                color: self.color,
                light: self.light,
                glint_uv: [0.0, 0.0],
            });
        }
    }
}

struct Camera {
    position: [f64; 3],
    y_rot: f32,
    x_rot: f32,
}

/// `ParticleEngine.add`
pub(super) fn add(particle: Particle) {
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if pending.len() < LIMIT {
        pending.push(particle);
    }
}

/// `ParticleSpawner.spawn` of a definition: components over its defaults, then the appearance.
pub(super) fn spawn_definition(
    game: &mut Game<'_>,
    pack: &Arc<Pack>,
    definition: &Definition,
    definition_id: Option<&str>,
    custom: &Components,
    context: Context,
    position: [f64; 3],
    speed: [f64; 3],
) {
    let components = definition.components.with(custom);
    let appearance = match components.appearance.as_ref().and_then(Option::as_ref) {
        Some(AppearanceRef::Id(id)) => pack.appearance(id),
        Some(AppearanceRef::Inline(a)) => a.clone(),
        None => match definition_id {
            Some(id) => pack.appearance(id),
            None => Arc::new(Appearance::missing("missing_appearance")),
        },
    };
    let particle =
        Particle::new(game, pack, &components, definition.behaviour, appearance, context, position, speed);
    add(particle);
}

/// `ParticleDefinitionManager.getOrFallback`, then `spawn`.
pub(super) fn spawn_by_id(
    game: &mut Game<'_>,
    pack: &Arc<Pack>,
    id: &str,
    custom: &Components,
    context: Context,
    position: [f64; 3],
    speed: [f64; 3],
) {
    match pack.definitions.get(id) {
        Some(definition) => {
            let definition = definition.clone();
            spawn_definition(game, pack, &definition, Some(id), custom, context, position, speed);
        }
        None => {
            pack.missing("particle definition", id);
            // `ParticleDefinition.FALLBACK`
            let fallback = Definition {
                components: Components {
                    appearance: Some(Some(AppearanceRef::Inline(Arc::new(Appearance::missing(
                        "missing_definition",
                    ))))),
                    ..Components::default()
                },
                behaviour: Behaviour::Simple,
            };
            spawn_definition(game, pack, &fallback, None, custom, context, position, speed);
        }
    }
}

/// The particle engine's tick.
pub(super) fn tick(game: &mut Game<'_>, pack: &Arc<Pack>) {
    let mut live = std::mem::take(&mut *PARTICLES.lock().unwrap_or_else(|e| e.into_inner()));
    for p in &mut live {
        p.tick(game, pack);
    }
    live.retain(|p| !p.removed);
    live.extend(std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner())));
    if live.len() > LIMIT {
        live.drain(..live.len() - LIMIT);
    }
    *PARTICLES.lock().unwrap_or_else(|e| e.into_inner()) = live;
}

/// The frame's quads, after the particle engine's.
pub(super) fn draw(game: &Game<'_>, position: [f64; 3], y_rot: f32, x_rot: f32, partial: f32, out: &mut Vec<Vertex>) {
    let camera = Camera { position, y_rot, x_rot };
    let live = PARTICLES.lock().unwrap_or_else(|e| e.into_inner());
    out.reserve(live.len() * 4);
    for p in live.iter() {
        let t = f64::from(partial);
        let scale = f64::from(lerp(partial, p.prev_scale, p.scale));
        let at: [f64; 3] = std::array::from_fn(|i| p.previous[i] + (p.position[i] - p.previous[i]) * t);
        let relative: [f32; 3] = std::array::from_fn(|i| (at[i] - position[i]) as f32);
        if let Some(frustum) = game.view_frustum.as_ref()
            && !frustum.intersects_sphere(glam::Vec3::from_array(relative), (scale * 2.0 + 0.05) as f32)
        {
            continue;
        }
        p.extract(game, &camera, partial, out);
    }
}
