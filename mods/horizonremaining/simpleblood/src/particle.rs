//! `particle/*.java`: how the mod's particles are born and move. The game's side of it (blocks,
//! light, quads) is `src/game/blood.rs`.

use std::collections::HashMap;
use std::sync::Arc;

use crate::config::{self, Config};
use crate::emit::{Kind, Spawn, State, thrown};
use crate::hit::{Blast, blast_push};
use crate::kinds::{BloodKind, GLOW_BIT, Rgb, giblet_for_blood, java_round};
use crate::mob::Landed;
use crate::surface::geom::Aabb;
use crate::surface::{Droplet, Hit, Landing, Surfaces, World};
use crate::vec::{Rng, V3, v3};

pub type Box3 = [f64; 6];

/// The blocks around a particle.
pub trait Level {
    /// `solidBoxes`: a block's collision boxes in the world, no higher than its outline.
    fn solids(&self, block: [i32; 3]) -> Vec<Box3>;
    /// `Entity.collideBoundingBox`
    fn collide(&self, bounds: Box3, motion: V3) -> V3;
    /// `is(Blocks.WATER)`
    fn water(&self, block: [i32; 3]) -> bool;
    /// `FluidTags.WATER`, waterlogged blocks too.
    fn in_water(&self, block: [i32; 3]) -> bool;
    fn in_lava(&self, block: [i32; 3]) -> bool;
    /// `ShaderPacks.inUse`
    fn shader_pack(&self) -> bool;
    fn air(&self, block: [i32; 3]) -> bool;
}

/// Sounds a particle makes (`BloodSounds`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cue {
    IntoWater,
    Fizzle,
    Sizzle,
    Piece(BloodKind),
    /// `landed`, of a drop from a body.
    Landed { puddle: bool, splash: bool },
    /// `drip`, of a drop from a block.
    Drip { puddle: bool },
    /// `plop`: a whole puddle of that many pixels fell.
    Plop(usize),
}

/// A flake or chip lying flat, for the next one to lie on.
#[derive(Clone, Copy)]
pub struct Lying {
    at: V3,
    lift: f64,
    size: f32,
    layer: i32,
    kind: BloodKind,
}

pub struct Tick<'a> {
    pub level: &'a dyn Level,
    pub world: &'a dyn World,
    pub surfaces: &'a mut Surfaces,
    /// The living, and the drops that met one of them.
    pub bodies: &'a [(i32, Aabb)],
    pub met: Vec<Landed>,
    pub rng: &'a mut dyn Rng,
    pub config: Arc<Config>,
    pub now: i64,
    pub blasts: &'a [Blast],
    pub lying: &'a mut HashMap<u64, Lying>,
    pub cues: Vec<(Cue, V3)>,
    /// Vanilla smoke: position and speed.
    pub smoke: Vec<(V3, V3)>,
    /// Drops that reached water: they become a cloud.
    pub clouds: Vec<(V3, V3, State)>,
    /// What giblets bleed.
    pub drops: Vec<(Kind, V3, V3, State)>,
}

/// `FlightSprites`: the drawn drop turns and lengthens with its flight.
#[derive(Debug)]
pub struct Flight {
    headings: i32,
    side_on: &'static [f64],
    screen: &'static [f64],
}

pub const SPRAY: Flight = Flight { headings: 8, side_on: &[0.35, 0.75], screen: &[0.06, 0.2] };
pub const STREAK: Flight =
    Flight { headings: 16, side_on: &[0.3, 0.5, 0.7, 0.82], screen: &[0.05, 0.12, 0.22, 0.34] };

impl Flight {
    /// `shown`: the heading and length drawn last, -1 at first.
    pub fn pick(&self, sx: f64, sy: f64, speed: f64, shown: &mut [i32; 2]) -> usize {
        if speed >= 3.0e-4 {
            let screen = (sx * sx + sy * sy).sqrt();
            let side_on = (screen / speed).min(1.0);
            if shown[1] < 0 {
                shown[1] = self.length(side_on, screen, 0.0);
            } else {
                let (longer, shorter) = (self.length(side_on, screen, 0.07), self.length(side_on, screen, -0.07));
                if longer > shown[1] {
                    shown[1] = longer;
                } else if shorter < shown[1] {
                    shown[1] = shorter;
                }
            }
            if screen > 1.0e-5 {
                let step = std::f64::consts::TAU / f64::from(self.headings);
                let angle = sy.atan2(sx);
                let off = angle - f64::from(shown[0]) * step;
                let off = (off - (off / std::f64::consts::TAU).round_ties_even() * std::f64::consts::TAU).abs();
                if shown[0] < 0 || off > step * 0.5 * 1.35 {
                    shown[0] = ((angle / step + 0.5).floor() as i32).rem_euclid(self.headings);
                }
            }
        }
        if shown[1] <= 0 || shown[0] < 0 { 0 } else { (1 + (shown[1] - 1) * self.headings + shown[0]) as usize }
    }
    fn length(&self, side_on: f64, screen: f64, bias: f64) -> i32 {
        let far = |l: &usize| side_on > self.side_on[*l] + bias && screen > self.screen[*l] * (1.0 + 2.0 * bias);
        (0..self.side_on.len()).rev().find(far).map_or(0, |l| l as i32 + 1)
    }
}

/// `Footprints.splashInWorld`: a drop off a foot; where it stains was reckoned before.
pub fn splashed(at: V3, vel: V3, colour: i32) -> Spawn {
    let state = State {
        colour: Rgb::hex(colour & 0xff_ffff),
        glows: colour & GLOW_BIT != 0,
        size: 0.55,
        exact: true,
        life_scale: 0.7,
        paints: false,
        vanishes: true,
        ..State::default()
    };
    Spawn { what: Kind::Spray, pos: at, vel, state, fog_scale: 1.0 }
}

/// `spawnDroplet` and `spawnMoving`: a drop that falls off a block.
pub fn droplet(d: &Droplet) -> Spawn {
    let state = State {
        colour: Rgb::hex(d.colour & 0xff_ffff),
        glows: d.colour & GLOW_BIT != 0,
        exact: d.velocity.is_some(),
        vanishes: d.vanishes,
        depth: 1,
        carried: d.carried,
        floor: d.floor,
        life_share: d.life_share,
        ..State::default()
    };
    Spawn { what: Kind::Drop, pos: d.at, vel: d.velocity.unwrap_or(v3(0.0, -0.02, 0.0)), state, fog_scale: 1.0 }
}

/// `MobBlood.fall`: a drop off a body, that moves as the body did.
pub fn dripped(at: V3, colour: i32, carry: Option<V3>) -> Spawn {
    let state = State {
        colour: Rgb::hex(colour & 0xff_ffff),
        glows: colour & GLOW_BIT != 0,
        exact: true,
        carry,
        depth: 1,
        carried: 1,
        ..State::default()
    };
    Spawn { what: Kind::Drop, pos: at + v3(0.0, -0.02, 0.0), vel: v3(0.0, -0.02, 0.0), state, fog_scale: 1.0 }
}

/// `SpriteSet.get(index, max)`
fn frame(index: i32, max: i32, count: usize) -> usize {
    (index * (count as i32 - 1) / max.max(1)).clamp(0, count as i32 - 1) as usize
}

impl Kind {
    /// The names of its sprites, numbered from 0, and how many there are.
    pub fn sprites(self) -> (&'static str, usize) {
        match self {
            Self::Drip | Self::Splash | Self::Spray => ("blood_spray", 17),
            Self::Streak => ("blood_streak", 65),
            Self::Drop => ("blood_drop", 1),
            Self::Fog => ("blood_fog", 8),
            Self::BoneChip => ("bone_chip", 16),
            Self::BoneDust => ("bone_dust", 8),
            Self::MetalFlake => ("metal_flake", 18),
            Self::WoodSplinter => ("wood_splinter", 16),
            Self::Ember => ("ember", 4),
            Self::SpiritSpark => ("spirit_spark", 6),
            Self::WindPuff => ("wind_puff", 8),
            Self::ArmorSpark => ("armor_spark", 4),
            Self::Mist => ("blood_mist", 4),
            Self::Giblet => ("giblet", 16),
            Self::Smoke => ("", 0),
        }
    }
}

#[derive(Debug)]
struct Blood {
    state: State,
    born: V3,
    flight: Option<&'static Flight>,
    shown: [i32; 2],
    draw_scale: f32,
    ghost: bool,
    stopped: bool,
    landed: bool,
    soak_from: Option<i32>,
    target: f32,
    late: Option<i64>,
    made_at: i64,
}

#[derive(Debug)]
struct Cloud {
    target: f32,
    alpha: f32,
    speed: f32,
}

#[derive(Debug)]
struct Piece {
    /// Liquid for a giblet, whose blood is `blood`.
    kind: BloodKind,
    blood: State,
    shape: i32,
    phase: f32,
    spin: f32,
    bounce: f32,
    last_frame: i32,
    glint: i32,
    resting: bool,
    rest_frame: i32,
    lift: f64,
    layer: i32,
    bounces: i32,
    touched: bool,
    lies_flat: bool,
}

#[derive(Debug)]
struct Ember {
    flicker: f32,
    resting: bool,
}

#[derive(Debug)]
enum Sort {
    Blood(Blood),
    Cloud(Cloud),
    Piece(Piece),
    Puff { wind: bool, alpha: f32 },
    Spark,
    Ember(Ember),
    ArmorSpark,
    Mist { full: f32 },
}

#[derive(Debug)]
pub struct Particle {
    pub id: u64,
    pub what: Kind,
    pub pos: V3,
    pub previous: V3,
    pub rgb: [f32; 3],
    pub alpha: f32,
    pub sprite: usize,
    pub removed: bool,
    /// Its speed, when it was born in water and leaves a cloud there.
    pub drowned: Option<V3>,
    /// Full bright.
    pub bright: bool,
    /// A piece lying on the ground: its rotation instead of the camera's, as x, y, z, w.
    pub flat: Option<[f32; 4]>,
    size: f32,
    vel: V3,
    bounds: Box3,
    width: f64,
    age: i32,
    lifetime: i32,
    on_ground: bool,
    /// `Particle.stoppedByCollision`: one without a `move` of its own does not move again.
    stuck: bool,
    base: [f32; 3],
    sort: Sort,
}

fn moved(b: Box3, d: V3) -> Box3 {
    std::array::from_fn(|i| b[i] + d.0[i % 3])
}

fn contains(b: &Box3, grow: f64, p: V3) -> bool {
    (0..3).all(|i| p.0[i] >= b[i] - grow && p.0[i] < b[i + 3] + grow)
}

/// `BloodParticle.clip`: how far a box goes along an axis before a solid.
fn clip(solids: &[Box3], b: &Box3, axis: usize, mut d: f64) -> f64 {
    const EPS: f64 = 1.0e-7;
    if d == 0.0 {
        return 0.0;
    }
    for s in solids {
        let beside = |i: usize| s[i + 3] > b[i] + EPS && s[i] < b[i + 3] - EPS;
        if !(0..3).filter(|i| *i != axis).all(beside) {
            continue;
        }
        if d > 0.0 && s[axis] >= b[axis + 3] - EPS {
            d = d.min(s[axis] - b[axis + 3]);
        } else if d < 0.0 && s[axis + 3] <= b[axis] + EPS {
            d = d.max(s[axis + 3] - b[axis]);
        }
    }
    if d > 0.0 { d.max(0.0) } else { d.min(0.0) }
}

fn lerp(k: f32, a: f32, b: f32) -> f32 {
    a + (b - a) * k
}

/// `DebrisPieceParticle.bleed`: what a giblet's drops are born with.
fn bled(blood: &State) -> State {
    State {
        colour: blood.colour,
        glows: blood.glows,
        paints: blood.paints,
        size: blood.size,
        mob_size: blood.mob_size,
        exact: true,
        ..State::default()
    }
}

impl Particle {
    /// The factories, after `Particle`'s own constructor with a speed.
    pub fn new(id: u64, spawn: &Spawn, now: i64, level: &dyn Level, rng: &mut dyn Rng) -> Self {
        let config = config::get();
        let state = spawn.state;
        let jitter = [0; 3].map(|_| (rng.double() * 2.0 - 1.0) * f64::from(0.4f32));
        let vel = spawn.vel + V3(jitter);
        let speed = (rng.double() + rng.double() + 1.0) * f64::from(0.15f32);
        let length = vel.length();
        let vel = vel * (1.0 / length * speed * f64::from(0.4f32)) + v3(0.0, f64::from(0.1f32), 0.0);
        let mut p = Self {
            id,
            what: spawn.what,
            pos: spawn.pos,
            previous: spawn.pos,
            rgb: state.colour.0,
            alpha: 1.0,
            sprite: 0,
            removed: false,
            drowned: None,
            bright: false,
            flat: None,
            size: 0.0,
            vel,
            bounds: [0.0; 6],
            width: 0.2,
            age: 0,
            lifetime: 0,
            on_ground: false,
            stuck: false,
            base: state.colour.0,
            sort: Sort::Spark,
        };
        p.set_size(0.2);
        match spawn.what {
            Kind::Drip | Kind::Splash | Kind::Streak | Kind::Spray | Kind::Drop => p.blood(spawn, now, &config, level, rng),
            Kind::Fog => p.cloud(spawn, &config, level, rng),
            Kind::BoneChip | Kind::MetalFlake | Kind::WoodSplinter | Kind::Giblet => p.piece(spawn, &config, rng),
            Kind::BoneDust | Kind::WindPuff => p.puff(spawn, &config, rng),
            Kind::SpiritSpark => p.spark(spawn, &config, rng),
            Kind::Ember => p.ember(spawn, &config, rng),
            Kind::ArmorSpark => p.armour_spark(spawn, rng),
            Kind::Mist => p.mist(spawn, &config, rng),
            Kind::Smoke => p.removed = true,
        }
        p
    }

    fn set_pos(&mut self, pos: V3) {
        self.pos = pos;
        self.set_size(self.width);
    }

    /// `setSize`: all of the mod's are as high as wide.
    fn set_size(&mut self, width: f64) {
        self.width = width;
        let (V3([x, y, z]), half) = (self.pos, width / 2.0);
        self.bounds = [x - half, y, z - half, x + half, y + width, z + half];
    }

    fn shift(&mut self, d: V3) {
        self.bounds = moved(self.bounds, d);
        let b = self.bounds;
        self.pos = v3((b[0] + b[3]) / 2.0, b[1], (b[2] + b[5]) / 2.0);
    }

    // ---- being born ----

    fn blood(&mut self, spawn: &Spawn, now: i64, config: &Config, level: &dyn Level, rng: &mut dyn Rng) {
        let state = spawn.state;
        let carry = state.carry.unwrap_or_default();
        self.vel = if state.exact { spawn.vel } else { self.vel * f64::from(state.speed_scale) };
        let throw = |v: V3| if state.thrown { thrown(v, state.throw) } else { v };
        self.vel = throw(self.vel) + carry;
        let life = 40 + (rng.float() * 20.0) as i32 - 10;
        self.lifetime = (life as f32 * config.particle_lifetime_multiplier() * state.life_scale) as i32;
        self.alpha = 0.95;
        self.bright = state.glows || state.kind == BloodKind::Ember;
        let scale = 0.08 + rng.float() * 0.08;
        let sized = state.size * state.mob_size;
        let grown = match spawn.what {
            Kind::Streak | Kind::Spray => sized,
            Kind::Drop => 1.0,
            _ => config.particle_size_multiplier(),
        };
        self.size = scale * grown * sized;
        let mut blood = Blood {
            state,
            born: self.pos,
            flight: Some(&SPRAY).filter(|_| state.streaks),
            shown: [-1; 2],
            draw_scale: 0.5,
            ghost: false,
            stopped: false,
            landed: false,
            soak_from: None,
            target: self.size,
            late: None,
            made_at: now,
        };
        let block = self.pos.block();
        let water = level.water(block)
            && (state.fog && config.underwater.transform_to_fog || state.melts);
        // born in water, it leaves a cloud there as well
        self.drowned = Some(self.vel).filter(|_| water && state.fog && config.underwater.transform_to_fog);
        if spawn.what == Kind::Streak {
            self.vel = throw(spawn.vel) + carry;
            self.size = (0.34 + rng.float() * 0.16) * sized * config.chunky_streak_scale();
            self.lifetime = 36 + rng.int(12);
            blood.flight = Some(&STREAK).filter(|_| state.streaks);
            blood.draw_scale = 1.0;
            self.set_size(f64::from(0.05f32));
        } else if spawn.what == Kind::Spray {
            self.vel = spawn.vel;
            self.size = 0.25 * sized.clamp(0.6, 1.3);
            self.alpha = 1.0;
            self.lifetime = 70 + rng.int(20);
            blood.flight = Some(&SPRAY);
            blood.draw_scale = 1.0;
            self.set_size(f64::from(0.02f32));
        } else if spawn.what == Kind::Drop {
            let across = if state.exact { 1.0 } else { 0.0 };
            self.vel = v3(spawn.vel.x() * across, spawn.vel.y(), spawn.vel.z() * across) + carry;
            self.size = 0.25;
            self.alpha = 1.0;
            self.lifetime = 200;
            blood.flight = None;
            blood.draw_scale = 1.0;
            self.set_size(f64::from(0.02f32));
        } else if water {
            self.lifetime = 0;
        }
        self.sort = Sort::Blood(blood);
    }

    fn cloud(&mut self, spawn: &Spawn, config: &Config, level: &dyn Level, rng: &mut dyn Rng) {
        let glows = spawn.state.glows;
        let speed = 0.7 + rng.float() * 0.6;
        let life = 120 + rng.int(20) - 10;
        let merged = spawn.fog_scale;
        self.lifetime = (life as f32 * config.fog_lifetime_multiplier() * (1.0 + (merged - 1.0) * 0.3)) as i32;
        if glows {
            self.rgb = self.rgb.map(|c| c + (1.0 - c) * 0.35);
        }
        let shaders = !glows && level.shader_pack();
        if shaders {
            self.rgb = self.rgb.map(|c| (c * 1.7).min(1.0));
        }
        self.bright = glows;
        let target = (0.22 + rng.float() * (0.5 - 0.22)) * config.fog_size_multiplier() * merged;
        let depth = depth(level, self.pos);
        self.size = target * depth_scale(depth) * 0.6;
        let density = if glows {
            1.6 * config.kinds.glow_cloud_opacity as f32 / 100.0
        } else if shaders {
            2.4 * config.underwater.shader_cloud_opacity as f32 / 100.0
        } else {
            1.0
        };
        let alpha = (0.25 * config.fog_opacity_multiplier() * density).min(0.85);
        self.alpha = alpha * (depth / 0.15).min(1.0);
        let slow = f64::from(0.05f32);
        let mut drift = || f64::from((rng.float() - 0.5) * 0.02);
        let (x, z) = (drift(), drift());
        self.vel = spawn.vel * slow + v3(x, f64::from(-0.008f32), z);
        self.sort = Sort::Cloud(Cloud { target, alpha, speed });
    }

    /// `particleLifetimeMultiplier * pieceLifetimeMultiplier * nextLifeScale`
    fn piece_life(config: &Config, state: &State) -> f32 {
        config.particle_lifetime_multiplier() * config.kinds.piece_lifetime_multiplier() * state.life_scale
    }

    fn piece(&mut self, spawn: &Spawn, config: &Config, rng: &mut dyn Rng) {
        let state = spawn.state;
        let kind = match spawn.what {
            Kind::MetalFlake => BloodKind::Metal,
            Kind::WoodSplinter => BloodKind::Wood,
            Kind::Giblet => BloodKind::Liquid,
            _ => BloodKind::Bone,
        };
        let (metal, wood) = (kind == BloodKind::Metal, kind == BloodKind::Wood);
        let gib = kind == BloodKind::Liquid;
        let lies_flat = if gib { rng.coin() } else { kind != BloodKind::Bone };
        if state.exact {
            self.vel = spawn.vel;
        } else {
            self.vel = self.vel + v3(0.0, 0.04 + f64::from(rng.float()) * 0.05, 0.0);
        }
        let shape = rng.int(if metal { 3 } else { 4 });
        let phase = rng.int(if metal { 8 } else { 4 }) as f32;
        let (low, range) = if metal {
            (0.55, 0.6)
        } else if wood {
            (0.4, 0.45)
        } else if gib {
            (0.25, 0.35)
        } else {
            (0.3, 0.4)
        };
        let spin = (low + rng.float() * range) * if rng.coin() { 1.0 } else { -1.0 };
        let life = (if metal { 70 } else if gib { 140 } else { 60 }) + rng.int(30);
        self.lifetime = ((life as f32 * Self::piece_life(config, &state)) as i32).max(10);
        let size = config.piece_size_multiplier() * state.size * state.mob_size;
        self.size = if gib { 0.17 } else if metal || wood { 0.10 } else { 0.09 } * (1.0 + rng.float() * 0.3) * size;
        self.set_size(f64::from(0.08f32));
        if wood {
            let bark = Rgb::hex(0x4a3e34).0;
            self.rgb = std::array::from_fn(|i| self.rgb[i] * 0.45 + bark[i] * 0.55);
        } else if gib {
            let blood = Rgb(self.rgb).to_rgb();
            self.rgb = Rgb::hex(if state.piece < 0 { giblet_for_blood(blood) } else { state.piece }).0;
        }
        self.base = self.rgb;
        self.sort = Sort::Piece(Piece {
            kind,
            blood: state,
            shape,
            phase,
            spin,
            bounce: if metal { 0.3 } else if wood { 0.36 } else if gib { 0.15 } else { 0.42 },
            last_frame: -1,
            glint: 0,
            resting: false,
            rest_frame: 0,
            lift: 0.0,
            layer: 0,
            bounces: 0,
            touched: false,
            lies_flat,
        });
        self.piece_sprite(config, rng);
    }

    fn puff(&mut self, spawn: &Spawn, config: &Config, rng: &mut dyn Rng) {
        let wind = spawn.what == Kind::WindPuff;
        if spawn.state.exact {
            self.vel = spawn.vel * f64::from(0.35f32);
        } else {
            let k = if wind { 0.6 } else { 0.45 };
            let V3([x, y, z]) = self.vel;
            self.vel = v3(x * k, y * 0.3 + if wind { 0.03 } else { 0.012 }, z * k);
        }
        let life = if wind { 12 + rng.int(6) } else { 14 + rng.int(8) };
        self.lifetime = ((life as f32 * config.particle_lifetime_multiplier()) as i32).max(8);
        let size = config.piece_size_multiplier() * spawn.state.size * spawn.state.mob_size;
        self.size = if wind { 0.24 } else { 0.30 } * (1.0 + rng.float() * 0.2) * size;
        self.set_size(f64::from(0.1f32));
        let shade = 0.94 + rng.float() * 0.1;
        self.rgb = self.rgb.map(|c| (c * shade).min(1.0));
        let thickness = if wind { config.kinds.wind_opacity } else { config.kinds.bone_dust_opacity };
        self.alpha = (if wind { 0.75 } else { 0.6 } * thickness as f32 / 100.0).min(1.0);
        self.sort = Sort::Puff { wind, alpha: self.alpha };
    }

    fn spark(&mut self, spawn: &Spawn, config: &Config, rng: &mut dyn Rng) {
        if spawn.state.exact {
            self.vel = spawn.vel * 0.4;
        } else {
            let V3([x, y, z]) = self.vel;
            self.vel = v3(x * 0.5, y * 0.3 + 0.03, z * 0.5);
        }
        let life = (12 + rng.int(10)) as f32;
        let life = life * config.particle_lifetime_multiplier() * config.kinds.piece_lifetime_multiplier();
        self.lifetime = (life as i32).max(6);
        self.size = 0.11 * (1.0 + rng.float() * 0.4) * config.piece_size_multiplier() * spawn.state.size * spawn.state.mob_size;
        self.set_size(f64::from(0.05f32));
        self.rgb = self.rgb.map(|c| c + (1.0 - c) * 0.3);
        self.bright = true;
    }

    fn ember(&mut self, spawn: &Spawn, config: &Config, rng: &mut dyn Rng) {
        if spawn.state.exact {
            self.vel = spawn.vel;
        } else {
            let V3([x, y, z]) = self.vel;
            self.vel = v3(x * 1.2, y + 0.05 + f64::from(rng.float()) * 0.06, z * 1.2);
        }
        let life = (30 + rng.int(25)) as f32 * Self::piece_life(config, &spawn.state);
        self.lifetime = (life as i32).max(10);
        self.size = 0.08 * (1.0 + rng.float() * 0.35) * config.piece_size_multiplier() * spawn.state.size * spawn.state.mob_size;
        self.set_size(f64::from(0.05f32));
        self.sprite = rng.int(4) as usize;
        self.bright = true;
        self.sort = Sort::Ember(Ember { flicker: 1.0, resting: false });
        self.ember_colour(0.0, 1.0);
    }

    // ---- a tick ----

    pub fn tick(&mut self, t: &mut Tick<'_>) {
        let mut sort = std::mem::replace(&mut self.sort, Sort::Spark);
        match &mut sort {
            Sort::Blood(blood) => self.tick_blood(blood, t),
            Sort::Cloud(cloud) => self.tick_cloud(cloud, t),
            Sort::Piece(piece) => self.tick_piece(piece, t),
            Sort::Puff { wind, alpha } => self.tick_puff(*wind, *alpha, t),
            Sort::Spark => self.tick_spark(t),
            Sort::Ember(ember) => self.tick_ember(ember, t),
            Sort::ArmorSpark => self.tick_armour_spark(t),
            Sort::Mist { full } => self.tick_mist(*full, t),
        }
        self.sort = sort;
        if let Sort::Piece(_) = self.sort
            && !self.removed
        {
            self.piece_sprite(&t.config, t.rng);
        }
        if self.removed {
            t.lying.remove(&self.id);
        }
    }

    /// The start of a tick; false when its life is over.
    fn grows(&mut self) -> bool {
        self.previous = self.pos;
        let age = self.age;
        self.age += 1;
        self.removed = age >= self.lifetime;
        !self.removed
    }

    /// `Entity.collideBoundingBox`, then the axes that were stopped lose their speed. `own`: with the `move` of pieces and
    /// embers, which stops at a ceiling and never sticks as `Particle.move` does.
    fn slide(&mut self, t: &Tick<'_>, own: bool) {
        if self.stuck {
            return;
        }
        let want = self.vel;
        let mut d = want;
        if d != V3::default() && d.length_sqr() < 10000.0 {
            d = t.level.collide(self.bounds, d);
        }
        if d != V3::default() {
            self.shift(d);
        }
        self.stuck = !own && want.y().abs() >= 1.0e-5 && d.y().abs() < 1.0e-5;
        self.on_ground = want.y() != d.y() && want.y() < 0.0;
        if own && want.y() != d.y() && want.y() > 0.0 {
            self.vel.0[1] = 0.0;
        }
        for i in [0, 2] {
            if want.0[i] != d.0[i] {
                self.vel.0[i] = 0.0;
            }
        }
    }

    /// `BloodParticle.isInWater`
    fn touches_water(&self, level: &dyn Level) -> bool {
        let block = self.pos.block();
        if level.water(block) || level.water((self.pos + self.vel).block()) {
            return true;
        }
        [0, 2].into_iter().any(|i| {
            let inside = self.pos.0[i] - f64::from(block[i]);
            let mut beside = block;
            beside[i] += if inside < 0.1 {
                -1
            } else if inside > 0.9 {
                1
            } else {
                return false;
            };
            level.water(beside)
        })
    }

    fn inside_block(&self, level: &dyn Level) -> bool {
        level.solids(self.pos.block()).iter().any(|b| contains(b, 0.002, self.pos))
    }

    /// `BloodParticle.move`
    fn move_blood(&mut self, blood: &mut Blood, level: &dyn Level) {
        if blood.stopped {
            return;
        }
        let want = self.vel;
        let mut d = want;
        if d != V3::default() && d.length_sqr() < 10000.0 {
            let mut b = self.bounds;
            let swept: Box3 = std::array::from_fn(|i| {
                let by = d.0[i % 3];
                if i < 3 { b[i] + by.min(0.0) - 1.0e-7 } else { b[i] + by.max(0.0) + 1.0e-7 }
            });
            let block: [i32; 6] = std::array::from_fn(|i| swept[i].floor() as i32);
            let mut solids = Vec::new();
            for x in block[0]..=block[3] {
                for y in block[1] - 1..=block[4] {
                    for z in block[2]..=block[5] {
                        solids.extend(level.solids([x, y, z]).into_iter().filter(|s| {
                            (0..3).all(|i| s[i] < swept[i + 3] && s[i + 3] > swept[i])
                        }));
                    }
                }
            }
            let order = if d.x().abs() < d.z().abs() { [1, 2, 0] } else { [1, 0, 2] };
            for axis in order {
                d.0[axis] = clip(&solids, &b, axis, d.0[axis]);
                let mut step = V3::default();
                step.0[axis] = d.0[axis];
                b = moved(b, step);
            }
        }
        if d != V3::default() {
            self.shift(d);
        }
        if want.y().abs() >= 1.0e-5 && d.y().abs() < 1.0e-5 {
            blood.stopped = true;
        }
        self.on_ground = want.y() != d.y() && want.y() < 0.0;
        for i in [0, 2] {
            if want.0[i] != d.0[i] {
                self.vel.0[i] = 0.0;
            }
        }
    }

    /// `tickBlood`
    fn tick_blood(&mut self, blood: &mut Blood, t: &mut Tick<'_>) {
        let state = blood.state;
        let fog = state.fog && t.config.underwater.transform_to_fog;
        let liquid = state.kind == BloodKind::Liquid;
        let first = state.depth == 0;
        let may = t.config.surfaces.enabled && state.paints;
        let paints = may && state.kind.paints_surfaces();
        if !state.melts && fog && self.touches_water(t.level) {
            if self.age > 0 && first {
                t.cues.push((Cue::IntoWater, self.pos));
            }
            t.clouds.push((self.pos, self.vel, state));
            self.removed = true;
            return;
        }
        if liquid && may && !state.vanishes && t.surfaces.shapes.in_cauldron_water(t.world, self.pos) {
            if self.age > 0 && first {
                t.cues.push((Cue::IntoWater, self.pos));
            }
            t.surfaces.into_cauldron(t.world, self.pos, Rgb(self.base).to_rgb());
            self.removed = true;
            return;
        }
        if liquid && t.config.surfaces.heat_dries && t.level.in_lava(self.pos.block()) {
            t.cues.push((Cue::Sizzle, self.pos));
            t.smoke.push((self.pos + v3(0.0, 0.1, 0.0), v3(0.0, 0.03, 0.0)));
            self.removed = true;
            return;
        }
        if state.melts && self.touches_water(t.level) {
            if state.kind == BloodKind::Ember {
                t.cues.push((Cue::Fizzle, self.pos));
            }
            self.removed = true;
            return;
        }
        let (from, want) = (self.pos, self.vel);
        if self.age == 0 && !blood.ghost && self.inside_block(t.level) {
            blood.ghost = true;
        }
        if !self.grows() {
            return;
        }
        if blood.ghost {
            self.set_pos(self.pos + self.vel);
            if paints && self.deposit(&state, from, want, false, t) {
                self.removed = true;
                return;
            }
            blood.ghost = self.inside_block(t.level);
        } else {
            self.move_blood(blood, t.level);
            if self.on_ground {
                self.vel.0[0] *= f64::from(0.7f32);
                self.vel.0[2] *= f64::from(0.7f32);
            }
        }
        if self.pos.y() < state.floor {
            self.removed = true;
            return;
        }
        // blood on bodies does not need blood on blocks
        let stains = state.paints && state.kind.paints_surfaces();
        if first && stains && crate::mob::catches_drops(&t.config) && self.lands_on_body(blood, from, t) {
            self.removed = true;
            return;
        }
        self.vel.0[1] -= f64::from(0.04 * t.config.particle_gravity_multiplier());
        let late = *blood.late.get_or_insert_with(|| (t.now - blood.made_at - 1).clamp(0, 40));
        for blast in t.blasts.iter().filter(|_| !state.calm) {
            let age = t.now - late - blast.tick;
            let away = self.pos - blast.centre;
            let distance = away.length();
            if (0..8).contains(&age) && distance >= 1.0e-3 && distance <= f64::from(blast.radius) * 2.0 {
                let push = f64::from(blast_push(distance, f64::from(blast.radius)));
                self.vel = self.vel + away * (0.3 * push * (1.0 - age as f64 / 8.0) / distance);
            }
        }
        let mut drag = (1.0 - (1.0 - 0.98) * t.config.particle_drag_multiplier()).max(0.0);
        if !fog && self.touches_water(t.level) {
            drag = 0.70;
        }
        self.vel = self.vel * f64::from(drag);
        let blocked = (0..3).any(|i| (self.pos.0[i] - from.0[i] - want.0[i]).abs() > 1.0e-6);
        if !blocked
            && !blood.landed
            && paints
            && !state.vanishes
            && self.meets_thin(t)
            && self.deposit(&state, from, want, false, t)
        {
            self.removed = true;
            return;
        }
        if blocked && state.vanishes {
            self.removed = true;
            return;
        }
        if blocked && !blood.landed {
            if paints && self.deposit(&state, from, want, true, t) {
                self.removed = true;
                return;
            }
            if paints && self.phantom_contact(from, want, t) {
                blood.ghost = true;
                blood.stopped = false;
                self.vel = want;
                self.set_pos(from + want);
                return;
            }
            if self.on_ground {
                blood.landed = true;
                self.vel = V3::default();
                if paints {
                    blood.soak_from.get_or_insert(self.age);
                }
            }
        }
        if blood.landed && self.age % 10 == 0 && t.level.air((self.pos - v3(0.0, 0.1, 0.0)).block()) {
            blood.landed = false;
            blood.stopped = false;
            self.vel.0[1] = -0.1;
        }
        if blood.landed && self.size < blood.target {
            self.size += (blood.target - self.size) * 0.15;
        }
        if let Some(from) = blood.soak_from {
            let left = 1.0 - (self.age - from) as f32 / 6.0;
            self.removed = left <= 0.0;
            self.alpha = self.alpha.min(0.95 * left);
            return;
        }
        let left = 1.0 - self.age as f32 / self.lifetime as f32;
        if left < 0.25 {
            self.alpha = 0.95 * (left / 0.25);
        }
    }

    /// `landsOnBody`, `stains`: it meets a mob or a player on its way, not the one it comes from.
    fn lands_on_body(&self, blood: &Blood, from: V3, t: &mut Tick<'_>) -> bool {
        let to = self.pos;
        if !(from + to).length_sqr().is_finite() {
            return true;
        }
        if from.distance_sqr(to) > 16.0 * 16.0 {
            return false;
        }
        let path = Aabb {
            min: std::array::from_fn(|i| from.0[i].min(to.0[i])),
            max: std::array::from_fn(|i| from.0[i].max(to.0[i])),
        }
        .inflate(0.05);
        for (id, bounds) in t.bodies.iter().filter(|(_, b)| b.intersects(&path)) {
            if bounds.inflate(0.3).contains(blood.born) {
                continue;
            }
            let met = bounds.clip(from, to).map(|(share, _)| from + (to - from) * share);
            if met.is_none() && !bounds.contains(to) {
                continue;
            }
            let d = to - from;
            let colour = match Rgb(self.base).cut() {
                0 => 0x01_0101,
                rgb => rgb,
            };
            t.met.push(Landed {
                id: *id,
                at: met.unwrap_or(to),
                dir: if d.length_sqr() < 1.0e-8 { v3(0.0, -1.0, 0.0) } else { d.normalize() },
                colour: if blood.state.glows { colour | GLOW_BIT } else { colour },
                size: if self.what == Kind::Splash { 1.2 } else { 0.8 },
                carried: blood.state.carried,
            });
            return true;
        }
        false
    }

    // ---- landing ----

    /// Did it come to a block that blood lies on though it stops nothing, or slopes?
    fn meets_thin(&self, t: &Tick<'_>) -> bool {
        let (w, shapes, here) = (t.world, &t.surfaces.shapes, self.pos.block());
        let state = w.state(here);
        if w.info(state).air {
            let below = w.state([here[0], here[1] - 1, here[2]]);
            return shapes.hand_drawn(w, below)
                || shapes.tilted(w, below)
                || shapes.hand_drawn(w, w.state([here[0], here[1] + 1, here[2]]));
        }
        if shapes.hand_drawn(w, state) || shapes.tilted(w, state) {
            return true;
        }
        w.collision(state, here).is_empty() && shapes.is_cross(w, state) && !shapes.sways(w, state)
    }

    /// `depositOnSurface`
    fn deposit(&self, state: &State, from: V3, want: V3, touching: bool, t: &mut Tick<'_>) -> bool {
        if state.clears != t.surfaces.clears {
            return true;
        }
        let len = want.length();
        let (dir, len) = if len < 1.0e-6 { (v3(0.0, -1.0, 0.0), 1.0) } else { (want, len) };
        let to = from + dir * ((len + self.width + 0.05) / len);
        let trace = |a: V3, b: V3| t.surfaces.shapes.trace(t.world, a, b);
        let mut hit = trace(from, to);
        if hit.is_none() && self.on_ground {
            hit = trace(self.pos + v3(0.0, 0.05, 0.0), self.pos - v3(0.0, 0.2, 0.0));
        }
        if hit.is_none() && touching {
            hit = self.trace_to_contact(t);
        }
        let Some(hit) = hit else { return false };
        let glow = if state.glows { GLOW_BIT } else { 0 };
        let colour = Rgb(self.base).cut() | glow;
        let powder = state.kind == BloodKind::Powder;
        let pixels = if state.carried > 0 { state.carried } else { self.stain(state, t) };
        let landing = t.surfaces.deposit_aged(t.world, &hit, colour, pixels, Some(want), powder, state.life_share);
        self.landed_sound(state, &hit, landing, t);
        landing != Landing::Nothing
    }
    /// How many pixels it paints.
    fn stain(&self, state: &State, t: &mut Tick<'_>) -> i32 {
        let amount = t.config.surface_amount();
        let by_size = matches!(self.what, Kind::Drip | Kind::Splash);
        let mut base = if by_size {
            1.5 + t.rng.float() * 1.4
        } else {
            (1 + t.rng.int(2) + i32::from(self.size > 0.22)) as f32
        };
        if matches!(self.what, Kind::Splash | Kind::Streak) {
            base += (2 + t.rng.int(2)) as f32;
        }
        if by_size {
            let ratio = self.size / t.config.reference_drop_size();
            base *= (ratio * ratio).clamp(0.3, 4.0);
        }
        if state.kind == BloodKind::Powder {
            base = (1 + t.rng.int(2)) as f32;
        }
        let area = if t.config.surfaces.resolution >= 16 { 3.0 } else { 1.0 };
        let landing = if self.what == Kind::Streak { 2.4 } else { 1.0 };
        let pixels = java_round(base * amount * area * landing).max(i32::from(amount > 0.0));
        if state.depth > 0 { (pixels - state.depth).max(1) } else { pixels }
    }
    fn landed_sound(&self, state: &State, hit: &Hit, landing: Landing, t: &mut Tick<'_>) {
        let puddle = landing == Landing::Puddle;
        if landing == Landing::Nothing {
            return;
        }
        if state.depth > 0 {
            t.cues.push((Cue::Drip { puddle }, hit.point));
        } else if state.kind == BloodKind::Liquid {
            let splash = matches!(self.what, Kind::Splash | Kind::Streak);
            t.cues.push((Cue::Landed { puddle, splash }, hit.point));
        }
    }

    /// `phantomContact`: a collision box where nothing is drawn.
    fn phantom_contact(&self, from: V3, want: V3, t: &Tick<'_>) -> bool {
        let seen = |p: V3| t.surfaces.shapes.visible_solid_at(t.world, p);
        let len = want.length();
        if len > 1.0e-6 {
            let c = from + want * ((len + 0.03) / len);
            if t.level.solids(c.block()).iter().any(|b| contains(b, 0.002, c)) {
                return !seen(c);
            }
        }
        self.contact_point(t.level).is_some_and(|p| !seen(p))
    }
    fn trace_to_contact(&self, t: &Tick<'_>) -> Option<Hit> {
        let end = self.contact_point(t.level)?;
        let to_end = end - self.pos;
        let up = v3(0.0, 0.1, 0.0);
        let (from, to) = if to_end.length_sqr() < 1.0e-8 {
            (self.pos + up, self.pos - up)
        } else {
            let dir = to_end.normalize();
            (end - dir * 0.15, end + dir * 0.02)
        };
        t.surfaces.shapes.trace(t.world, from, to)
    }
    /// Just inside the solid nearest to it.
    fn contact_point(&self, level: &dyn Level) -> Option<V3> {
        let near = Aabb::new(self.bounds).inflate(0.05);
        let (low, high) = (V3(near.min).block(), V3(near.max).block());
        let mut best: Option<(f64, V3, V3)> = None;
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    for solid in level.solids([x, y, z]) {
                        let b = Aabb::new(solid);
                        if !b.intersects(&near) {
                            continue;
                        }
                        let q = V3(std::array::from_fn(|i| self.pos.0[i].min(b.max[i]).max(b.min[i])));
                        let d = q.distance_sqr(self.pos);
                        if best.is_none_or(|(far, ..)| d < far) {
                            best = Some((d, q, b.center()));
                        }
                    }
                }
            }
        }
        let (d, q, middle) = best?;
        if d < 1.0e-8 {
            return Some(self.pos);
        }
        let inward = middle - q;
        Some(if inward.length_sqr() < 1.0e-8 { q } else { q + inward.normalize() * 0.02 })
    }

    /// `drift`
    fn tick_cloud(&mut self, cloud: &Cloud, t: &mut Tick<'_>) {
        if self.age >= self.lifetime {
            self.removed = true;
            return;
        }
        let share = self.age as f32 / self.lifetime as f32;
        let faded = ((share - 0.65) / 0.35).max(0.0);
        self.alpha = cloud.alpha * (1.0 - faded * faded);
        let V3([x, y, z]) = self.vel;
        let mut drift = [x * f64::from(0.97f32), z * f64::from(0.97f32)];
        for strength in [0.008, 0.002] {
            for axis in &mut drift {
                *axis += f64::from((t.rng.float() - 0.5) * strength);
            }
        }
        self.vel = v3(drift[0], y * f64::from(0.99f32) - f64::from(0.0005f32), drift[1]);
        if self.grows() {
            self.slide(t, false);
            self.vel = self.vel * f64::from(0.98f32);
            if self.on_ground {
                self.vel.0[0] *= f64::from(0.7f32);
                self.vel.0[2] *= f64::from(0.7f32);
            }
        }
        let depth = depth(t.level, self.pos);
        self.alpha *= (depth / 0.15).min(1.0);
        let grown = if share < 0.85 {
            let f = share / 0.85 - 1.0;
            0.6 + 0.4 * (f * f * f + 1.0)
        } else {
            1.0
        };
        self.size = cloud.target * depth_scale(depth) * grown;
        let progress = self.age as f32 / self.lifetime as f32 * cloud.speed;
        self.sprite = ((progress * 8.0) as usize).min(7);
    }

    fn tick_puff(&mut self, wind: bool, alpha: f32, t: &mut Tick<'_>) {
        if !self.grows() {
            return;
        }
        if t.level.in_water(self.pos.block()) {
            self.removed = true;
            return;
        }
        let rise = if wind { 0.0015f32 } else { -0.0016 } * t.config.particle_gravity_multiplier();
        self.vel.0[1] += f64::from(rise);
        self.slide(t, false);
        self.vel = self.vel * f64::from(if wind { 0.9f32 } else { 0.86 });
        self.sprite = frame(self.age, self.lifetime, 8);
        let left = 1.0 - self.age as f32 / self.lifetime as f32;
        if left < 0.3 {
            self.alpha = alpha * (left / 0.3).max(0.0);
        }
    }

    fn tick_spark(&mut self, t: &mut Tick<'_>) {
        if !self.grows() {
            return;
        }
        self.vel.0[1] += 0.002 * f64::from(t.config.particle_gravity_multiplier());
        self.shift(self.vel);
        self.vel = self.vel * 0.9;
        self.sprite = frame(self.age, self.lifetime, 6);
    }

    /// `ArmorSparkParticle`
    fn armour_spark(&mut self, spawn: &Spawn, rng: &mut dyn Rng) {
        self.vel = spawn.vel;
        self.lifetime = 5 + rng.int(6);
        self.size = 0.05 * (0.8 + rng.float() * 0.4);
        self.set_size(f64::from(0.02f32));
        self.rgb = [1.0, 0.97, 0.75];
        self.bright = true;
        self.sort = Sort::ArmorSpark;
    }

    fn tick_armour_spark(&mut self, t: &mut Tick<'_>) {
        let landed = self.on_ground;
        if !self.grows() || landed {
            self.removed = true;
            return;
        }
        self.vel.0[1] -= f64::from(0.035 * t.config.particle_gravity_multiplier());
        self.slide(t, false);
        if t.level.in_water(self.pos.block()) {
            t.cues.push((Cue::Fizzle, self.pos));
            self.removed = true;
            return;
        }
        self.vel = self.vel * 0.9;
        let life = self.age as f32 / self.lifetime as f32;
        self.rgb = [1.0, 0.97 - 0.42 * life, 0.75 - 0.62 * life];
        self.alpha = if life > 0.7 { 1.0 - (life - 0.7) / 0.3 } else { 1.0 };
        self.sprite = frame(self.age, self.lifetime, 4);
    }

    /// `BloodMistParticle`
    fn mist(&mut self, spawn: &Spawn, config: &Config, rng: &mut dyn Rng) {
        self.sprite = rng.int(4) as usize;
        self.vel = spawn.vel;
        self.lifetime = (((25 + rng.int(15)) as f32 * config.particle_lifetime_multiplier()) as i32).max(8);
        let full = spawn.fog_scale * 0.5 * (0.85 + rng.float() * 0.3);
        self.size = full * 0.7;
        self.set_size(f64::from(0.1f32));
        let shade = 0.92 + rng.float() * 0.12;
        self.rgb = self.rgb.map(|c| (c * shade).min(1.0));
        self.alpha = 0.6;
        self.sort = Sort::Mist { full };
    }

    fn tick_mist(&mut self, full: f32, t: &mut Tick<'_>) {
        if !self.grows() {
            return;
        }
        if t.level.in_water(self.pos.block()) {
            self.removed = true;
            return;
        }
        self.vel.0[1] -= f64::from(0.0003 * t.config.particle_gravity_multiplier());
        self.slide(t, false);
        self.vel = self.vel * f64::from(0.82f32);
        let life = self.age as f32 / self.lifetime as f32;
        self.size = full * (0.7 + 0.3 * life.sqrt());
        self.alpha = if life < 0.5 { 0.6 } else { 0.6 * (1.0 - (life - 0.5) / 0.5) };
    }

    fn tick_ember(&mut self, ember: &mut Ember, t: &mut Tick<'_>) {
        if !self.grows() {
            if self.bright && t.rng.int(4) == 0 {
                t.smoke.push((self.pos + v3(0.0, 0.05, 0.0), v3(0.0, 0.02, 0.0)));
            }
            return;
        }
        if t.level.in_water(self.pos.block()) {
            if self.bright {
                t.cues.push((Cue::Fizzle, self.pos));
            }
            self.removed = true;
            return;
        }
        if !ember.resting {
            self.vel.0[1] -= f64::from(0.022 * t.config.particle_gravity_multiplier());
            let want = self.vel.y();
            self.slide(t, true);
            self.vel = self.vel * 0.96;
            if self.on_ground && want < -0.08 {
                self.vel = v3(self.vel.x() * 0.5, -want * 0.25, self.vel.z() * 0.5);
            } else if self.on_ground {
                ember.resting = true;
                self.vel = V3::default();
            } else if self.pos == self.previous && want <= 0.0 {
                ember.resting = true;
            }
        }
        let share = self.age as f32 / self.lifetime as f32;
        self.bright = share < 0.82;
        if self.bright && self.age % 2 == 0 {
            self.sprite = (self.sprite + 1 + t.rng.int(3) as usize) % 4;
            ember.flicker = 0.8 + t.rng.float() * 0.2;
        } else if !self.bright {
            ember.flicker = 1.0;
        }
        self.ember_colour(share, ember.flicker);
        if share > 0.9 {
            self.alpha = ((1.0 - share) / 0.1).max(0.0);
        }
    }

    /// `colourFor`
    fn ember_colour(&mut self, share: f32, flicker: f32) {
        const HOT: [f32; 3] = [1.0, 0.95, 0.7];
        const GLOW: [f32; 3] = [0.55, 0.12, 0.05];
        const ASH: [f32; 3] = [0.27, 0.23, 0.2];
        let base = self.base;
        let (a, b, k) = if share < 0.15 {
            (base, HOT, 0.65 * (1.0 - share / 0.15))
        } else if share < 0.55 {
            (base, base, 0.0)
        } else if share < 0.8 {
            (base, GLOW, (share - 0.55) / 0.25)
        } else {
            (GLOW, ASH, ((share - 0.8) / 0.1).min(1.0))
        };
        self.rgb = std::array::from_fn(|i| lerp(k, a[i], b[i]) * flicker);
    }

    /// `tickPiece`
    fn tick_piece(&mut self, piece: &mut Piece, t: &mut Tick<'_>) {
        if !self.grows() {
            return;
        }
        if piece.resting {
            let under = (self.pos - v3(0.0, piece.lift + 0.05, 0.0)).block();
            if self.age % 10 == 0 && t.level.solids(under).is_empty() {
                piece.resting = false;
                piece.layer = 0;
                self.flat = None;
                t.lying.remove(&self.id);
                self.set_pos(self.pos - v3(0.0, piece.lift, 0.0));
                piece.lift = 0.0;
                self.vel.0[1] = -0.05;
            }
        } else {
            let metal = piece.kind == BloodKind::Metal;
            let water = t.level.in_water(self.pos.block());
            let pull = if water { 0.007f32 } else { 0.045 };
            self.vel.0[1] -= f64::from(pull * t.config.particle_gravity_multiplier());
            if water {
                self.vel.0[1] = self.vel.y().max(-0.06);
            }
            let want = self.vel;
            self.slide(t, true);
            for i in [0, 2] {
                if self.vel.0[i] == 0.0 && want.0[i] != 0.0 {
                    self.vel.0[i] = -want.0[i] * 0.3;
                }
            }
            let thin = if metal { 0.04 } else { 0.02 } * t.config.particle_drag_multiplier();
            let drag = if water { 0.75 } else { (1.0 - thin).max(0.0) };
            self.vel = self.vel * f64::from(drag);
            let trails = piece.kind == BloodKind::Liquid && t.config.gore.giblet_trails;
            let blood = bled(&piece.blood);
            if trails && !self.on_ground && self.age % 3 == 0 {
                t.drops.push((Kind::Drip, self.pos, v3(self.vel.x() * 0.3, -0.15, self.vel.z() * 0.3), blood));
            }
            if self.on_ground {
                if !piece.touched {
                    piece.touched = true;
                    if !water {
                        t.cues.push((Cue::Piece(piece.kind), self.pos));
                    }
                    if trails {
                        t.drops.push((Kind::Drip, self.pos, v3(0.0, -0.1, 0.0), blood));
                        for _ in 0..2 {
                            let a = t.rng.double() * std::f64::consts::TAU;
                            let out = 0.04 + t.rng.double() * 0.05;
                            let vel = v3(a.cos() * out, 0.1 + t.rng.double() * 0.06, a.sin() * out);
                            t.drops.push((Kind::Splash, self.pos, vel, blood));
                        }
                    }
                }
                if !water && want.y() < -0.07 && piece.bounces < 2 {
                    let up = -want.y() * f64::from(piece.bounce);
                    self.vel = v3(self.vel.x() * 0.6, up, self.vel.z() * 0.6);
                    piece.spin *= 0.6;
                    piece.bounces += 1;
                } else {
                    self.settle(piece, t);
                }
            } else if self.pos == self.previous && want != V3::default() && want.y() <= 0.0 {
                self.settle(piece, t);
            }
            if !piece.resting {
                piece.phase += piece.spin * (self.vel.length() * 6.0 + 0.2).min(1.0) as f32;
            }
        }
        let left = 1.0 - self.age as f32 / self.lifetime as f32;
        if left < 0.25 {
            self.alpha = (left / 0.25).max(0.0);
        }
    }

    fn settle(&mut self, piece: &mut Piece, t: &mut Tick<'_>) {
        piece.resting = true;
        self.vel = V3::default();
        if piece.kind == BloodKind::Metal {
            piece.rest_frame = if t.rng.int(3) == 0 { 5 } else { 0 };
        }
        if !self.on_ground {
            return;
        }
        if piece.lies_flat {
            let turn = (t.rng.int(4) as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            // `rotationY(turn)`, then `rotateX(-90 degrees)`.
            let half = std::f32::consts::FRAC_1_SQRT_2;
            let mut lie = [-half * turn.1, half * turn.0, half * turn.0, half * turn.1];
            let mut tilt_lift = 0.0;
            if let Some(under) = self.under(piece, t) {
                piece.layer = (under.layer + 1).min(4);
                let (mut dx, mut dz) = (self.pos.x() - under.at.x(), self.pos.z() - under.at.z());
                let mut length = dx.hypot(dz);
                if length < 1.0e-4 {
                    let a = t.rng.double() * std::f64::consts::TAU;
                    (dx, dz, length) = (a.cos(), a.sin(), 1.0);
                }
                let tilt = ((10 + t.rng.int(9)) as f32).to_radians();
                let (sin, cos) = (-tilt / 2.0).sin_cos();
                let q = [-(dz / length) as f32 * sin, 0.0, (dx / length) as f32 * sin, cos];
                lie = quat_mul(q, lie);
                tilt_lift = self.size * 0.6 * tilt.sin();
            }
            self.flat = Some(lie);
            piece.lift = f64::from(0.008 + t.rng.float() * 0.006 + piece.layer as f32 * 0.012 + tilt_lift);
        } else {
            piece.lift = f64::from(self.size * 0.3);
        }
        self.set_pos(self.pos + v3(0.0, piece.lift, 0.0));
        self.previous = self.pos;
        if piece.lies_flat {
            let (at, lift, size) = (self.pos, piece.lift, self.size);
            t.lying.insert(self.id, Lying { at, lift, size, layer: piece.layer, kind: piece.kind });
        }
    }

    /// `flakeUnder`
    fn under(&self, piece: &Piece, t: &Tick<'_>) -> Option<Lying> {
        let near = |o: &&Lying| {
            let (dx, dz) = (self.pos.x() - o.at.x(), self.pos.z() - o.at.z());
            let reach = f64::from(self.size + o.size) * 0.6;
            o.kind == piece.kind && dx * dx + dz * dz <= reach * reach && (self.pos.y() - (o.at.y() - o.lift)).abs() <= 0.1
        };
        t.lying.values().filter(near).max_by_key(|o| o.layer).copied()
    }

    /// `pickSprite`
    fn piece_sprite(&mut self, config: &Config, rng: &mut dyn Rng) {
        const TUMBLE: [i32; 8] = [0, 2, 3, 4, 5, 4, 3, 2];
        let Sort::Piece(piece) = &mut self.sort else { return };
        let step = piece.phase.floor() as i32;
        if piece.kind != BloodKind::Metal {
            self.sprite = (piece.shape * 4 + step.rem_euclid(4)) as usize;
            return;
        }
        let glints = config.kinds.metal_glint;
        let now = if piece.resting { piece.rest_frame } else { TUMBLE[step.rem_euclid(8) as usize] };
        if !piece.resting {
            if glints && now == 0 && piece.last_frame != 0 && rng.float() < 0.4 {
                piece.glint = 2;
            }
        } else if glints && now == 0 && piece.glint == 0 && rng.int(90) == 0 {
            piece.glint = 3;
        }
        piece.last_frame = now;
        let glint = now == 0 && piece.glint > 0;
        piece.glint = (piece.glint - 1).max(0);
        let shine = if glint { 0.6 } else if now == 0 { 0.12 } else { 0.0 };
        self.rgb = self.base.map(|c| c + (1.0 - c) * shine);
        self.sprite = (piece.shape * 6 + if glint { 1 } else { now }) as usize;
    }

    // ---- being drawn ----

    /// `getQuadSize`
    pub fn quad_size(&self) -> f32 {
        if let Sort::Blood(blood) = &self.sort { self.size * blood.draw_scale } else { self.size }
    }

    /// `alignToFlight`, with the camera's right and up.
    pub fn align(&mut self, right: V3, up: V3) {
        let Sort::Blood(Blood { flight: Some(flight), shown, .. }) = &mut self.sort else { return };
        let dot = |a: V3| (0..3).map(|i| a.0[i] * self.vel.0[i]).sum::<f64>();
        if self.vel.length_sqr() >= 1.0e-7 {
            self.sprite = flight.pick(dot(right), dot(up), self.vel.length(), shown);
        }
    }
}

fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// `calculateSubmersionDepth`
fn depth(level: &dyn Level, at: V3) -> f32 {
    let [x, y, z] = at.block();
    if !level.water([x, y, z]) {
        return 0.0;
    }
    (0..=4).find(|up| !level.water([x, y + up, z])).map_or(4.0, |up| (f64::from(y + up) - at.y()).max(0.0) as f32)
}

/// `getScaleFactorForDepth`
fn depth_scale(depth: f32) -> f32 {
    if depth < 0.3 {
        0.1 + depth / 0.3 * 0.2
    } else if depth < 1.0 {
        0.3 + (depth - 0.3) / 0.7 * 0.7
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emit::tests::Lcg;
    use crate::surface::blocks::{Info, Lid, Moving, Quad, Sprite};

    /// Stone below y 64, and water above it when `wet`.
    struct Floor {
        wet: bool,
    }
    impl Level for Floor {
        fn solids(&self, [x, y, z]: [i32; 3]) -> Vec<Box3> {
            let [x, y, z] = [x, y, z].map(f64::from);
            if y < 64.0 { vec![[x, y, z, x + 1.0, y + 1.0, z + 1.0]] } else { Vec::new() }
        }
        fn collide(&self, b: Box3, d: V3) -> V3 {
            v3(d.x(), d.y().max(64.0 - b[1]), d.z())
        }
        fn water(&self, [_, y, _]: [i32; 3]) -> bool {
            self.wet && (64..70).contains(&y)
        }
        fn in_water(&self, block: [i32; 3]) -> bool {
            self.water(block)
        }
        fn shader_pack(&self) -> bool {
            false
        }
        fn in_lava(&self, _: [i32; 3]) -> bool {
            false
        }
        fn air(&self, [_, y, _]: [i32; 3]) -> bool {
            y >= 64
        }
    }

    impl World for Floor {
        fn state(&self, [_, y, _]: [i32; 3]) -> u32 {
            u32::from(y < 64)
        }
        fn info(&self, state: u32) -> Arc<Info> {
            Arc::new(Info { id: "minecraft:stone".into(), air: state == 0, ..Info::default() })
        }
        fn outline(&self, state: u32, _: [i32; 3]) -> Vec<Aabb> {
            if state == 0 { Vec::new() } else { vec![Aabb::CUBE] }
        }
        fn collision(&self, state: u32, pos: [i32; 3]) -> Vec<Aabb> {
            self.outline(state, pos)
        }
        fn quads(&self, _: u32) -> Vec<Quad> {
            Vec::new()
        }
        fn sprite(&self, _: u32) -> Option<Arc<Sprite>> {
            None
        }
        fn particle_sprite(&self, _: u32) -> Option<u32> {
            None
        }
        fn texture(&self, _: &str) -> Option<Sprite> {
            None
        }
        fn offset(&self, _: u32, _: [i32; 3]) -> V3 {
            V3::default()
        }
        fn loaded(&self, _: [i32; 2]) -> bool {
            true
        }
        fn fluid(&self, _: [i32; 3]) -> Option<f64> {
            None
        }
        fn raining_at(&self, _: [i32; 3]) -> bool {
            false
        }
        fn lid(&self, _: [i32; 3], _: f32) -> Option<Lid> {
            None
        }
        fn moving(&self, _: [i32; 3]) -> Option<Moving> {
            None
        }
        fn time(&self) -> i64 {
            0
        }
        fn player(&self) -> Option<V3> {
            None
        }
        fn shaders(&self) -> bool {
            false
        }
    }

    /// Runs one particle to its end: its ticks, the lowest it came, and what it left.
    fn run(what: Kind, kind: BloodKind, wet: bool) -> (i32, f64, usize, Vec<Cue>) {
        run_on(what, kind, wet, &mut Surfaces::default())
    }
    fn run_on(what: Kind, kind: BloodKind, wet: bool, surfaces: &mut Surfaces) -> (i32, f64, usize, Vec<Cue>) {
        let (level, mut rng, mut lying) = (Floor { wet }, Lcg(9), HashMap::new());
        let state = State { kind, ..State::default() };
        let spawn = Spawn { what, pos: v3(0.5, 65.5, 0.5), vel: V3::default(), state, fog_scale: 1.0 };
        let mut p = Particle::new(1, &spawn, 0, &level, &mut rng);
        let (mut ticks, mut low, mut clouds, mut cues) = (0, f64::MAX, 0, Vec::new());
        while !p.removed && ticks < 1000 {
            let mut t = Tick {
                level: &level,
                world: &level,
                surfaces: &mut *surfaces,
                bodies: &[],
                met: Vec::new(),
                rng: &mut rng,
                config: config::get(),
                now: i64::from(ticks),
                blasts: &[],
                lying: &mut lying,
                cues: Vec::new(),
                smoke: Vec::new(),
                clouds: Vec::new(),
                drops: Vec::new(),
            };
            p.tick(&mut t);
            clouds += t.clouds.len();
            cues.extend(t.cues.iter().map(|c| c.0));
            assert!(p.sprite < what.sprites().1 && p.pos.0.iter().all(|c| c.is_finite()));
            ticks += 1;
            low = low.min(p.pos.y());
        }
        assert!(lying.is_empty());
        (ticks, low, clouds, cues)
    }

    #[test]
    fn a_drop_lands_and_soaks_in() {
        let (ticks, low, clouds, _) = run(Kind::Drip, BloodKind::Liquid, false);
        assert!((low - 64.0).abs() < 1e-6 && ticks < 30 && clouds == 0, "{ticks} {low}");
    }

    #[test]
    fn a_drop_stains_the_ground_it_falls_on() {
        for what in [Kind::Drip, Kind::Splash, Kind::Streak, Kind::Drop] {
            let mut surfaces = Surfaces::default();
            surfaces.s = config::get().surfaces.clone();
            let (ticks, ..) = run_on(what, BloodKind::Liquid, false, &mut surfaces);
            let pixels: i32 = surfaces.tiles.values().map(|t| t.count).sum();
            assert!(ticks < 60 && pixels > 0, "{what:?} {ticks} {pixels}");
            for _ in 0..200 {
                surfaces.tick(&Floor { wet: false }, false);
            }
            assert!(surfaces.effects.iter().any(|e| matches!(e, crate::surface::Effect::Upload { .. })));
        }
    }

    #[test]
    fn a_drop_in_water_becomes_a_cloud() {
        assert_eq!(run(Kind::Splash, BloodKind::Liquid, true).2, 1);
    }

    #[test]
    fn pieces_come_to_rest_on_the_ground() {
        for (what, kind) in [
            (Kind::BoneChip, BloodKind::Bone),
            (Kind::MetalFlake, BloodKind::Metal),
            (Kind::WoodSplinter, BloodKind::Wood),
        ] {
            let (ticks, low, _, cues) = run(what, kind, false);
            assert!(low >= 64.0 && ticks >= 60 && cues == [Cue::Piece(kind)], "{what:?} {ticks} {low} {cues:?}");
        }
    }

    #[test]
    fn the_light_ones_fade() {
        for what in [Kind::Fog, Kind::BoneDust, Kind::WindPuff, Kind::SpiritSpark, Kind::Ember] {
            let (ticks, low, _, _) = run(what, BloodKind::Ember, false);
            assert!(ticks < 200 && low >= 63.9, "{what:?} {ticks} {low}");
        }
        assert_eq!(run(Kind::Ember, BloodKind::Ember, true).3, [Cue::Fizzle]);
    }
}
