//! `PreviewScene.java`: the little scene beside a setting that shows what it does.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use super::blocks::{Info, Lid, Moving, Quad, Sprite, World};
use super::footprints::{self, Ground, LEG_SWING, Tread};
use super::geom::{Aabb, Dir, beside};
use super::tile::{CanvasTile, FOREVER_BIT, Id, clamp_pixel};
use super::{Atlas, Effect, Surfaces};
use crate::body::{Body, SHOWN_KIND, Who};
use crate::config::{self, Config};
use crate::emit::{self, Burst, Emitter, Kind as Particle, Part, Spawn, Stain};
use crate::gui::pages::{Aspect, Figure, Scene as Kind};
use crate::hit::{Attacker, HitContext, Living, Source, Weapon};
use crate::kinds::{BloodKind, giblet_for_blood, java_round};
use crate::mob::coat::{Coat, Splat};
use crate::mob::face::{Face, When};
use crate::vec::{JRandom, Rng, V3, v3};

const STONE_BRICKS: u32 = 1;
const COBBLESTONE: u32 = 2;
const OAK_PLANKS: u32 = 3;
/// The blocks' textures under `textures/`, by their state here.
pub const TEXTURES: [&str; 3] = ["block/stone_bricks", "block/cobblestone", "block/oak_planks"];

static PICTURES: Mutex<[Option<Arc<Sprite>>; 3]> = Mutex::new([None, None, None]);

/// The game hands over what `TEXTURES` look like.
pub fn set_pictures(pictures: [Option<Arc<Sprite>>; 3]) {
    *PICTURES.lock().unwrap_or_else(PoisonError::into_inner) = pictures;
}

/// The blocks of the scene as a world.
#[derive(Default)]
struct Stage {
    blocks: Vec<([i32; 3], u32)>,
}

impl Stage {
    fn has(&self, pos: [i32; 3]) -> bool {
        self.blocks.iter().any(|b| b.0 == pos)
    }
    /// The block under a place on the floor, if its top is free.
    fn floor(&self, at: V3) -> Option<[i32; 3]> {
        let pos = [at.x().floor() as i32, 0, at.z().floor() as i32];
        (self.has(pos) && !self.has(beside(pos, Dir::Up))).then_some(pos)
    }
}

impl World for Stage {
    fn state(&self, pos: [i32; 3]) -> u32 {
        self.blocks.iter().find(|b| b.0 == pos).map_or(0, |b| b.1)
    }
    fn info(&self, state: u32) -> Arc<Info> {
        let id = match state {
            0 => "minecraft:air",
            COBBLESTONE => "minecraft:cobblestone",
            OAK_PLANKS => "minecraft:oak_planks",
            _ => "minecraft:stone_bricks",
        };
        Arc::new(Info { id: id.into(), air: state == 0, ..Info::default() })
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
    fn sprite(&self, sprite: u32) -> Option<Arc<Sprite>> {
        let pictures = PICTURES.lock().unwrap_or_else(PoisonError::into_inner);
        pictures.get(sprite.checked_sub(1)? as usize)?.clone()
    }
    fn particle_sprite(&self, state: u32) -> Option<u32> {
        (state != 0).then_some(state)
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

const DRIP: i32 = 0;
const SPLASH: i32 = 1;
pub const STREAK: i32 = 2;
pub const DROP: i32 = 3;
const SPRAY: i32 = 4;

#[derive(Clone, Debug)]
pub struct Drop {
    pub at: V3,
    pub vel: V3,
    age: i32,
    life: i32,
    pub size: f32,
    pub tone: f32,
    pub kind: i32,
    single: bool,
    pub shown: [i32; 2],
    powder: bool,
    pub colour: i32,
}

#[derive(Clone, Debug)]
pub struct Fog {
    pub at: V3,
    vel: V3,
    pub age: i32,
    pub life: i32,
    pub size: f32,
    pub alpha: f32,
    pub sprite: i32,
    pub colour: i32,
}

#[derive(Clone, Debug, Default)]
pub struct Mob {
    pub present: bool,
    pub at: V3,
    pub yaw: f32,
    pub hurt_ticks: i32,
    pub age: i32,
    pub swing: f32,
    pub amount: f32,
    walking: bool,
    pub armored: bool,
    pub death_ticks: i32,
    vel: V3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Spark,
    Flake,
    Giblet,
    Chip,
    Dust,
    Splinter,
    Ember,
    Spirit,
    Wind,
}

#[derive(Clone, Debug)]
pub struct Piece {
    pub at: V3,
    vel: V3,
    sort: Sort,
    age: i32,
    life: i32,
    shape: i32,
    rest_frame: i32,
    pub size: f32,
    gravity: f64,
    drag: f64,
    colour: i32,
    blood: i32,
    pub resting: bool,
    collides: bool,
    glints: bool,
    alpha_scale: f32,
}

const TUMBLE: [i32; 8] = [0, 2, 3, 4, 5, 4, 3, 2];

fn lerp(a: i32, b: i32, t: f32) -> i32 {
    let t = t.clamp(0.0, 1.0);
    [16, 8, 0].iter().fold(0, |out, shift| {
        let c = |v: i32| (v >> shift & 0xff) as f32;
        out | java_round(c(a) + (c(b) - c(a)) * t) << shift
    })
}

impl Piece {
    fn share(&self) -> f32 {
        self.age as f32 / self.life.max(1) as f32
    }
    /// Its picture under `textures/particle/`.
    pub fn texture(&self) -> String {
        let step = |n: i32| (self.age * n / self.life.max(1)).min(n - 1);
        let turn = |every: i32| if self.resting { self.rest_frame } else { self.age / every % 4 };
        let shape = self.shape;
        match self.sort {
            Sort::Spark => format!("armor_spark_{}", step(4)),
            Sort::Flake => {
                let frame = if self.resting { self.rest_frame } else { TUMBLE[(self.age / 2 % 8) as usize] };
                format!("metal_flake_{shape}_{frame}")
            }
            Sort::Chip => format!("bone_chip_{shape}_{}", turn(2)),
            Sort::Dust => format!("bone_dust_{}", step(8)),
            Sort::Splinter => format!("wood_splinter_{shape}_{}", turn(2)),
            Sort::Ember => format!("ember_{}", turn(2)),
            Sort::Spirit => format!("spirit_spark_{}", step(6)),
            Sort::Wind => format!("wind_puff_{}", step(8)),
            Sort::Giblet => format!("giblet_{shape}_{}", turn(3)),
        }
    }
    pub fn tint(&self) -> i32 {
        let t = self.share();
        match self.sort {
            Sort::Spark => {
                let (g, b) = (java_round(255.0 * (0.97 - 0.42 * t)), java_round(255.0 * (0.75 - 0.62 * t)));
                0xFF_0000 | g << 8 | b
            }
            Sort::Ember if t < 0.25 => lerp(0xFF_F2B3, self.colour, t / 0.25),
            Sort::Ember if t < 0.65 => lerp(self.colour, 0x8C_1F0D, (t - 0.25) / 0.4),
            Sort::Ember => lerp(0x8C_1F0D, 0x45_3A33, ((t - 0.65) / 0.2).min(1.0)),
            Sort::Flake if self.glints => {
                let face = if self.resting { self.rest_frame == 0 } else { TUMBLE[(self.age / 2 % 8) as usize] == 0 };
                let now = if self.resting { self.age % 30 < 3 } else { self.age / 2 % 3 == 0 };
                if face && now { lerp(self.colour, 0xFF_FFFF, 0.6) } else { self.colour }
            }
            _ => self.colour,
        }
    }
    pub fn alpha(&self) -> i32 {
        let (left, t) = (self.life - self.age, self.share());
        match self.sort {
            Sort::Spark if t > 0.7 => java_round(255.0 * (1.0 - (t - 0.7) / 0.3)),
            Sort::Spark => 255,
            Sort::Dust | Sort::Wind => {
                let fade = if t < 0.6 { 0.8 } else { 0.8 * (1.0 - (t - 0.6) / 0.4) };
                java_round(255.0 * self.alpha_scale * fade)
            }
            _ if left < 15 => java_round(255.0 * left as f32 / 15.0),
            _ => 255,
        }
    }
    pub fn bright(&self) -> bool {
        matches!(self.sort, Sort::Spark | Sort::Spirit)
            || self.sort == Sort::Ember && (self.age as f32) < self.life as f32 * 0.8
    }
}

/// What a slot of the canvas shows.
#[derive(Debug, Default)]
pub struct Picture {
    pub w: i32,
    pub h: i32,
    pub rgba: Vec<u8>,
}

/// `PreviewCoat`
struct Body0 {
    coat: Coat,
    rng: JRandom,
    now: i32,
    atlas: Atlas,
    pictures: HashMap<i32, Picture>,
}

impl Body0 {
    fn new(colour: i32) -> Self {
        Self {
            coat: Coat::new(colour),
            rng: JRandom::seeded(11),
            now: 0,
            atlas: Atlas::default(),
            pictures: HashMap::new(),
        }
    }
    fn hit(&mut self, at: V3, dir: V3, weapon: Weapon, size: f32, colour: i32) {
        let colour = if colour == 0 { 0x01_0101 } else { colour };
        let splat = Splat { at, dir, weapon, size, units: 3, made: self.now, colour, drop: false, carried: 0 };
        self.coat.pending.push(splat);
    }
    fn tick(&mut self, lifetime: i32, opacity: f32) {
        self.now += 1;
        let now = self.now;
        self.coat.bleed(When { now, lifetime }, &mut self.rng);
        self.coat.age(now, &mut self.atlas);
        for (key, canvas) in &mut self.coat.faces {
            if !(canvas.dirty || canvas.slot < 0 || (i64::from(now) + *key as i64) % 20 == 0) {
                continue;
            }
            if let Some(Effect::Upload { slot, w, h, rgba }) = canvas.refresh(&mut self.atlas, now, opacity) {
                self.pictures.insert(slot, Picture { w, h, rgba });
            }
        }
    }
}

struct Pool {
    middle: V3,
    outline: Vec<V3>,
    bled: i32,
}

const HIT_AT: i32 = 8;
const LIFETIME_DIVISOR: i32 = 4;
const WALK_FROM: f64 = -1.55;
const WALK_TO: f64 = 2.55;
const WALK_SPEED: f64 = 0.08;
const TURN_TICKS: i32 = 14;
const DAMAGE: f32 = 6.0;
const MAX_HEALTH: f32 = 20.0;
const RESIN: i32 = 0xE0_7A2E;
const OTHER_BLOOD: i32 = 0x2F_B8C4;
const WATER_TOP: f64 = 4.0;
const WEAPONS: [(Weapon, &str); 6] = [
    (Weapon::Blade, "a_sword"),
    (Weapon::Axe, "an_axe"),
    (Weapon::Mace, "a_mace"),
    (Weapon::Arrow, "an_arrow"),
    (Weapon::Spear, "a_spear"),
    (Weapon::Other, "a_fist"),
];
const COAT_WEAPONS: [Weapon; 5] = [Weapon::Blade, Weapon::Mace, Weapon::Axe, Weapon::Arrow, Weapon::Spear];
const DOWN: V3 = v3(0.0, -1.0, 0.0);

/// `timeLapse`
fn severity() -> f32 {
    (0.6 * (DAMAGE / 20.0).min(1.0) + 0.4 * (DAMAGE / MAX_HEALTH).min(1.0)).min(1.0)
}
fn time_lapse(seconds: i32) -> i32 {
    let f = (f64::from(seconds.clamp(5, 600)) / 5.0).ln() / 120f64.ln();
    (40.0 + f * 360.0 + 0.5).floor() as i32
}

/// `faceOf`: the side of a block something came in by.
fn face_of(pos: [i32; 3], p: V3, v: V3) -> Dir {
    let l = p - V3::of(pos);
    let eps = 0.02;
    let sides = [
        (Dir::Up, 1.0 - l.y(), -v.y()),
        (Dir::Down, l.y(), v.y()),
        (Dir::West, l.x(), v.x()),
        (Dir::East, 1.0 - l.x(), -v.x()),
        (Dir::North, l.z(), v.z()),
        (Dir::South, 1.0 - l.z(), -v.z()),
    ];
    if let Some(side) = sides.iter().find(|s| s.1 <= eps && s.2 > 0.0) {
        return side.0;
    }
    let mut best = sides[0];
    for i in [1, 4, 5, 2, 3] {
        if sides[i].1 < best.1 {
            best = sides[i];
        }
    }
    best.0
}

/// A caption's key under `simpleblood.preview.`, and what goes into it.
pub enum Caption {
    Plain(Vec<&'static str>),
    Lasted(&'static str, i32, i32),
}

pub struct Preview {
    pub kind: Kind,
    pub colour: i32,
    pub config: Option<Arc<Config>>,
    pub figure: Figure,
    pub weapon: Option<(Weapon, Option<String>)>,
    pub mob: Mob,
    /// The way to who looks on.
    pub camera: V3,
    pub drops: Vec<Drop>,
    pub fogs: Vec<Fog>,
    pub pieces: Vec<Piece>,
    pub rain: Vec<V3>,
    rng: JRandom,
    /// The level's own random numbers, for the real spawners.
    level_rng: JRandom,
    stage: Stage,
    s: Surfaces,
    pictures: HashMap<i32, Picture>,
    blood: Option<BloodKind>,
    real_kind: Option<BloodKind>,
    real_burst: Option<Burst>,
    now: i32,
    loop_tick: i32,
    show: Vec<Aspect>,
    /// Without a world there is no zombie to hit: the scenes make their blood themselves (`actor() == null`).
    pub in_world: bool,
    /// Volume and pitch of the clanks to play (`clank`).
    pub clanks: Vec<(f32, f32)>,
    signature: Vec<i64>,
    burst_ticks: i32,
    burst_left: i32,
    burst_share: f32,
    wound_height: f64,
    throwing: bool,
    speed_scale: f64,
    weapon_shown: Option<usize>,
    on_armor: bool,
    coat: Option<Body0>,
    coat_blow: usize,
    pool: Option<Pool>,
    walk_dir: f64,
    turn: (i32, f32, f32),
    last_step: Option<i32>,
    foot_wet: f64,
    puddle_laid: bool,
}

impl Preview {
    pub fn new(kind: Kind) -> Self {
        let camera = v3(0.55, 0.42, 0.72).normalize();
        let mut blocks = Vec::new();
        let length = if kind == Kind::Footprints { 2 } else { 1 };
        for x in -1..=1 {
            for z in -length..=length {
                blocks.push(([x, 0, z], STONE_BRICKS));
            }
        }
        match kind {
            Kind::Hit | Kind::Death | Kind::Weapons | Kind::Glow => blocks.push(([-1, 1, -1], COBBLESTONE)),
            Kind::Puddle | Kind::Rain | Kind::Drying => blocks.push(([0, 1, -1], OAK_PLANKS)),
            _ => {}
        }
        let mob = Mob {
            yaw: camera.x().atan2(camera.z()) as f32,
            walking: kind == Kind::Footprints,
            armored: kind == Kind::Armor,
            ..Mob::default()
        };
        let mut out = Self {
            kind,
            colour: 0x66_0303,
            config: None,
            figure: Figure::Zombie,
            weapon: None,
            mob,
            camera,
            drops: Vec::new(),
            fogs: Vec::new(),
            pieces: Vec::new(),
            rain: Vec::new(),
            rng: JRandom::seeded(5),
            level_rng: JRandom::new(),
            stage: Stage { blocks },
            s: Surfaces::default(),
            pictures: HashMap::new(),
            blood: None,
            real_kind: None,
            real_burst: None,
            now: 0,
            loop_tick: 0,
            show: vec![Aspect::Drips, Aspect::Splash, Aspect::Directional, Aspect::Sweep, Aspect::Exit, Aspect::LowHealth],
            in_world: true,
            clanks: Vec::new(),
            signature: Vec::new(),
            burst_ticks: 0,
            burst_left: 0,
            burst_share: 1.0,
            wound_height: 1.15,
            throwing: false,
            speed_scale: 1.0,
            weapon_shown: None,
            on_armor: false,
            coat: None,
            coat_blow: COAT_WEAPONS.len() - 1,
            pool: None,
            walk_dir: 1.0,
            turn: (0, 0.0, 0.0),
            last_step: None,
            foot_wet: 0.0,
            puddle_laid: false,
        };
        out.restart();
        out
    }

    // ---- what the drawing asks ----

    pub fn blocks(&self) -> impl Iterator<Item = ([i32; 3], usize)> {
        self.stage.blocks.iter().map(|b| (b.0, b.1 as usize - 1))
    }
    pub fn has_block(&self, pos: [i32; 3]) -> bool {
        self.stage.has(pos)
    }
    pub fn has_water(&self) -> bool {
        self.kind == Kind::Water
    }
    pub fn dark(&self) -> bool {
        self.kind == Kind::Glow
    }
    pub fn blood_glows(&self) -> bool {
        self.kind == Kind::Glow && self.cfg().kinds.glow
    }
    pub fn tiles(&self) -> impl Iterator<Item = (&CanvasTile, &Picture)> {
        let drawn = self.s.tiles.values().filter(|t| t.slot >= 0 && !t.is_empty());
        drawn.filter_map(|t| Some((t, self.pictures.get(&t.slot)?)))
    }
    fn blocks_only(&self) -> bool {
        matches!(self.kind, Kind::Puddle | Kind::Water | Kind::Rain | Kind::Drying | Kind::Mix)
    }
    fn cfg(&self) -> Arc<Config> {
        self.config.clone().unwrap_or_else(config::get)
    }

    // ---- the row beside it ----

    pub fn bleeds(&mut self, kind: Option<BloodKind>) {
        if kind != self.blood {
            self.blood = kind;
            self.restart();
        }
    }
    pub fn show(&mut self, aspects: &[Aspect]) {
        if self.show != aspects {
            self.show = aspects.to_vec();
            self.drops.clear();
            self.trigger();
        }
    }
    fn shows(&self, a: Aspect) -> bool {
        self.kind != Kind::Hit || self.show.contains(&a)
    }
    pub fn trigger(&mut self) {
        match self.kind {
            Kind::Death => {
                if self.mob.present && self.mob.death_ticks == 0 {
                    self.loop_tick = HIT_AT - 1;
                }
            }
            Kind::Rain | Kind::Drying => self.loop_tick = 0,
            Kind::Drip if self.loop_tick > HIT_AT => self.mob.hurt_ticks = 6,
            Kind::Drip => self.loop_tick = HIT_AT - 1,
            Kind::Puddle | Kind::Footprints | Kind::Mix => {}
            _ => {
                self.loop_tick = HIT_AT - 1;
                (self.burst_ticks, self.burst_left) = (0, 0);
            }
        }
    }
    fn signature(&self) -> Vec<i64> {
        let c = self.cfg();
        let (p, h, d, s, u, g, k, m) =
            (&c.particles, &c.hit_burst, &c.directional, &c.surfaces, &c.underwater, &c.gore, &c.kinds, &c.mob_coat);
        let mode = s.highlight_mode.as_deref().unwrap_or("").bytes().fold(0i64, |h, b| h.wrapping_mul(31) + i64::from(b));
        vec![
            c.general.blood_amount.into(), p.hit_burst.into(), p.low_health_drip.into(), p.particle_size.into(),
            p.particle_lifetime.into(), p.particle_gravity.into(), p.particle_drag.into(), h.burst_intensity.into(),
            h.burst_duration.into(), h.burst_spread.into(), c.low_health.drip_frequency.into(),
            c.low_health.drip_intensity.into(), p.death_burst.into(), c.death_burst.death_intensity.into(),
            c.death_burst.death_spread.into(), s.footprints.into(), s.footprint_steps.into(), s.opacity.into(),
            s.lifetime_seconds.into(), d.enabled.into(), d.weapon_flavour.into(), d.entry_spatter.into(), d.share.into(),
            s.enabled.into(), s.walls_and_ceilings.into(), s.amount.into(), s.resolution.into(), mode,
            u.transform_to_fog.into(), u.fog_size.into(), u.fog_lifetime.into(), u.fog_opacity.into(),
            s.corpse_pools.into(), g.giblets.into(), g.giblet_trails.into(), g.giblet_amount.into(),
            c.combat.armor_sparks.into(), c.combat.armor_shards.into(), c.combat.armor_clank.into(),
            c.combat.armor_bleed.into(), k.bone_amount.into(), k.bone_dust_opacity.into(), k.metal_amount.into(),
            k.wood_amount.into(), k.resin_share.into(), k.ember_amount.into(), k.spark_amount.into(),
            k.wind_amount.into(), k.wind_opacity.into(), k.piece_lifetime.into(), k.metal_glint.into(),
            k.ember_smoke.into(), k.glow.into(), s.rain_washes.into(), m.amount.into(), m.lifetime_seconds.into(),
            m.runs.into(), m.drips.into(), m.enabled.into(),
        ]
    }
    fn restart(&mut self) {
        self.s = Surfaces { rng: JRandom::seeded(5), ..Surfaces::default() };
        self.pictures.clear();
        self.drops.clear();
        self.fogs.clear();
        self.pieces.clear();
        self.loop_tick = 0;
        let z = if self.kind == Kind::Footprints { WALK_FROM } else { 0.5 };
        let present = !self.blocks_only();
        self.mob = Mob { hurt_ticks: 0, death_ticks: 0, present, at: v3(0.5, 1.0, z), ..self.mob.clone() };
        self.pool = None;
        self.real_burst = None;
        self.wound_height = 1.15;
        self.burst_share = 1.0;
        self.coat = None;
        self.puddle_laid = false;
        self.foot_wet = 0.0;
        self.last_step = None;
        self.rng = JRandom::seeded(5);
        self.signature = self.signature();
    }

    // ---- a tick ----

    pub fn tick(&mut self) {
        config::with(self.cfg(), || self.tick_now());
    }
    fn tick_now(&mut self) {
        if self.signature != self.signature() {
            self.restart();
        }
        let c = config::get();
        self.now += 1;
        self.loop_tick += 1;
        self.s.now = self.now;
        self.s.s = c.surfaces.clone();
        self.s.s.max_tiles = i32::MAX;
        self.s.stage_life = self.paint_life(&c);
        self.mob.age += 1;
        self.mob.hurt_ticks = (self.mob.hurt_ticks - 1).max(0);
        if !self.mob.walking {
            self.mob.yaw = self.camera.x().atan2(self.camera.z()) as f32;
            self.mob.amount -= self.mob.amount * 0.4;
        }
        if let Some(mut burst) = self.real_burst.take() {
            let wound = self.wound();
            if self.run_real(|e, body| burst.tick(e, body, Some(wound))) {
                self.real_burst = Some(burst);
            }
        }
        let t = self.loop_tick;
        match self.kind {
            Kind::Hit => {
                if t == HIT_AT {
                    self.hit(&c);
                }
                let after = t > HIT_AT + self.burst_ticks && t < HIT_AT + 80;
                if after && c.particles.low_health_drip && self.shows(Aspect::LowHealth) {
                    self.drip(&c);
                }
                if t >= HIT_AT + self.burst_ticks {
                    self.burst_ticks = 0;
                } else {
                    self.burst(&c);
                }
            }
            Kind::Water => {
                if t == HIT_AT {
                    self.clouds(&c);
                }
            }
            Kind::Drip => {
                if t == HIT_AT {
                    self.mob.hurt_ticks = 6;
                }
                if t > HIT_AT && c.particles.low_health_drip {
                    self.drip(&c);
                }
            }
            Kind::Death => self.death_tick(&c),
            Kind::Armor => {
                if t == HIT_AT {
                    self.armor_hit(&c);
                }
                self.burst(&c);
                self.again_after(45);
            }
            Kind::Weapons => {
                if t == HIT_AT {
                    let fixed = self.weapon.as_ref().and_then(|w| WEAPONS.iter().position(|(k, _)| *k == w.0));
                    let next = self.weapon_shown.map_or(0, |w| (w + 1) % (WEAPONS.len() - 1));
                    let weapon = fixed.unwrap_or(next);
                    self.weapon_shown = Some(weapon);
                    self.wound_height = 1.15;
                    self.mob.hurt_ticks = 10;
                    if c.particles.hit_burst && self.in_world {
                        self.real_hit(Some(WEAPONS[weapon].0));
                    } else {
                        self.hit(&c);
                        if c.directional.enabled && c.directional.weapon_flavour {
                            match weapon {
                                0 => self.sweep(&c),
                                1 => self.axe(&c),
                                2 => self.mace(&c),
                                3 => self.arrow(),
                                _ => self.spear(),
                            }
                        }
                    }
                }
                self.burst(&c);
                self.again_after(45);
            }
            Kind::Bone | Kind::Metal | Kind::Wood | Kind::Ember | Kind::Spirit | Kind::Wind => {
                if t == HIT_AT {
                    self.mob.hurt_ticks = 10;
                    let which = match self.kind {
                        Kind::Bone => BloodKind::Bone,
                        Kind::Metal => BloodKind::Metal,
                        Kind::Wood => BloodKind::Wood,
                        Kind::Ember => BloodKind::Ember,
                        Kind::Spirit => BloodKind::Spirit,
                        _ => BloodKind::Wind,
                    };
                    if self.in_world {
                        self.real_kind = Some(which);
                        self.real_hit(Some(Weapon::Blade));
                    } else {
                        self.throw_pieces(&c, which);
                    }
                }
                self.again_after(50);
            }
            Kind::Glow => {
                if t == HIT_AT {
                    self.hit(&c);
                }
                self.burst(&c);
                self.again_after(50);
            }
            Kind::Rain => {
                if t == 1 {
                    self.lay_puddle(&c);
                }
                for _ in 0..3 {
                    let x = -1.0 + self.rng.double() * 3.0;
                    let y = 3.4 + self.rng.double() * 0.6;
                    self.rain.push(v3(x, y, -1.0 + self.rng.double() * 3.0));
                }
                for drop in &mut self.rain {
                    *drop = drop.plus(0.0, -0.35, 0.0);
                }
                self.rain.retain(|v| v.y() >= 1.0);
                if c.surfaces.rain_washes && self.now & 1 == 0 {
                    self.age(&c);
                }
                if t >= 240 {
                    self.loop_tick = 0;
                }
            }
            Kind::Coat => self.coat_tick(&c),
            Kind::CoatDrying => self.coat_drying_tick(&c),
            Kind::Drying => {
                if t == 1 {
                    self.lay_puddle(&c);
                }
                if t >= self.lifetime(&c) + 40 {
                    if c.surfaces.lasts_forever() {
                        self.restart();
                    } else {
                        self.loop_tick = 0;
                    }
                }
            }
            Kind::Giblets => {
                if t == HIT_AT {
                    self.hit(&c);
                    let n = 1 + self.rng.int(2);
                    self.giblets(&c, n);
                }
                self.burst(&c);
                self.again_after(55);
            }
            Kind::Puddle => {
                if t % 7 == 0 {
                    self.rain_drop();
                }
                if t >= 400 {
                    self.loop_tick = 0;
                }
            }
            Kind::Mix => {
                if t == 1 {
                    for _ in 0..3 {
                        self.stamp_at([0, 0, 0], Dir::Up, v3(0.34, 1.0, 0.5), self.colour, 34, None);
                        self.stamp_at([0, 0, 0], Dir::Up, v3(0.66, 1.0, 0.5), OTHER_BLOOD, 34, None);
                    }
                }
                if t > 1 && t < 120 && t % 2 == 0 {
                    let x = 0.5 + self.rng.half() * 0.12;
                    let z = 0.5 + self.rng.half() * 0.25;
                    let d = self.spawn(v3(x, 1.45, z), v3(0.0, -0.1, 0.0), DRIP);
                    d.vel = v3(0.0, -0.2, 0.0);
                    if t / 2 % 2 != 0 {
                        d.colour = OTHER_BLOOD;
                    }
                }
                if t >= 200 {
                    self.restart();
                }
            }
            Kind::Footprints => self.walk_tick(&c),
        }
        self.move_drops(&c);
        self.move_pieces(&c);
        self.move_fogs();
        self.advance_runs();
        if self.now & 3 == 0 {
            self.relax();
        }
        if self.now & 7 == 0 {
            self.age(&c);
        }
        self.upload();
    }
    fn again_after(&mut self, ticks: i32) {
        if self.loop_tick >= HIT_AT + ticks {
            self.loop_tick = HIT_AT - 1;
        }
    }

    // ---- the real spawners ----

    /// The mob as the spawners see it.
    fn body(&self) -> Body {
        let turned = (-self.mob.yaw).to_degrees();
        Body {
            id: -424_242,
            kind_id: "minecraft:zombie".into(),
            who: Who::Mob,
            pos: self.mob.at,
            moved: V3::default(),
            width: f64::from(0.6f32),
            height: f64::from(1.95f32),
            health: MAX_HEALTH,
            max_health: MAX_HEALTH,
            in_water: false,
            hurt_time: 0,
            hurt_dir: 0.0,
            y_rot: turned,
            y_body_rot: turned,
            skin: None,
        }
    }
    fn wound(&self) -> V3 {
        let (sin, cos) = f64::from(self.mob.yaw).sin_cos();
        self.mob.at + v3(sin * 0.32, self.wound_height, cos * 0.32)
    }
    fn shown_kind(&self) -> Option<BloodKind> {
        self.real_kind.or(self.blood)
    }
    /// `runReal`: runs a spawner of the game and catches what it makes.
    fn run_real<R>(&mut self, f: impl FnOnce(&mut Emitter<'_>, &Body) -> R) -> R {
        let (body, kind) = (self.body(), self.shown_kind());
        let before = SHOWN_KIND.replace(kind);
        let (dry, mut fogs) = (|_: [i32; 3]| false, 0);
        let mut emitter = Emitter::new(&mut self.level_rng, &dry, 0, &mut fogs);
        let result = f(&mut emitter, &body);
        let (spawns, stains) = (std::mem::take(&mut emitter.out), std::mem::take(&mut emitter.stains));
        drop(emitter);
        SHOWN_KIND.set(before);
        for spawn in spawns {
            self.caught(&spawn, kind);
        }
        for row in stains {
            self.stain(&row, kind);
        }
        result
    }
    fn stain(&mut self, row: &[Stain], kind: Option<BloodKind>) {
        for stain in row {
            let Some(at) = self.trace(stain.at.plus(0.0, 0.3, 0.0), stain.at.plus(0.0, -1.2, 0.0)) else { break };
            let pixels = (stain.pixels / 3).max(1);
            if kind == Some(BloodKind::Powder) {
                self.powder_at(at, pixels);
            } else {
                self.pour(at, pixels);
            }
        }
    }
    fn trace(&self, from: V3, to: V3) -> Option<V3> {
        let hits = self.stage.blocks.iter().filter_map(|b| {
            let (t, _) = Aabb::CUBE.shifted(V3::of(b.0)).clip(from, to)?;
            Some(from + (to - from) * t)
        });
        hits.min_by(|a, b| a.distance_sqr(from).total_cmp(&b.distance_sqr(from)))
    }
    /// `Capture.Sink.particle`
    fn caught(&mut self, spawn: &Spawn, kind: Option<BloodKind>) {
        let state = &spawn.state;
        let drop = match spawn.what {
            Particle::Drip => DRIP,
            Particle::Splash => SPLASH,
            Particle::Streak => STREAK,
            Particle::Drop => DROP,
            Particle::Spray => SPRAY,
            _ => return self.caught_piece(spawn, kind),
        };
        let shown = match state.part {
            Part::Drips => self.shows(Aspect::Drips),
            Part::Splash => self.shows(Aspect::Splash),
            Part::Directional => self.shows(Aspect::Directional),
            Part::Exit => self.shows(Aspect::Exit),
            Part::Flavour => self.shows(Aspect::Sweep),
            Part::Other => true,
        };
        if !shown {
            return;
        }
        (self.throwing, self.speed_scale) = (state.thrown, f64::from(state.speed_scale));
        let (exact, thrown) = (state.exact, state.thrown);
        let d = self.spawn(spawn.pos, spawn.vel, drop);
        if exact && drop < STREAK {
            d.vel = if thrown { emit::thrown(spawn.vel, [1.0; 2]) } else { spawn.vel };
        }
        if kind == Some(BloodKind::Wood) {
            d.colour = RESIN;
        }
        (self.throwing, self.speed_scale) = (false, 1.0);
    }
    fn caught_piece(&mut self, spawn: &Spawn, kind: Option<BloodKind>) {
        let c = config::get();
        let k = &c.kinds;
        let life = k.piece_lifetime_multiplier();
        let (at, v) = (spawn.pos, spawn.vel);
        let sent = if spawn.state.exact { v } else { self.jitter(v) };
        let own = (self.figure != Figure::Zombie).then_some(self.colour);
        let lasting = |rng: &mut JRandom, least: i32, more: i32| java_round((least + rng.int(more)) as f32 * life);
        let mut p = Piece {
            at,
            vel: sent,
            sort: Sort::Chip,
            age: 0,
            life: 0,
            shape: 0,
            rest_frame: 0,
            size: 0.06,
            gravity: 0.04,
            drag: f64::from(0.95f32),
            colour: 0,
            blood: 0,
            resting: false,
            collides: true,
            glints: false,
            alpha_scale: 1.0,
        };
        let rng = &mut self.rng;
        match spawn.what {
            Particle::ArmorSpark => {
                (p.sort, p.vel, p.life) = (Sort::Spark, v, 5 + rng.int(6));
                p.size = 0.05 * (0.8 + rng.float() * 0.4);
                (p.gravity, p.drag) = (0.035, 0.9);
            }
            Particle::Giblet => return self.giblet(at, v),
            Particle::MetalFlake => {
                (p.sort, p.shape) = (Sort::Flake, rng.int(3));
                p.rest_frame = if rng.coin() { 5 } else { 0 };
                p.life = lasting(rng, 70, 30);
                p.glints = k.metal_glint;
                p.colour = if kind.is_none() { spawn.state.colour.to_rgb() } else { own.unwrap_or(0xA8_A8AC) };
            }
            Particle::BoneChip | Particle::WoodSplinter => {
                let bone = spawn.what == Particle::BoneChip;
                p.sort = if bone { Sort::Chip } else { Sort::Splinter };
                (p.shape, p.rest_frame) = (rng.int(4), rng.int(4));
                p.life = lasting(rng, 60, 20);
                p.colour = own.unwrap_or(if bone { 0xE6_DFC8 } else { 0x7A_5A3E });
            }
            Particle::BoneDust => {
                let powder = kind == Some(BloodKind::Powder);
                (p.sort, p.vel, p.life) = (Sort::Dust, sent * 0.3, lasting(rng, 25, 15));
                (p.size, p.gravity, p.drag, p.collides) = (0.16, -0.001, 0.9, false);
                p.colour = own.unwrap_or(if powder { 0xF4_F7FA } else { 0xE6_DFC8 });
                p.alpha_scale = if powder { 1.0 } else { k.bone_dust_opacity as f32 / 100.0 };
            }
            Particle::Ember => {
                (p.sort, p.vel) = (Sort::Ember, sent.plus(0.0, 0.05, 0.0));
                p.rest_frame = rng.int(4);
                p.life = lasting(rng, 40, 25);
                (p.size, p.gravity, p.drag, p.colour) = (0.045, 0.022, 0.96, 0xFF_A62B);
            }
            Particle::SpiritSpark => {
                (p.sort, p.vel, p.life) = (Sort::Spirit, sent * 0.5, lasting(rng, 16, 10));
                (p.size, p.gravity, p.drag, p.collides, p.colour) = (0.07, -0.002, 0.9, false, 0xB8_F2FF);
            }
            Particle::WindPuff => {
                (p.sort, p.vel, p.life) = (Sort::Wind, sent * 0.6, lasting(rng, 20, 10));
                (p.size, p.gravity, p.drag, p.collides, p.colour) = (0.26, 0.0, 0.92, false, 0xD6_E6FF);
                p.alpha_scale = k.wind_opacity as f32 / 100.0;
            }
            Particle::Smoke => {
                (p.sort, p.vel, p.life) = (Sort::Dust, v3(0.0, 0.03, 0.0), java_round(40.0 * life));
                (p.size, p.gravity, p.collides, p.colour, p.alpha_scale) = (0.14, -0.002, false, 0x4A_4A4A, 0.6);
            }
            _ => return,
        }
        self.pieces.push(p);
    }
    fn giblet(&mut self, at: V3, vel: V3) {
        let (blood, rng) = (self.colour, &mut self.rng);
        self.pieces.push(Piece {
            at,
            vel,
            sort: Sort::Giblet,
            age: 0,
            shape: rng.int(4),
            rest_frame: rng.int(4),
            life: 90 + rng.int(30),
            size: 0.085 * (1.0 + rng.float() * 0.3),
            gravity: 0.03,
            drag: f64::from(0.98f32),
            colour: giblet_for_blood(blood),
            blood,
            resting: false,
            collides: true,
            glints: false,
            alpha_scale: 1.0,
        });
    }
    /// What vanilla's particle does to the speed it is given.
    fn jitter(&mut self, v: V3) -> V3 {
        let j = V3(v.0.map(|c| c + (self.rng.double() * 2.0 - 1.0) * 0.4));
        let far = (self.rng.double() + self.rng.double() + 1.0) * f64::from(0.15f32);
        let length = j.length();
        let k = far * f64::from(0.4f32) / if length < 1e-6 { 1.0 } else { length };
        (j * k).plus(0.0, f64::from(0.1f32), 0.0)
    }

    fn hit(&mut self, c: &Config) {
        self.mob.hurt_ticks = 10;
        if !c.particles.hit_burst {
            return;
        }
        if matches!(self.kind, Kind::Hit | Kind::Giblets | Kind::Glow) && self.in_world {
            return self.real_hit(None);
        }
        self.real_kind = None;
        let ticks = 3 + (13.0 * (DAMAGE / 20.0).min(1.0)) as i32;
        self.burst_ticks = ((ticks as f32 * c.burst_duration_multiplier()) as i32).max(1);
        self.burst_left = self.burst_ticks;
        let flavour = c.directional.enabled && c.directional.weapon_flavour;
        if flavour && self.kind == Kind::Hit && self.shows(Aspect::Sweep) {
            self.sweep(c);
        }
    }
    fn real_hit(&mut self, weapon: Option<Weapon>) {
        if !matches!(self.kind, Kind::Bone | Kind::Metal | Kind::Wood | Kind::Ember | Kind::Spirit | Kind::Wind) {
            self.real_kind = self.blood;
        }
        if weapon.is_none() {
            self.wound_height = 1.15;
        }
        let item = self.weapon.as_ref().filter(|_| self.kind == Kind::Weapons).and_then(|w| w.1.clone());
        self.begin_burst(weapon.unwrap_or(Weapon::Blade), item.as_deref(), self.burst_share);
    }
    fn begin_burst(&mut self, weapon: Weapon, item: Option<&str>, share: f32) {
        let (away, wound) = ((self.camera * -1.0).normalize(), self.wound());
        let burst = self.run_real(|e, body| {
            let ctx = HitContext::replay(body, DAMAGE, away, weapon, item, wound);
            Burst::new(body, ctx, share, e.rng)
        });
        self.real_burst = Some(burst);
        (self.burst_left, self.burst_ticks) = (0, 20);
    }
    fn armor_hit(&mut self, c: &Config) {
        self.on_armor = !self.on_armor;
        self.wound_height = if self.on_armor { 1.2 } else { 0.45 };
        self.burst_share = if self.on_armor { c.combat.armor_bleed.clamp(0, 100) as f32 / 100.0 } else { 1.0 };
        self.mob.hurt_ticks = 10;
        if !c.particles.hit_burst || !self.in_world {
            self.hit(c);
            if self.on_armor {
                let at = self.wound();
                if c.combat.armor_sparks {
                    self.sparks(at);
                }
                if c.combat.armor_shards {
                    self.flakes(at);
                }
                if c.combat.armor_clank {
                    self.clank(c);
                }
            }
            return;
        }
        let (away, wound) = ((self.camera * -1.0).normalize(), self.wound());
        let from = self.mob.at + v3(self.camera.x() * 2.0, 0.0, self.camera.z() * 2.0);
        let held = crate::hit::Held { id: "minecraft:iron_sword".into(), weapon: Weapon::Blade };
        let living = Living { eye_y: from.y() + 1.74, on_ground: true, fall_flying: false, held: Some(held) };
        let attacker = Attacker { id: -424_243, pos: from, me: false, living: Some(living), flight: None };
        let source = Source {
            kind: "minecraft:mob_attack".into(),
            is_explosion: false,
            is_projectile: false,
            position: None,
            direct: Some(attacker.clone()),
            attacker: Some(attacker),
        };
        let worn = [Some("minecraft:iron_helmet".to_owned()), Some("minecraft:iron_chestplate".to_owned()), None, None];
        let share = self.run_real(|e, body| {
            let ctx = HitContext::replay(body, DAMAGE, away, Weapon::Blade, None, wound);
            e.armour_hit(body, &ctx, Some(&source), &worn, &|_| false)
        });
        self.begin_burst(Weapon::Blade, None, share);
    }
    fn drip(&mut self, c: &Config) {
        if !self.in_world {
            return self.plain_drip(c);
        }
        let (wound, threshold) = (self.wound(), c.low_health_threshold());
        self.run_real(|e, body| {
            let mut body = body.clone();
            body.health = (MAX_HEALTH * threshold * 0.5).max(1.0);
            e.low_health(&body, Some(wound), true, &mut |_| false);
        });
    }

    /// `burstTick`: the blood beside a coat, not the game's own.
    fn burst(&mut self, c: &Config) {
        if self.burst_left <= 0 {
            return;
        }
        self.throwing = true;
        self.burst_left -= 1;
        let intensity = c.burst_intensity_multiplier() * self.burst_share;
        let spread = f64::from((DAMAGE / 10.0).min(2.0) * c.burst_spread_multiplier());
        let each = |total: i32| ((total as f32 * intensity) as i32 / self.burst_ticks).max(1);
        let drips = each((1 + (DAMAGE * 1.2) as i32).min(15));
        let splash = each((1 + (DAMAGE * 1.8) as i32).min(23));
        let severity = severity();
        let (w, patch, d) = (self.wound(), 0.06 + 0.6 * 0.12, self.camera);
        let side = d.side();
        for _ in 0..if self.shows(Aspect::Drips) { drips } else { 0 } {
            let vx = self.rng.half() * 0.2 * spread;
            let vy = -1.2 - self.rng.double() * 0.8 * spread;
            let vz = self.rng.half() * 0.2 * spread;
            let at = w + self.around(2.0 * patch);
            self.spawn(at, v3(vx, vy, vz), DRIP);
        }
        let mut directional = 0;
        if c.directional.enabled && self.shows(Aspect::Directional) {
            directional = java_round(splash as f32 * c.directional_share());
            let speed = f64::from(0.28 + 0.45 * severity);
            for i in 0..directional {
                let s = speed * (0.6 + self.rng.double() * 0.8);
                let v = d * s + side * (self.rng.half() * 2.0 * 0.35 * s);
                let v = v.plus(0.0, self.rng.half() * 2.0 * 0.30 * s + 0.06, 0.0);
                let p = w + side * (self.rng.half() * 0.15);
                let p = p.plus(0.0, self.rng.half() * 0.15, 0.0);
                self.spawn(p, v, if i % 3 != 0 { SPLASH } else { DRIP });
            }
        }
        let through = c.directional.enabled && c.directional.entry_spatter && self.shows(Aspect::Exit);
        if through && self.burst_left == self.burst_ticks - 1 {
            let speed = f64::from(0.10 + 0.16 * severity);
            let back = d * -1.0;
            let exit = self.exit();
            for _ in 0..2 + (severity * 3.0) as i32 {
                let v = back * (speed * (0.5 + self.rng.double())) + side * (self.rng.half() * speed);
                let v = v.plus(0.0, self.rng.double() * 0.05, 0.0);
                let at = exit.plus(0.0, self.rng.half() * 0.2, 0.0);
                self.spawn(at, v, DRIP);
            }
        }
        for _ in 0..if self.shows(Aspect::Splash) { splash - directional } else { 0 } {
            let a = self.rng.double() * std::f64::consts::TAU;
            let s = (0.1 + self.rng.double() * 0.15) * spread;
            let vy = (-0.8 - self.rng.double() * 0.6) * spread;
            let at = w + self.around(2.0 * patch);
            self.spawn(at, v3(a.cos() * s * 0.5, vy, a.sin() * s * 0.5), SPLASH);
        }
        self.throwing = false;
    }
    fn around(&mut self, reach: f64) -> V3 {
        V3(std::array::from_fn(|_| self.rng.half() * reach))
    }

    // ---- the blood of a scene without a world to hit a zombie in, or with bursts off ----

    /// Where a blow comes out of the back.
    fn exit(&self) -> V3 {
        v3(self.mob.at.x(), self.wound().y(), self.mob.at.z()) + self.camera * -0.32
    }
    fn sweep(&mut self, c: &Config) {
        let speed = f64::from(0.20 + 0.16 * severity());
        let (d, side, w) = (self.camera, self.camera.side(), self.wound());
        for _ in 0..java_round((3.0 + severity() * 6.0) * c.master_amount()) {
            let a = (self.rng.double() * 2.0 - 1.0) * 60f64.to_radians();
            let dir = (d * a.cos() + side * a.sin()).normalize();
            let s = speed * (0.7 + self.rng.double() * 0.6);
            let v = (dir * s).plus(0.0, 0.01 + self.rng.double() * 0.03, 0.0);
            let p = w + side * (self.rng.half() * 0.36);
            let p = p.plus(0.0, self.rng.half() * 0.25, 0.0);
            self.spawn(p, v, STREAK).vel = v;
        }
    }
    fn axe(&mut self, c: &Config) {
        let (w, d) = (self.wound(), self.camera);
        for _ in 0..8 {
            let at = w.plus(self.rng.half() * 0.2, 0.0, self.rng.half() * 0.2);
            let vx = d.x() * 0.2 + self.rng.half() * 0.2;
            let vel = v3(vx, -1.4, d.z() * 0.2 + self.rng.half() * 0.2);
            self.spawn(at, vel, SPLASH);
        }
        let at = v3(self.mob.at.x() + d.x() * 0.45, 1.0, self.mob.at.z() + d.z() * 0.45);
        self.pour(at, java_round(14.0 * c.surface_amount()));
    }
    fn mace(&mut self, c: &Config) {
        let d = self.camera;
        let at = v3(self.mob.at.x() + d.x() * 0.3, 1.0, self.mob.at.z() + d.z() * 0.3);
        self.pour(at, java_round(20.0 * c.surface_amount()));
        for i in 0..10 {
            let a = f64::from(i) / 10.0 * std::f64::consts::TAU + self.rng.double() * 0.4;
            let up = 0.12 + self.rng.double() * 0.06;
            self.spawn(v3(at.x(), 1.15, at.z()), V3::default(), SPLASH).vel = v3(a.cos() * 0.14, up, a.sin() * 0.14);
        }
        let w = self.wound();
        for _ in 0..6 {
            let vx = self.rng.half() * 0.08;
            let vy = 0.35 + self.rng.double() * 0.15;
            let vel = v3(vx, vy, self.rng.half() * 0.08);
            self.spawn(w, V3::default(), DRIP).vel = vel;
        }
    }
    /// The drops out of the back: how many, how many of them streaks, speed, spread and lift.
    fn pierce(&mut self, count: i32, streaks: i32, [least, more, aside, lift]: [f64; 4]) {
        let (back, exit) = (self.camera * -1.0, self.exit());
        for i in 0..count {
            let v = back * (least + self.rng.double() * more);
            let vx = self.rng.half() * aside;
            let vy = lift + self.rng.double() * 0.05;
            let v = v.plus(vx, vy, self.rng.half() * aside);
            let at = exit.plus(0.0, self.rng.half() * 0.1, 0.0);
            self.spawn(at, V3::default(), if i < streaks { STREAK } else { SPLASH }).vel = v;
        }
    }
    fn arrow(&mut self) {
        self.pierce(7, 2, [0.18, 0.12, 0.06, 0.0]);
    }
    fn spear(&mut self) {
        self.pierce(11, 4, [0.2, 0.16, 0.05, 0.02]);
        let (w, d) = (self.wound(), self.camera);
        for _ in 0..6 {
            let at = w.plus(self.rng.half() * 0.06, 0.0, self.rng.half() * 0.06);
            self.spawn(at, V3::default(), STREAK).vel = v3(d.x() * 0.04, -0.03, d.z() * 0.04);
        }
    }
    /// A way back towards the camera, scattered.
    fn scattered(&mut self, aside: f64, up: f64, more: f64) -> V3 {
        let x = self.rng.half() * aside;
        let y = up + self.rng.double() * more;
        self.camera.plus(x, y, self.rng.half() * aside).normalize()
    }
    fn piece(&mut self, sort: Sort, at: V3, vel: V3) -> &mut Piece {
        self.pieces.push(Piece {
            at,
            vel,
            sort,
            age: 0,
            life: 0,
            shape: 0,
            rest_frame: 0,
            size: 0.0,
            gravity: 0.0,
            drag: f64::from(0.95f32),
            colour: 0,
            blood: 0,
            resting: false,
            collides: true,
            glints: false,
            alpha_scale: 1.0,
        });
        let last = self.pieces.len() - 1;
        &mut self.pieces[last]
    }
    fn sparks(&mut self, at: V3) {
        for _ in 0..3 + self.rng.int(3) {
            let vel = self.scattered(1.6, 0.2, 0.6) * (0.08 + self.rng.double() * 0.1);
            let (life, size) = (5 + self.rng.int(6), 0.05 * (0.8 + self.rng.float() * 0.4));
            let p = self.piece(Sort::Spark, at, vel);
            (p.life, p.size, p.gravity, p.drag) = (life, size, 0.035, 0.9);
        }
    }
    fn flakes(&mut self, at: V3) {
        for _ in 0..1 + self.rng.int(2) {
            let vel = self.scattered(1.2, 0.4, 0.5) * (0.06 + self.rng.double() * 0.06);
            let (shape, rest) = (self.rng.int(3), if self.rng.coin() { 0 } else { 5 });
            let (life, size) = (60 + self.rng.int(20), 0.045 * (1.0 + self.rng.float() * 0.3));
            let p = self.piece(Sort::Flake, at, vel);
            (p.shape, p.rest_frame, p.life, p.size, p.gravity, p.colour) = (shape, rest, life, size, 0.04, 0xC7_C7CC);
        }
    }
    fn clank(&mut self, c: &Config) {
        if !c.audio.sound_enabled || c.audio.is_muted("ARMOR") {
            return;
        }
        let volume = 0.35 * c.sound_volume_multiplier() * c.audio.armor_volume.max(0) as f32 / 100.0;
        if volume > 0.0 {
            let pitch = (0.85 + self.rng.float() * 0.3) * c.sound_pitch_multiplier();
            self.clanks.push((volume, pitch));
        }
    }
    fn throw_pieces(&mut self, c: &Config, which: BloodKind) {
        let k = &c.kinds;
        let (life, w) = (k.piece_lifetime_multiplier(), self.wound());
        let lasting = |rng: &mut JRandom, least: i32, more: i32| java_round((least + rng.int(more)) as f32 * life);
        for i in 0..java_round(8.0 * k.amount(which) * c.master_amount()) {
            let dir = self.scattered(1.8, 0.3, 0.7);
            let fast = self.rng.double();
            let (shape, rest) = (self.rng.int(4), self.rng.int(4));
            match which {
                BloodKind::Bone if i % 2 == 0 => {
                    let time = lasting(&mut self.rng, 60, 20);
                    let p = self.piece(Sort::Chip, w, dir * (0.08 + fast * 0.08));
                    (p.shape, p.rest_frame, p.life, p.size, p.gravity, p.colour) = (shape, rest, time, 0.06, 0.04, 0xE6_DFC8);
                }
                BloodKind::Bone => {
                    let time = lasting(&mut self.rng, 25, 15);
                    let p = self.piece(Sort::Dust, w, dir * (0.02 + fast * 0.03));
                    (p.life, p.size, p.gravity, p.drag, p.collides, p.colour) = (time, 0.16, -0.001, 0.9, false, 0xE6_DFC8);
                    p.alpha_scale = k.bone_dust_opacity as f32 / 100.0;
                }
                BloodKind::Metal => {
                    let time = lasting(&mut self.rng, 70, 30);
                    let (shape, rest) = (self.rng.int(3), if self.rng.coin() { 0 } else { 5 });
                    let p = self.piece(Sort::Flake, w, dir * (0.07 + fast * 0.07));
                    (p.shape, p.rest_frame, p.life, p.size, p.gravity, p.colour) = (shape, rest, time, 0.06, 0.04, 0xA8_A8AC);
                    p.glints = k.metal_glint;
                }
                BloodKind::Wood if self.rng.int(100) < k.resin_share => {
                    let kind = if self.rng.int(3) == 0 { SPLASH } else { DRIP };
                    self.spawn(w, dir.plus(0.0, -0.5, 0.0), kind).colour = RESIN;
                }
                BloodKind::Wood => {
                    let time = lasting(&mut self.rng, 60, 20);
                    let p = self.piece(Sort::Splinter, w, dir * (0.08 + fast * 0.08));
                    (p.shape, p.rest_frame, p.life, p.size, p.gravity, p.colour) = (shape, rest, time, 0.06, 0.04, 0x7A_5A3E);
                }
                BloodKind::Ember => {
                    let time = lasting(&mut self.rng, 40, 25);
                    let p = self.piece(Sort::Ember, w, (dir * (0.06 + fast * 0.06)).plus(0.0, 0.05, 0.0));
                    (p.rest_frame, p.life, p.size, p.gravity, p.drag, p.colour) = (rest, time, 0.045, 0.022, 0.96, 0xFF_A62B);
                    if k.ember_smoke && self.rng.int(5) == 0 {
                        let p = self.piece(Sort::Dust, w, v3(0.0, 0.03, 0.0));
                        (p.life, p.size, p.gravity, p.collides) = (java_round(40.0 * life), 0.14, -0.002, false);
                        (p.colour, p.alpha_scale) = (0x4A_4A4A, 0.6);
                    }
                }
                BloodKind::Spirit => {
                    let time = lasting(&mut self.rng, 16, 10);
                    let p = self.piece(Sort::Spirit, w, dir * (0.03 + fast * 0.04));
                    (p.life, p.size, p.gravity, p.drag, p.collides, p.colour) = (time, 0.07, -0.002, 0.9, false, 0xB8_F2FF);
                }
                _ if i % 2 == 1 => {}
                _ => {
                    let time = lasting(&mut self.rng, 20, 10);
                    let p = self.piece(Sort::Wind, w, dir * (0.04 + fast * 0.04));
                    (p.life, p.size, p.drag, p.collides, p.colour) = (time, 0.26, 0.92, false, 0xD6_E6FF);
                    p.alpha_scale = k.wind_opacity as f32 / 100.0;
                }
            }
        }
    }
    /// `dripTick`, what follows `realDrip`.
    fn plain_drip(&mut self, c: &Config) {
        if self.shown_kind() == Some(BloodKind::Powder) {
            return;
        }
        let chance = ((6.0 / c.drip_frequency_multiplier()) as i32).max(1);
        if self.rng.int(chance) != 0 {
            return;
        }
        let w = self.wound();
        for _ in 0..(2.0 * c.drip_intensity_multiplier()) as i32 {
            let (x, y) = (self.rng.half() * 0.16, self.rng.half() * 0.2);
            let at = w.plus(x, y, self.rng.half() * 0.16);
            let vx = self.rng.half() * 0.1;
            let vy = -1.5 - self.rng.double() * 0.5;
            let vel = v3(vx, vy, self.rng.half() * 0.1);
            self.spawn(at, vel, DRIP);
        }
    }
    /// `death`
    fn plain_death(&mut self, c: &Config) {
        self.mob.hurt_ticks = 12;
        if !c.particles.death_burst {
            return;
        }
        self.throwing = true;
        let intensity = c.death_intensity_multiplier();
        let spread = f64::from(c.death_spread_multiplier());
        let middle = self.mob.at.plus(0.0, 0.95, 0.0);
        for _ in 0..(30.0 * 0.6 * intensity) as i32 {
            let ox = self.rng.half() * 0.6 * 1.8 * spread;
            let oy = self.rng.double() * 1.95 * 0.8;
            let at = middle.plus(ox, oy, self.rng.half() * 0.6 * 1.8 * spread);
            let vx = self.rng.half() * 0.4 * spread;
            let vy = -0.5 - self.rng.double() * 1.5;
            let vel = v3(vx, vy, self.rng.half() * 0.4 * spread);
            self.spawn(at, vel, DRIP);
        }
        for _ in 0..(25.0 * 0.6 * intensity) as i32 {
            let a = self.rng.double() * std::f64::consts::TAU;
            let r = (0.2 + self.rng.double() * 0.6 * 1.2) * spread;
            let s = (0.3 + self.rng.double() * 0.4) * spread;
            let at = middle.plus(a.cos() * r, (self.rng.double() - 0.3) * 1.95 * 0.6, a.sin() * r);
            let up = 0.1 + self.rng.double() * 0.2;
            self.spawn(at, v3(a.cos() * s, up, a.sin() * s), SPLASH);
        }
        self.throwing = false;
    }

    // ---- the scenes ----

    fn clouds(&mut self, c: &Config) {
        for _ in 0..2 + self.rng.int(2) {
            let x = 0.5 + self.rng.half() * 1.1;
            let y = 1.6 + self.rng.double() * 0.7;
            let at = v3(x, y, 0.5 + self.rng.half() * 1.1);
            if c.underwater.transform_to_fog {
                let vx = self.rng.half() * 0.02;
                let vel = v3(vx, -0.01, self.rng.half() * 0.02);
                self.spawn_fog(at, vel, self.colour, c);
                let size = (0.2 + self.rng.float() * 0.15) * c.fog_size_multiplier();
                if let Some(fog) = self.fogs.last_mut() {
                    fog.size = size;
                }
            } else {
                let vx = self.rng.half() * 0.2;
                let vel = v3(vx, -0.3, self.rng.half() * 0.2);
                self.spawn(at, vel, DRIP);
            }
        }
    }
    fn giblets(&mut self, c: &Config, n: i32) {
        if !c.gore.giblets && self.kind != Kind::Giblets {
            return;
        }
        let n = java_round((n * c.gore.giblet_amount.max(0)) as f32 / 100.0).max(1);
        let towards = self.camera.z().atan2(self.camera.x());
        let from = self.wound();
        for _ in 0..n {
            let a = towards + self.rng.half() * 170f64.to_radians();
            let out = 0.06 + self.rng.double() * 0.1;
            let up = 0.12 + self.rng.double() * 0.12;
            self.giblet(from, v3(a.cos() * out, up, a.sin() * out));
        }
    }
    fn death_tick(&mut self, c: &Config) {
        if self.loop_tick == HIT_AT && self.mob.present && self.mob.death_ticks == 0 {
            self.wound_height = 1.15;
            if c.particles.death_burst && self.in_world {
                let (away, wound) = ((self.camera * -1.0).normalize(), self.wound());
                self.run_real(|e, body| {
                    let ctx = HitContext::replay(body, 20.0, away, Weapon::Blade, None, wound);
                    e.death(body, Some(&ctx));
                    e.giblets(body, Some(&ctx), true, &|| None);
                });
            } else {
                self.plain_death(c);
                let n = 3 + self.rng.int(2);
                self.giblets(c, n);
            }
            self.mob.death_ticks = 1;
            self.mob.vel = v3(-self.camera.x() * 0.1, 0.22, -self.camera.z() * 0.1);
        }
        if self.mob.death_ticks > 0 {
            let mob = &mut self.mob;
            mob.death_ticks += 1;
            mob.at = mob.at + mob.vel;
            mob.vel = mob.vel.plus(0.0, -0.06, 0.0);
            let down = mob.at.y() <= 1.0;
            if down {
                mob.at.0[1] = 1.0;
                mob.vel = v3(mob.vel.x() * 0.4, 0.0, mob.vel.z() * 0.4);
            }
            let ticks = mob.death_ticks;
            if down && ticks >= 8 && c.surfaces.enabled && c.surfaces.corpse_pools {
                self.bleed_pool();
            }
            if ticks >= 20 {
                (self.mob.present, self.mob.death_ticks, self.pool) = (false, 0, None);
            }
        }
        if !self.mob.present && self.loop_tick >= HIT_AT + 75 {
            self.mob.present = true;
            self.mob.at = v3(0.5, 1.0, 0.5);
            self.loop_tick = HIT_AT - 1;
        }
    }
    fn bleed_pool(&mut self) {
        let mut pool = self.pool.take().unwrap_or_else(|| {
            let (sin, cos) = f64::from(self.mob.yaw).sin_cos();
            let (head, side) = (v3(cos, 0.0, -sin), v3(sin, 0.0, cos));
            let feet = v3(self.mob.at.x(), 1.0, self.mob.at.z());
            let along = (0..).map(|i| 0.1 + f64::from(i) * 0.25).take_while(|a| *a <= 1.8);
            let outline = along.flat_map(|a| [-1.0, 1.0].map(|s| feet + head * a + side * (s * 0.25))).collect();
            let middle = feet + head * 0.9;
            self.pour(middle, 10);
            Pool { middle, outline, bled: 0 }
        });
        let reach = (0.35 + f64::from(pool.bled) * 0.08).min(1.15);
        for _ in 0..3 {
            let to = pool.outline[self.rng.int(pool.outline.len() as i32) as usize];
            let f = reach * (0.75 + self.rng.double() * 0.3);
            let pixels = java_round((6 + self.rng.int(5)) as f32 * 0.85);
            self.pour(pool.middle + (to - pool.middle) * f, pixels);
        }
        self.pour(pool.middle, 3);
        pool.bled += 1;
        self.pool = Some(pool);
    }
    fn lay_puddle(&mut self, c: &Config) {
        if !c.surfaces.enabled {
            return;
        }
        let fine = if c.surfaces.resolution == 16 { 3.0 } else { 1.0 };
        let n = java_round(60.0 * fine / 3.0 * c.surface_amount().max(0.3));
        self.pour(v3(0.5, 1.0, 0.55), n);
        self.pour(v3(0.15, 1.0, 0.9), n / 3);
    }
    fn rain_drop(&mut self) {
        let on_step = self.rng.int(3) != 0;
        let aside = if on_step { 0.0 } else { self.rng.half() * 1.6 };
        let x = 0.5 + aside + self.rng.half() * 0.5;
        let z = if on_step { -0.5 } else { 0.7 } + self.rng.half() * 0.5;
        let kind = if self.rng.int(4) == 0 { SPLASH } else { DRIP };
        self.spawn(v3(x, 3.6, z), v3(0.0, -0.1, 0.0), kind).vel = v3(0.0, -0.15, 0.0);
    }

    // ---- the coat ----

    pub fn coat_lifetime(&self) -> i32 {
        let seconds = self.cfg().mob_coat.lifetime_seconds;
        if self.kind == Kind::CoatDrying {
            time_lapse(seconds)
        } else {
            (seconds.max(1) * 20 / LIFETIME_DIVISOR).max(60)
        }
    }
    fn coat_drying_tick(&mut self, c: &Config) {
        let mut coat = self.coat.take().unwrap_or_else(|| Body0::new(self.colour));
        if self.loop_tick == HIT_AT {
            coat = Body0::new(self.colour);
            self.wound_height = 1.15;
            self.hit(c);
            let amount = (c.mob_coat.amount.max(0) as f32 / 100.0).max(0.5);
            let at = self.wound() + self.camera * 0.35;
            coat.hit(at, self.camera * -1.0, Weapon::Blade, 1.2 * amount, self.colour);
        }
        self.after_coat(c, coat);
        self.again_after(self.coat_lifetime() + 30);
    }
    fn coat_tick(&mut self, c: &Config) {
        let mut coat = self.coat.take().unwrap_or_else(|| Body0::new(self.colour));
        if self.loop_tick == HIT_AT {
            self.coat_blow = (self.coat_blow + 1) % COAT_WEAPONS.len();
            self.wound_height = 0.85 + self.rng.double() * 0.7;
            self.hit(c);
            let amount = c.mob_coat.amount.max(0) as f32 / 100.0;
            if amount > 0.0 {
                let at = self.wound() + self.camera * 0.35;
                let weapon = if c.directional.weapon_flavour { COAT_WEAPONS[self.coat_blow] } else { Weapon::None };
                coat.hit(at, self.camera * -1.0, weapon, 1.2 * amount, self.colour);
            }
        }
        if c.particles.low_health_drip && self.loop_tick > HIT_AT && self.loop_tick % 12 == 0 {
            coat.coat.seep(1);
        }
        self.after_coat(c, coat);
        self.again_after(60);
    }
    fn after_coat(&mut self, c: &Config, mut coat: Body0) {
        self.burst(c);
        coat.tick(self.coat_lifetime(), c.surfaces.opacity as f32 / 100.0);
        for (at, colour) in std::mem::take(&mut coat.coat.drips) {
            self.spawn(at, v3(0.0, -0.05, 0.0), DROP).colour = colour & 0xFF_FFFF;
        }
        self.coat = Some(coat);
    }
    pub fn has_coat(&self) -> bool {
        self.coat.is_some()
    }
    /// `PreviewCoat.prepare`: what came at the body goes on it; which faces have blood, and how it looks.
    pub fn on_body<'f>(&mut self, faces: &'f [Face]) -> Vec<(&'f Face, &Picture)> {
        let (c, lifetime) = (config::get(), self.coat_lifetime());
        let Some(body) = &mut self.coat else { return Vec::new() };
        let when = When { now: body.now, lifetime };
        for splat in std::mem::take(&mut body.coat.pending) {
            body.coat.paint(&splat, faces, when, &mut body.rng);
        }
        if body.coat.last_sim != when.now {
            body.coat.last_sim = when.now;
            body.coat.flow(faces, when, &mut body.rng, c.mob_coat.runs, c.mob_coat.drips);
        }
        for f in faces {
            if let Some(canvas) = body.coat.faces.get_mut(&f.key) {
                canvas.last_seen = when.now;
            }
        }
        let body = &*body;
        let drawn = faces.iter().filter_map(|f| {
            let canvas = body.coat.faces.get(&f.key).filter(|c| c.count > 0 && c.slot >= 0)?;
            Some((f, body.pictures.get(&canvas.slot)?))
        });
        drawn.collect()
    }

    // ---- walking ----

    fn walk_tick(&mut self, c: &Config) {
        let s = &c.surfaces;
        if !self.puddle_laid {
            if s.enabled {
                let fine = if s.resolution == 16 { 3.0 } else { 1.0 };
                let n = java_round(70.0 * fine / 3.0 * c.surface_amount().max(0.3));
                self.stamp_at([0, 0, -1], Dir::Up, v3(0.5, 1.0, -0.5), self.colour, n, None);
            }
            self.puddle_laid = true;
            self.mob.at.0[2] = WALK_FROM;
            self.walk_dir = 1.0;
            self.turn.0 = 0;
            self.mob.yaw = 0.0;
        }
        if self.loop_tick % 10 == 0 && s.enabled {
            let x = 0.5 + self.rng.half() * 0.6;
            let z = -0.5 + self.rng.half() * 0.6;
            self.spawn(v3(x, 3.4, z), v3(0.0, -0.1, 0.0), DRIP).vel = v3(0.0, -0.15, 0.0);
        }
        let before = self.mob.at.z();
        if self.turn.0 > 0 {
            self.turn.0 -= 1;
            let t = 1.0 - self.turn.0 as f32 / TURN_TICKS as f32;
            self.mob.yaw = self.turn.1 + (self.turn.2 - self.turn.1) * t;
        } else {
            let half = std::f32::consts::PI;
            let z = before + self.walk_dir * WALK_SPEED;
            self.mob.at.0[2] = z.clamp(WALK_FROM, WALK_TO);
            if self.walk_dir > 0.0 && z >= WALK_TO {
                (self.walk_dir, self.turn) = (-1.0, (TURN_TICKS, 0.0, half));
            } else if self.walk_dir < 0.0 && z <= WALK_FROM {
                (self.walk_dir, self.turn) = (1.0, (TURN_TICKS, half, 2.0 * half));
            }
        }
        self.mob.at.0[0] = 0.5;
        let step = self.mob.at.z() - before;
        let v = step.abs() as f32;
        self.mob.amount += ((v * 4.0).min(1.0) - self.mob.amount) * 0.4;
        self.mob.swing += self.mob.amount;
        let index = (f64::from(self.mob.swing * LEG_SWING) / std::f64::consts::PI).floor() as i32;
        let landed = self.last_step.is_some_and(|last| last != index) && v > 1e-4;
        self.last_step = Some(index);
        if !landed {
            return;
        }
        let res = if s.resolution == 16 { 16 } else { 8 };
        let gait = footprints::humanoid(res);
        let (fx, fz) = f64::from(self.mob.yaw).sin_cos();
        let (rx, rz) = (-fz, fx);
        let reach = footprints::reach(&gait, self.mob.amount);
        let side = if index & 1 != 0 { gait.side } else { -gait.side };
        let at = self.mob.at;
        let foot = v3(at.x() + rx * side + fx * reach, 1.0, at.z() + rz * side + fz * reach);
        let ps = 1.0 / f64::from(res);
        let place = |cell: [i32; 2]| foot.plus(f64::from(cell[0]) * ps, 0.0, f64::from(cell[1]) * ps);
        let sole = |grow: i32| footprints::rasterise(gait.sole, fx, fz, grow);
        let mut found = 0;
        for cell in sole(1) {
            let p = place(cell);
            let Some(t) = self.floor_tile(p, false).and_then(|id| self.s.tiles.get(&id)) else { continue };
            found += i32::from(t.wet_depth_at(t.pixel_x(p), t.pixel_y(p), self.now) > 0);
        }
        let steps = f64::from(s.footprint_steps);
        if found > 0 {
            self.foot_wet = steps.min(self.foot_wet + f64::from(found) * 0.75);
            if s.wading {
                let inner = sole(0);
                let mut ring = sole(2);
                ring.retain(|c| !inner.contains(c));
                let tread = Tread { foot, vx: 0.0, vz: step, impact: 0.0, ps };
                let mut thrown = Vec::new();
                let mut fly = |drops: Vec<(V3, V3)>, from: [i32; 3]| {
                    thrown.extend(drops.into_iter().map(|(at, v)| (at, v, from[0])));
                };
                footprints::wade(&mut self.s, &self.stage, &mut Ground::default(), &tread, &inner, &ring, &mut fly);
                for (at, vel, colour) in thrown {
                    let d = self.spawn(at, vel, SPRAY);
                    (d.size, d.life, d.single, d.colour) = (0.25 * 0.6, 40, true, colour);
                }
            }
            return;
        }
        if self.foot_wet <= 0.0 || !s.footprints {
            return;
        }
        let strength = (self.foot_wet / steps.max(1.0)).min(1.0) as f32;
        self.foot_wet -= 1.0;
        for cell in footprints::fade(&sole(0), strength, &mut self.rng) {
            let p = place(cell);
            let Some(id) = self.floor_tile(p, true) else { continue };
            let (x, y) = self.s.tiles[&id].pixel(p);
            let ink = self.s.ink(self.colour);
            self.s.paint_print(&self.stage, id, x, y, &ink, false);
        }
    }
    fn floor_tile(&mut self, p: V3, create: bool) -> Option<Id> {
        let pos = [p.x().floor() as i32, 0, p.z().floor() as i32];
        self.tile(pos, Dir::Up, create)
    }

    // ---- what flies ----

    fn spawn(&mut self, at: V3, mut vel: V3, kind: i32) -> &mut Drop {
        let c = config::get();
        if kind < STREAK {
            vel = self.jitter(vel) * self.speed_scale;
        }
        if self.kind == Kind::Water {
            vel = vel * 0.3;
        }
        if kind <= STREAK && self.throwing {
            vel = emit::thrown(vel, [1.0; 2]);
        }
        let mut life = ((40 + self.rng.int(20) - 10) as f32 * c.particle_lifetime_multiplier()) as i32;
        let mut size = (0.08 + self.rng.float() * 0.08) * c.particle_size_multiplier();
        match kind {
            STREAK => size = (0.34 + self.rng.float() * 0.16) * c.chunky_streak_scale(),
            DROP => (size, life) = (0.02, 200),
            SPRAY => (size, life) = (0.25 * 0.85, 80),
            _ => size *= 0.5,
        }
        let powder = self.shown_kind() == Some(BloodKind::Powder);
        if powder {
            size *= 0.6;
        }
        self.drops.push(Drop {
            at,
            vel,
            age: 0,
            life,
            size,
            tone: 0.9 + self.rng.float() * 0.2,
            kind,
            single: false,
            shown: [-1; 2],
            powder,
            colour: if self.kind == Kind::Glow { 0x35_D6C8 } else { self.colour },
        });
        let last = self.drops.len() - 1;
        &mut self.drops[last]
    }
    fn move_drops(&mut self, c: &Config) {
        let gravity = 0.04 * f64::from(c.particle_gravity_multiplier());
        let drag = (1.0 - 0.02 * f64::from(c.particle_drag_multiplier())).max(0.0);
        let water = self.kind == Kind::Water;
        // What is born meanwhile moves from the next tick on.
        let mut left = Vec::new();
        for mut d in std::mem::take(&mut self.drops) {
            if water && d.at.y() < WATER_TOP && d.at.x().abs() < 1.5 && d.at.z().abs() < 1.5 {
                if c.underwater.transform_to_fog {
                    self.spawn_fog(d.at, d.vel, d.colour, c);
                    continue;
                }
                d.vel = d.vel * 0.70;
            }
            let (from, want) = (d.at, d.vel);
            d.at = d.at + d.vel;
            if d.kind == DROP {
                d.vel = d.vel.plus(0.0, -0.02, 0.0);
            } else {
                d.vel = d.vel.plus(0.0, -gravity, 0.0) * drag;
            }
            d.age += 1;
            let near = |b: &&([i32; 3], u32)| {
                Aabb::CUBE.shifted(V3::of(b.0)).inflate(f64::from(d.size) * 0.5).contains(d.at)
            };
            if let Some(pos) = self.stage.blocks.iter().find(near).map(|b| b.0) {
                let way = Aabb::CUBE.shifted(V3::of(pos)).clip(from, d.at);
                let p = way.map_or(d.at, |(t, _)| from + (d.at - from) * t);
                self.land(pos, face_of(pos, p, want), p, &d, want, c);
            } else if d.age < d.life && d.at.y() >= -1.5 {
                left.push(d);
            }
        }
        left.append(&mut self.drops);
        self.drops = left;
    }
    fn land(&mut self, pos: [i32; 3], face: Dir, at: V3, d: &Drop, travel: V3, c: &Config) {
        let s = &c.surfaces;
        if !s.enabled || !s.walls_and_ceilings && face != Dir::Up || self.stage.has(beside(pos, face)) {
            return;
        }
        let fine = if s.resolution >= 16 { 3.0 } else { 1.0 };
        if d.powder {
            let n = java_round((1 + self.rng.int(2)) as f32 * c.surface_amount() * fine).max(1);
            return self.stamp_powder(pos, face, at, n, d.colour);
        }
        let mut pixels = 1;
        if d.kind != DROP && !d.single {
            let mut base = 1 + self.rng.int(2) + i32::from(d.size > 0.22);
            if matches!(d.kind, SPLASH | STREAK) {
                base += 2 + self.rng.int(2);
            }
            let landing = if d.kind == STREAK { 2.4 } else { 1.0 };
            pixels = java_round(base as f32 * c.surface_amount() * fine * landing).max(1);
        }
        self.stamp_at(pos, face, at, d.colour, pixels, Some(travel));
    }
    fn move_pieces(&mut self, c: &Config) {
        for mut p in std::mem::take(&mut self.pieces) {
            p.age += 1;
            if p.age >= p.life || p.at.y() < -1.5 {
                continue;
            }
            if p.resting {
                self.pieces.push(p);
                continue;
            }
            let from = p.at;
            p.at = p.at + p.vel;
            p.vel = p.vel.plus(0.0, -p.gravity, 0.0) * p.drag;
            if p.sort == Sort::Giblet && c.gore.giblet_trails && p.age % 3 == 0 {
                let d = self.spawn(p.at, v3(0.0, -0.1, 0.0), DRIP);
                (d.vel, d.colour) = (v3(0.0, -0.05, 0.0), p.blood);
            }
            let inside = |b: &&([i32; 3], u32)| Aabb::CUBE.shifted(V3::of(b.0)).contains(p.at);
            let met = self.stage.blocks.iter().filter(|_| p.collides).find(inside).map(|b| b.0);
            if let Some(pos) = met {
                let top = f64::from(pos[1] + 1);
                if from.y() >= top - 0.05 && p.vel.y() < 0.0 {
                    if p.sort == Sort::Spark {
                        continue;
                    }
                    p.at.0[1] = top + 0.01;
                    p.vel = V3::default();
                    p.resting = true;
                    if p.sort == Sort::Giblet && c.surfaces.enabled && !self.stage.has(beside(pos, Dir::Up)) {
                        let fine = if c.surfaces.resolution >= 16 { 3.0 } else { 1.0 };
                        let pixels = java_round(5.0 * c.surface_amount() * fine).max(1);
                        let at = v3(p.at.x(), top, p.at.z());
                        self.stamp_at(pos, Dir::Up, at, p.blood, pixels, Some(DOWN));
                    }
                } else {
                    p.at = v3(from.x(), p.at.y(), from.z());
                    p.vel = v3(p.vel.x() * -0.3, p.vel.y(), p.vel.z() * -0.3);
                }
            }
            self.pieces.push(p);
        }
    }
    fn spawn_fog(&mut self, at: V3, vel: V3, colour: i32, c: &Config) {
        let rng = &mut self.rng;
        let vx = vel.x() * 0.05 + rng.half() * 0.02;
        self.fogs.push(Fog {
            at,
            vel: v3(vx, vel.y() * 0.05 - 0.008, vel.z() * 0.05 + rng.half() * 0.02),
            age: 0,
            life: ((120 + rng.int(20) - 10) as f32 * c.fog_lifetime_multiplier()) as i32,
            size: (0.08 + rng.float() * 0.27) * c.fog_size_multiplier(),
            alpha: 0.25 * c.fog_opacity_multiplier(),
            sprite: rng.int(8),
            colour,
        });
    }
    fn move_fogs(&mut self) {
        let rng = &mut self.rng;
        self.fogs.retain_mut(|f| {
            let mut drift = |v: f64| v * 0.97 + rng.half() * 0.008 + rng.half() * 0.002;
            let (vx, vz) = (drift(f.vel.x()), drift(f.vel.z()));
            f.vel = v3(vx, f.vel.y() * 0.99 - 0.0005, vz);
            f.at = f.at + f.vel;
            f.vel = f.vel * 0.98;
            f.age += 2;
            f.at.0[1] = f.at.y().min(WATER_TOP - 0.1);
            if f.at.y() < 1.15 {
                (f.at.0[1], f.vel.0[1]) = (1.15, 0.0);
            }
            f.age < f.life
        });
    }

    // ---- the canvas ----

    fn lifetime(&self, c: &Config) -> i32 {
        let seconds = c.surfaces.drying_seconds();
        if self.kind == Kind::Drying { time_lapse(seconds) } else { (seconds * 20 / LIFETIME_DIVISOR).max(60) }
    }
    fn paint_life(&self, c: &Config) -> i32 {
        let forever = self.kind == Kind::Drying && c.surfaces.lasts_forever();
        self.lifetime(c) | if forever { FOREVER_BIT } else { 0 }
    }
    fn tile(&mut self, pos: [i32; 3], face: Dir, create: bool) -> Option<Id> {
        let middle = V3::of(pos).plus(0.5, 0.5, 0.5) + face.vec() * 0.5;
        self.s.tile_at(&self.stage, pos, face, middle, create)
    }
    /// `pour`: onto the floor below a place.
    fn pour(&mut self, at: V3, pixels: i32) {
        if let Some(pos) = self.stage.floor(at) {
            self.stamp_at(pos, Dir::Up, v3(at.x(), 1.0, at.z()), self.colour, pixels, Some(DOWN));
        }
    }
    fn powder_at(&mut self, at: V3, pixels: i32) {
        if let Some(pos) = self.stage.floor(at) {
            self.stamp_powder(pos, Dir::Up, v3(at.x(), 1.0, at.z()), pixels, self.colour);
        }
    }
    fn stamp_powder(&mut self, pos: [i32; 3], face: Dir, at: V3, n: i32, colour: i32) {
        let Some(id) = self.tile(pos, face, true) else { return };
        let px = self.s.tiles[&id].pixel(at);
        let ink = self.s.ink(colour);
        self.s.stamp_powder(&self.stage, id, px, n, &ink);
    }
    fn stamp_at(&mut self, pos: [i32; 3], face: Dir, at: V3, colour: i32, pixels: i32, travel: Option<V3>) {
        let Some(id) = self.tile(pos, face, true) else { return };
        let t = &self.s.tiles[&id];
        let ((px, py), pw, ph) = (t.pixel(at), t.pw, t.ph);
        let lean = travel
            .filter(|v| v.length_sqr() > 1.0e-6)
            .map_or((0.0, 0.0), |v| (v.normalize().dot(t.u), v.normalize().dot(t.v)));
        let ink = self.s.ink(colour);
        let (_, spill) = self.s.stamp(&self.stage, id, (px, py), pixels, &ink, lean);
        for (x, y) in spill {
            self.spill(id, x, y, colour);
        }
        if face != Dir::Up {
            return;
        }
        let over = |e: i32, max: i32| if e == 0 { -1 } else if e == max - 1 { max } else { e };
        let mut started = 0;
        for dx in -2..=2 {
            for dy in -2..=2 {
                let (ex, ey) = (px + dx, py + dy);
                let (ox, oy) = (over(ex, pw), over(ey, ph));
                let filled = self.s.tiles.get(&id).is_some_and(|t| t.filled(ex, ey));
                if started < 2 && filled && (ox, oy) != (ex, ey) && self.spill(id, ox, oy, colour) {
                    started += 1;
                }
            }
        }
    }
    /// `edgePoint`: the edge of the tile beside a pixel past it.
    fn edge(t: &CanvasTile, x: i32, y: i32) -> Option<(Dir, V3)> {
        let edge = Surfaces::edge_direction(t, x, y)?;
        let at = t.pixel_center(clamp_pixel(x, t.pw), clamp_pixel(y, t.ph));
        Some((edge, at + edge.vec() * (0.5 / f64::from(t.res))))
    }
    /// `spillCell`: true when it ran down a side or dripped off.
    fn spill(&mut self, id: Id, x: i32, y: i32, colour: i32) -> bool {
        let Some(t) = self.s.tiles.get(&id) else { return false };
        let Some((edge, p)) = Self::edge(t, x, y) else { return false };
        let (pos, face) = (t.pos, t.face);
        let source = (id, clamp_pixel(x, t.pw), clamp_pixel(y, t.ph));
        let next = beside(pos, edge);
        if self.stage.has(next) {
            if face == Dir::Up
                && let Some(n) = self.tile(next, face, true)
            {
                let (x, y) = self.s.tiles[&n].pixel(p);
                self.s.paint(&self.stage, n, x, y, colour);
            }
            return false;
        }
        if face == Dir::Up && self.s.s.walls_and_ceilings {
            let Some(side) = self.tile(pos, edge, true) else { return false };
            let column = self.s.tiles[&side].pixel(p).0;
            return self.s.start_staged_run(&self.stage, side, column, colour, source);
        }
        if face.level() && edge == Dir::Down {
            self.spawn(p.plus(0.0, -0.02, 0.0), v3(0.0, -0.05, 0.0), DROP).colour = colour;
            return true;
        }
        false
    }
    fn advance_runs(&mut self) {
        for (id, column, colour, volume) in self.s.advance_staged_runs(&self.stage) {
            let Some(t) = self.s.tiles.get(&id) else { continue };
            let p = t.pixel_center(column, t.ph - 1);
            let out = t.face.vec() * 0.03;
            let below = beside(beside(t.pos, Dir::Down), t.face);
            if self.stage.has(below) && !self.stage.has(beside(below, Dir::Up)) {
                let at = v3(p.x() + out.x(), f64::from(below[1] + 1), p.z() + out.z());
                self.stamp_at(below, Dir::Up, at, colour, volume.max(1), Some(DOWN));
            } else {
                let at = p.plus(out.x(), -0.05, out.z());
                self.spawn(at, v3(0.0, -0.05, 0.0), DROP).colour = colour;
            }
        }
    }
    fn relax(&mut self) {
        let all: Vec<Id> = self.s.tiles.keys().copied().collect();
        let mut done = 0;
        for k in 0..all.len() {
            let id = all[(self.s.relax_cursor + k) % all.len()];
            if done >= 12 || !self.s.tiles.get(&id).is_some_and(|t| t.active && t.face == Dir::Up) {
                continue;
            }
            done += 1;
            if !self.s.relax(&self.stage, id)
                && let Some(t) = self.s.tiles.get_mut(&id)
            {
                t.active = false;
            }
        }
        self.s.relax_cursor = (self.s.relax_cursor + done.max(1)) % all.len().max(1);
    }
    fn age(&mut self, c: &Config) {
        let mut gone = Vec::new();
        for (id, t) in &mut self.s.tiles {
            if t.age(self.now, &mut self.rng, c.surfaces.forever_fresh) {
                t.dirty = true;
            }
            if t.is_empty() {
                gone.push(*id);
            }
        }
        for id in gone {
            self.s.take(id);
        }
    }
    fn upload(&mut self) {
        let due = |t: &CanvasTile| t.dirty || t.slot < 0 || !t.ripples.is_empty();
        let ids: Vec<Id> = self.s.tiles.iter().filter(|(_, t)| due(t)).map(|(id, _)| *id).collect();
        for id in ids {
            self.s.refresh(&self.stage, id);
        }
        for effect in std::mem::take(&mut self.s.effects) {
            if let Effect::Upload { slot, w, h, rgba } = effect {
                self.pictures.insert(slot, Picture { w, h, rgba });
            }
        }
    }

    // ---- the words below ----

    pub fn caption(&self) -> Caption {
        let c = self.cfg();
        let s = &c.surfaces;
        let either = |on: bool, yes: &'static str, no: &'static str| Caption::Plain(vec![if on { yes } else { no }]);
        let lasted = |what: &'static str, shown: i32, seconds: i32| {
            let since = if self.kind == Kind::CoatDrying { self.loop_tick - HIT_AT } else { self.loop_tick }.max(0);
            let real = (f64::from(since) / f64::from(shown.max(1)) * f64::from(seconds) + 0.5).floor() as i32;
            Caption::Lasted(what, real.min(seconds), seconds)
        };
        let one = |key: &'static str| Caption::Plain(vec![key]);
        match self.kind {
            Kind::Hit => one("a_hit"),
            Kind::Drip => one("badly_hurt"),
            Kind::Death => either(self.mob.present, "a_killing_blow", "gone_to_dust"),
            Kind::Puddle => one("drops_landing_on_blocks"),
            Kind::Mix => either(s.mixing, "two_kinds_of_blood_meeting", "two_kinds_of_blood_mixing"),
            Kind::Footprints => one("walking_through_blood"),
            Kind::Water => one("bleeding_under_water"),
            Kind::Armor => either(self.on_armor, "on_the_iron_chestplate", "on_the_bare_leg"),
            Kind::Giblets => either(c.gore.giblets, "a_hard_hit", "a_hard_hit_giblets_are"),
            Kind::Weapons => {
                let mut words: Vec<_> = self.weapon_shown.iter().map(|w| WEAPONS[*w].1).collect();
                if !words.is_empty() && !c.directional.weapon_flavour {
                    words.push("flavour_is_off");
                }
                Caption::Plain(words)
            }
            Kind::Bone => one("bone_like_a_skeleton"),
            Kind::Metal => one("metal_like_an_iron_golem"),
            Kind::Wood => one("wood_like_the_creaking"),
            Kind::Ember => one("embers_like_a_blaze"),
            Kind::Spirit => one("sparks_like_an_allay"),
            Kind::Wind => one("wind_like_a_breeze"),
            Kind::Glow => either(c.kinds.glow, "glow_squid_ink_in_the", "in_the_dark_glow_is"),
            Kind::Rain => either(s.rain_washes, "rain_washing_it_away", "rain_washing_is_off"),
            Kind::Drying if s.lasts_forever() => either(s.forever_fresh, "forever_stays_fresh", "forever_dries_and_stays"),
            Kind::Drying => lasted("drying", self.lifetime(&c), s.drying_seconds()),
            Kind::CoatDrying => lasted("drying_on_the_body", self.coat_lifetime(), c.mob_coat.lifetime_seconds),
            Kind::Coat => either(c.mob_coat.enabled, "blood_that_stays_on_the", "blood_on_mobs_is_off"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Kind; 21] = [
        Kind::Hit, Kind::Drip, Kind::Death, Kind::Puddle, Kind::Footprints, Kind::Water, Kind::Armor, Kind::Giblets,
        Kind::Weapons, Kind::Bone, Kind::Metal, Kind::Wood, Kind::Ember, Kind::Spirit, Kind::Wind, Kind::Glow,
        Kind::Rain, Kind::Drying, Kind::Coat, Kind::CoatDrying, Kind::Mix,
    ];

    #[test]
    fn every_scene_plays() {
        for (kind, in_world) in ALL.into_iter().flat_map(|k| [(k, true), (k, false)]) {
            let mut scene = Preview::new(kind);
            scene.in_world = in_world;
            scene.config = Some(Arc::new(Config::defaults()));
            scene.show(&[Aspect::Drips, Aspect::Splash, Aspect::Directional, Aspect::Sweep, Aspect::Exit]);
            let (mut flew, mut stained) = (0usize, 0i32);
            for _ in 0..500 {
                scene.tick();
                flew = flew.max(scene.drops.len() + scene.pieces.len() + scene.fogs.len());
                stained = stained.max(scene.tiles().map(|(t, _)| t.count).sum::<i32>());
            }
            println!("{kind:?}: flew {flew}, stained {stained}");
            assert!(flew as i32 + stained > 0, "{kind:?}");
            assert!(stained < 4000 && flew < 2000, "{kind:?}: {stained}, {flew}");
        }
    }
}
