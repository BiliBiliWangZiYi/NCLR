//! `ClientBloodParticleSpawner.java`, `ClientBloodBurstTask.java` and `BloodSpray.java`: which
//! particles a hit, a death or a wound throws. What they do then is the particles' matter.

use crate::body::{Body, Who};
use crate::config::{self, Config};
use crate::hit::{HitContext, Weapon};
use crate::kinds::{BloodKind, Rgb};
use crate::vec::{Rng, V3, v3};

/// `BloodParticles`, and vanilla's smoke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Drip,
    Splash,
    Streak,
    /// `BLOOD_SPRAY`: splashed up by a foot.
    Spray,
    /// `BLOOD_DROP`: off a block.
    Drop,
    Fog,
    BoneChip,
    BoneDust,
    MetalFlake,
    WoodSplinter,
    Ember,
    SpiritSpark,
    WindPuff,
    /// `ARMOR_SPARK`, `BLOOD_MIST`, `GIBLET`
    ArmorSpark,
    Mist,
    Giblet,
    Smoke,
}

/// `Capture.Part`: what of a hit a particle belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    Drips,
    Splash,
    Directional,
    Exit,
    Flavour,
    #[default]
    Other,
}

/// `slamStain`: blood on the ground below a place.
#[derive(Clone, Copy, Debug)]
pub struct Stain {
    pub at: V3,
    pub colour: i32,
    pub pixels: i32,
    pub travel: Option<V3>,
}

/// `BloodParticle`'s thread locals: what the next particles are born with.
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub colour: Rgb,
    /// `shouldTransformToFog`
    pub fog: bool,
    /// `shouldDespawnInWater`
    pub melts: bool,
    pub size: f32,
    pub kind: BloodKind,
    pub glows: bool,
    pub paints: bool,
    /// `spawnExact`
    pub exact: bool,
    pub life_scale: f32,
    pub carry: Option<V3>,
    pub thrown: bool,
    pub streaks: bool,
    pub speed_scale: f32,
    /// `spawnVanishes`
    pub vanishes: bool,
    /// `chainDepth`: 1 for a drop off a block.
    pub depth: i32,
    /// Pixels it paints; 0 for as many as its size gives.
    pub carried: i32,
    /// It is gone below this; NaN for nowhere.
    pub floor: f64,
    /// `spawnLifeShare`
    pub life_share: f32,
    /// `clearsAtBirth`
    pub clears: u32,
    /// `currentPieceColour`; -1 for the blood's.
    pub piece: i32,
    /// `setBlownByBlasts(false)`
    pub calm: bool,
    /// `setThrowOfMob`: the speed and the upward share another mod gave this mob.
    pub throw: [f32; 2],
    /// `entitySizeMultiplier`
    pub mob_size: f32,
    pub part: Part,
}

impl Default for State {
    fn default() -> Self {
        Self {
            colour: Rgb([0.55, 0.03, 0.03]),
            fog: true,
            melts: false,
            size: 1.0,
            kind: BloodKind::Liquid,
            glows: false,
            paints: true,
            exact: false,
            life_scale: 1.0,
            carry: None,
            thrown: false,
            streaks: true,
            speed_scale: 1.0,
            vanishes: false,
            depth: 0,
            carried: 0,
            floor: f64::NAN,
            life_share: 0.0,
            clears: 0,
            piece: -1,
            calm: false,
            throw: [1.0; 2],
            mob_size: 1.0,
            part: Part::Other,
        }
    }
}

impl State {
    /// What every burst sets from the entity it comes from.
    pub fn of(body: &Body, colour: Rgb) -> Self {
        // `carryMotionOf`: not after a teleport.
        let carry = Some(body.moved).filter(|m| m.length_sqr() <= 1.5 * 1.5);
        Self {
            colour,
            fog: body.makes_fog(),
            melts: body.melts_in_water(),
            kind: body.kind(),
            glows: body.glows(),
            paints: body.stains(),
            streaks: body.flesh(),
            carry,
            throw: body.throw(),
            mob_size: body.particle_size(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Spawn {
    pub what: Kind,
    pub pos: V3,
    pub vel: V3,
    pub state: State,
    /// `BloodFogParticle.setScale`, `BloodMistParticle.setSize`
    pub fog_scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    /// `BloodSounds.hit`: how loud, whether it was the death.
    Hit { volume: f32, death: bool },
    /// `BloodSounds.splat`
    Splat(f32),
    /// `splat` anywhere, its size.
    SplatAt(V3, f32),
    Clank { at: V3, projectile: bool, dull: bool },
    Cough(V3),
    /// `playBloodSound` at a wound: its volume before the settings.
    WoundDrip(V3),
}

/// `BloodParticle.thrown`
pub fn thrown(v: V3, mob: [f32; 2]) -> V3 {
    let config = config::get();
    let (speed, up) = (config.throw_speed_multiplier() * mob[0], config.throw_up_multiplier() * mob[1]);
    let across = |c: f64| c * f64::from(speed);
    let y = if v.y() > 0.0 { v.y() * f64::from(speed) * f64::from(up) } else { across(v.y()) };
    v3(across(v.x()), y, across(v.z()))
}

/// One tick's particles, before the engine makes them.
pub struct Emitter<'a> {
    pub rng: &'a mut dyn Rng,
    /// Whether the block at a place is water.
    pub water: &'a dyn Fn([i32; 3]) -> bool,
    pub state: State,
    pub out: Vec<Spawn>,
    pub sounds: Vec<Sound>,
    /// Each row goes on until there is no ground below.
    pub stains: Vec<Vec<Stain>>,
    /// The mod's particles alive before this.
    pub alive: usize,
    /// `fogCount`: every fourth drop under water makes a cloud.
    pub fog_count: &'a mut u32,
    config: std::sync::Arc<Config>,
}

impl<'a> Emitter<'a> {
    pub fn new(
        rng: &'a mut dyn Rng,
        water: &'a dyn Fn([i32; 3]) -> bool,
        alive: usize,
        fog_count: &'a mut u32,
    ) -> Self {
        let config = config::get();
        Self { rng, water, state: State::default(), out: Vec::new(), sounds: Vec::new(), stains: Vec::new(), alive, fog_count, config }
    }

    /// `emitPlain`
    pub(crate) fn plain(&mut self, what: Kind, pos: V3, vel: V3, scale: f32) {
        if self.alive + self.out.len() < self.config.particle_budget() as usize {
            self.out.push(Spawn { what, pos, vel, state: self.state, fog_scale: scale });
        }
    }

    pub(crate) fn create(&mut self, what: Kind, pos: V3, vel: V3) {
        self.out.push(Spawn { what, pos, vel, state: self.state, fog_scale: 1.0 });
    }

    /// `emitThrown`
    fn throw(&mut self, what: Kind, pos: V3, vel: V3) {
        self.state.thrown = true;
        self.emit(what, pos, vel);
        self.state.thrown = false;
    }

    /// `emit(world, entity, splash, ...)`
    fn drop(&mut self, splash: bool, pos: V3, vel: V3) {
        self.throw(if splash { Kind::Splash } else { Kind::Drip }, pos, vel);
    }

    pub fn emit(&mut self, what: Kind, pos: V3, vel: V3) {
        if self.alive + self.out.len() >= self.config.particle_budget() as usize {
            return;
        }
        if self.state.kind.has_pieces() {
            self.pieces(what, pos, vel);
            return;
        }
        let size = self.state.size;
        if self.state.kind == BloodKind::Powder {
            self.state.size = size * 0.6;
        }
        if self.state.fog && self.near_water(pos) && self.config.underwater.transform_to_fog {
            self.fog(pos, vel);
        } else {
            self.create(what, pos, vel);
        }
        self.state.size = size;
    }

    /// `mergedFog`
    pub fn fog(&mut self, pos: V3, vel: V3) {
        let merge = self.fog_count.is_multiple_of(4);
        *self.fog_count = self.fog_count.wrapping_add(1);
        if merge {
            self.out.push(Spawn { what: Kind::Fog, pos, vel, state: self.state, fog_scale: 1.8 });
        }
    }

    /// `isPositionInWater`
    fn near_water(&self, pos: V3) -> bool {
        let block = pos.block();
        if (self.water)(block) {
            return true;
        }
        (0..3).any(|axis| {
            let inside = pos.0[axis] - f64::from(block[axis]);
            let mut next = block;
            next[axis] += if inside < 0.2 {
                -1
            } else if inside > 0.8 {
                1
            } else {
                return false;
            };
            (self.water)(next)
        })
    }

    /// `emitPiece`
    fn pieces(&mut self, what: Kind, pos: V3, vel: V3) {
        let amount = self.config.kinds.amount(self.state.kind);
        let whole = amount as i32;
        let count = whole + i32::from(self.rng.float() < amount - whole as f32);
        for i in 0..count {
            let f = if i == 0 { 1.0 } else { 0.8 + self.rng.double() * 0.4 };
            self.piece(what, pos, vel * f);
        }
    }

    /// `emitOnePiece`
    fn piece(&mut self, what: Kind, pos: V3, mut vel: V3) {
        let piece = match self.state.kind {
            BloodKind::Metal => Kind::MetalFlake,
            BloodKind::Spirit => Kind::SpiritSpark,
            BloodKind::Ember => {
                if self.config.kinds.ember_smoke && self.rng.float() < 0.2 {
                    self.create(Kind::Smoke, pos, v3(vel.x() * 0.1, 0.03, vel.z() * 0.1));
                    return;
                }
                Kind::Ember
            }
            BloodKind::Wind => {
                if self.rng.coin() {
                    return;
                }
                Kind::WindPuff
            }
            BloodKind::Wood => {
                if self.rng.float() < self.config.kinds.resin_share as f32 / 100.0 {
                    self.state.kind = BloodKind::Liquid;
                    self.create(what, pos, vel);
                    self.state.kind = BloodKind::Wood;
                    return;
                }
                Kind::WoodSplinter
            }
            _ => {
                let dust = if matches!(what, Kind::Splash | Kind::Streak) { 0.6 } else { 0.25 };
                if self.rng.float() < dust { Kind::BoneDust } else { Kind::BoneChip }
            }
        };
        if self.state.thrown {
            vel = thrown(vel, self.state.throw);
        }
        self.create(piece, pos, vel);
    }

    /// A random place around another: `(nextDouble() - 0.5) * reach` on each axis.
    pub(crate) fn around(&mut self, reach: [f64; 3]) -> V3 {
        V3(reach.map(|r| self.rng.half() * r))
    }

    // ---- ClientBloodParticleSpawner ----

    /// `spawnBloodOnDeath`
    pub fn death(&mut self, body: &Body, ctx: Option<&HitContext>) {
        let config = self.config.clone();
        let colour = body.colour(self.rng);
        self.state = State::of(body, colour);
        let middle = body.middle();
        let width = body.width as f32;
        let intensity = config.death_intensity_multiplier() * body.burst_intensity();
        let spread = f64::from(config.death_spread_multiplier());
        let drips = (30.0 * width * intensity) as i32;
        let mut splashes = (25.0 * width * intensity) as i32;
        self.sounds.push(Sound::Hit { volume: (0.3 + width * 0.2).min(1.0), death: true });
        let slow = if body.in_water { 0.3 } else { 1.0f32 };
        self.state.speed_scale = spread as f32 * slow;
        let slowed = f64::from(slow);
        for _ in 0..drips {
            let x = self.rng.half() * body.width * 1.8 * spread;
            let y = self.rng.double() * body.height * 0.8;
            let z = self.rng.half() * body.width * 1.8 * spread;
            let vx = self.rng.half() * 0.4 * spread;
            let vy = (-0.5 - self.rng.double() * 1.5) * slowed;
            let vz = self.rng.half() * 0.4 * spread;
            self.throw(Kind::Drip, middle + v3(x, y, z), v3(vx, vy, vz));
        }
        if let Some(ctx) = ctx.filter(|c| c.weapon == Weapon::Explosion) {
            self.radial_burst(body, ctx, round(splashes as f32 * HitContext::BLAST_BLOOD), slow);
            splashes = 0;
        } else if let Some(ctx) = ctx.filter(|c| self.is_directional(c)) {
            let directional = round(splashes as f32 * config.directional_share());
            self.exit_spray(body, ctx, directional, slow, true, 1.0);
            if config.directional.entry_spatter {
                self.entry_spatter(body, ctx, (directional / 6).max(1), slow);
            }
            splashes -= directional;
        }
        for _ in 0..splashes {
            let angle = self.rng.double() * std::f64::consts::TAU;
            let radius = (0.2 + self.rng.double() * body.width * 1.2) * spread;
            let y = (self.rng.double() - 0.3) * body.height * 0.6;
            let speed = (0.3 + self.rng.double() * 0.4) * spread;
            let vy = (-0.2 - self.rng.double() * 0.6) * slowed;
            let at = middle + v3(angle.cos() * radius, y, angle.sin() * radius);
            self.throw(Kind::Splash, at, v3(angle.cos() * speed, vy, angle.sin() * speed));
        }
    }

    /// `spawnBloodForLowHealth`, for a body under the threshold; `wound` is where it was hit, `limb` whether it is
    /// seen on the body. `seep` gives the blood to the coat of a body that has a wound.
    pub fn low_health(&mut self, body: &Body, wound: Option<V3>, limb: bool, seep: &mut dyn FnMut(i32) -> bool) {
        let config = self.config.clone();
        let health = body.health / body.max_health;
        let threshold = config.low_health_threshold();
        if body.kind() == BloodKind::Powder || health > threshold {
            return;
        }
        let colour = body.colour(self.rng);
        self.state = State::of(body, colour);
        let frequent = health < threshold * 0.5;
        // An infinite chance (a frequency of 0) is Java's largest int.
        let chance = ((if frequent { 6.0 } else { 10.0 }) / config.drip_frequency_multiplier()) as i32;
        if self.rng.int(chance.max(1)) != 0 {
            return;
        }
        let mut at = body.pos + v3(0.0, body.height * 0.6, 0.0);
        let mut spread = body.width * 0.8;
        if let Some(wound) = wound {
            at = wound;
            spread = 0.08 + body.width * 0.1;
        }
        if body.health <= 0.0 && !limb {
            at = body.pos + v3(0.0, 0.15, 0.0);
            spread = body.width * 1.2;
        }
        if self.rng.int(5) == 0 && !body.in_water {
            self.sounds.push(Sound::WoundDrip(at));
        }
        let slow = if body.in_water { f64::from(0.4f32) } else { 1.0 };
        let intensity = config.drip_intensity_multiplier() * body.drip_intensity();
        let drips = ((if frequent { 3 } else { 2 }) as f32 * intensity) as i32;
        if seep(drips.max(1)) {
            return;
        }
        for _ in 0..drips {
            let offset = self.around([spread, 0.2, spread]);
            let vx = self.rng.half() * 0.1;
            let vy = (-1.5 - self.rng.double() * 0.5) * slow;
            let vz = self.rng.half() * 0.1;
            self.emit(Kind::Drip, at + offset, v3(vx, vy, vz));
        }
        if health < threshold * 0.3 {
            let splashes = ((self.rng.int(2) + 1) as f32 * intensity) as i32;
            for _ in 0..splashes {
                let x = self.rng.half() * spread * 0.75;
                let z = self.rng.half() * spread * 0.75;
                let vx = self.rng.half() * 0.15;
                let vz = self.rng.half() * 0.15;
                let vy = (-1.2 - self.rng.double() * 0.4) * slow;
                self.emit(Kind::Splash, at + v3(x, -0.1, z), v3(vx, vy, vz));
            }
        }
    }

    // ---- BloodSpray ----

    pub(crate) fn is_directional(&self, ctx: &HitContext) -> bool {
        ctx.direction.is_some()
            && !matches!(ctx.weapon, Weapon::Explosion | Weapon::Fall)
            && self.config.directional.enabled
    }

    fn exit_spray(&mut self, body: &Body, ctx: &HitContext, mut count: i32, slow: f32, first: bool, share: f32) {
        let Some(direction) = ctx.direction else { return };
        let flavour = self.config.directional.weapon_flavour;
        let weapon = if flavour { ctx.style } else { Weapon::Other };
        let amount = self.config.master_amount() * share;
        if first && body.kind() == BloodKind::Liquid {
            self.state.part = Part::Flavour;
            match weapon {
                Weapon::Blade => self.sweep(body, ctx, direction, slow, amount),
                Weapon::Arrow => self.pierce(body, ctx, direction, slow, amount),
                Weapon::Spear => self.skewer(body, ctx, direction, slow, amount),
                Weapon::Mace => {
                    self.sounds.push(Sound::Splat(if ctx.smash { 1.0 } else { 0.5 }));
                    self.slam_stain(body, ctx, share);
                    if ctx.smash {
                        self.explosion(body, slow, amount, 750.0, 1.0);
                    } else {
                        self.shockwave(body, ctx, slow, amount);
                    }
                }
                Weapon::Axe if ctx.severity > 0.5 => self.slam_stain(body, ctx, share),
                _ => {}
            }
            self.state.part = Part::Splash;
            let blunt = matches!(weapon, Weapon::Mace | Weapon::Axe);
            if !ctx.smash && ctx.severity > if blunt { 0.35 } else { 0.5 } {
                self.geyser(body, ctx, slow, amount);
            }
        }
        self.state.part = Part::Directional;
        if count <= 0 {
            return;
        }
        let mut speed = 0.28 + 0.45 * ctx.severity;
        let (mut lateral, mut vertical, mut up, mut size) = (0.35f32, 0.30f32, 0.06f32, 1.0f32);
        match weapon {
            Weapon::Blade => (lateral, vertical, up) = (0.75, 0.12, 0.05),
            Weapon::Axe => {
                speed *= 0.9;
                (lateral, vertical, up, size) = (0.4, 0.35, -0.02, 1.35);
                count = (count * 3 / 4).max(1);
            }
            Weapon::Arrow => {
                speed *= 1.4;
                (lateral, vertical, up) = (0.18, 0.15, 0.02);
            }
            Weapon::Spear => {
                speed *= 0.8;
                (lateral, vertical, up, size) = (0.2, 0.25, -0.02, 1.2);
            }
            Weapon::Mace => {
                speed *= 1.15;
                (lateral, vertical, up) = (1.0, 0.1, -0.15);
            }
            _ => {}
        }
        if ctx.crit {
            lateral *= 0.7;
            vertical *= 0.7;
            speed *= 1.15;
        }
        if ctx.overkill {
            speed *= 1.25;
            count += count / 2;
        }
        let back = direction * -1.0;
        let side = back.side();
        let mace = weapon == Weapon::Mace;
        let from = if mace {
            body.pos + v3(0.0, 0.15, 0.0)
        } else {
            ctx.wound.unwrap_or_else(|| ctx.entry(body))
        };
        let (hw, hh) = (body.width * 0.5, body.height * 0.5);
        let (spread_u, spread_v) = if ctx.wound.is_some() { (0.15, 0.15) } else { (0.8, 0.9) };
        let before = self.state.size;
        self.state.size = before * size;
        for i in 0..count {
            let ox = self.rng.half() * hw * spread_u;
            let oy = self.rng.half() * hh * spread_v;
            let mut p = from + side * ox + v3(0.0, oy, 0.0);
            if mace {
                let x = self.rng.half() * hw;
                p = from + v3(x, 0.0, self.rng.half() * hw);
            }
            let s = f64::from(speed) * (0.6 + self.rng.double() * 0.8);
            let v = if mace {
                let x = (self.rng.double() * std::f64::consts::TAU).cos();
                v3(x, 0.0, (self.rng.double() * std::f64::consts::TAU).sin()) * s
            } else {
                back * s
            };
            let v = v + side * (self.rng.half() * 2.0 * f64::from(lateral) * s);
            let v = v + v3(0.0, self.rng.half() * 2.0 * f64::from(vertical) * s + f64::from(up), 0.0);
            self.drop(i % 3 != 0, p, v * f64::from(slow));
        }
        self.state.size = before;
    }

    /// A direction turned by up to `reach` to either side.
    fn turned(&mut self, direction: V3, reach: f64) -> V3 {
        let angle = (self.rng.double() * 2.0 - 1.0) * reach;
        (direction * angle.cos() + direction.side() * angle.sin()).normalize()
    }

    fn sweep(&mut self, body: &Body, ctx: &HitContext, direction: V3, slow: f32, amount: f32) {
        let back = direction * -1.0;
        let from = ctx.wound.unwrap_or_else(|| ctx.entry(body)) + v3(0.0, body.height * 0.05, 0.0);
        let charge = 0.25 + 0.75 * ctx.charge;
        let count = round((3.0 + ctx.severity * 6.0 + if ctx.crit { 2.0 } else { 0.0 }) * charge * amount);
        let arc = f64::from(if ctx.crit { 40.0f32 } else { 60.0 }).to_radians();
        let speed = f64::from((0.20 + 0.16 * ctx.severity) * (0.6 + 0.4 * ctx.charge));
        for _ in 0..count {
            let dir = self.turned(back, arc);
            let s = speed * (0.7 + self.rng.double() * 0.6);
            let v = dir * s + v3(0.0, 0.01 + self.rng.double() * 0.03, 0.0);
            let p = from + back.side() * (self.rng.half() * body.width * 0.6);
            let p = p + v3(0.0, self.rng.half() * 0.25, 0.0);
            self.throw(Kind::Streak, p, v * f64::from(slow));
        }
    }

    fn geyser(&mut self, body: &Body, ctx: &HitContext, slow: f32, amount: f32) {
        let count = round((4.0 + ctx.severity * 8.0) * (0.4 + 0.6 * ctx.charge) * amount);
        let from = ctx.wound.unwrap_or(body.pos + v3(0.0, body.height * 0.7, 0.0));
        let speed = f64::from(0.30 + 0.35 * ctx.severity);
        (self.state.exact, self.state.life_scale) = (true, 2.0);
        for i in 0..count {
            let s = speed * (0.6 + self.rng.double() * 0.6);
            let a = self.rng.double() * std::f64::consts::TAU;
            let tilt = self.rng.double() * 0.25;
            let p = from + self.around([0.2, 0.15, 0.2]);
            self.drop(i % 2 == 0, p, v3(a.cos() * tilt * s, s, a.sin() * tilt * s) * f64::from(slow));
        }
        (self.state.exact, self.state.life_scale) = (false, 1.0);
    }

    /// A mace's smash: `SMASH_DROPS`.
    pub(crate) fn explosion(&mut self, body: &Body, slow: f32, amount: f32, drops: f32, faster: f64) {
        let middle = body.middle();
        (self.state.exact, self.state.life_scale) = (true, 2.5);
        for i in 0..round(drops * amount) {
            let mut z = self.rng.double() * 2.0 - 1.0;
            let a = self.rng.double() * std::f64::consts::TAU;
            let r = (1.0 - z * z).sqrt();
            if z < 0.0 && self.rng.int(10) < 7 {
                z = -z;
            }
            let s = (0.35 + self.rng.double() * 0.75) * faster;
            let p = middle + self.around([body.width, body.height, body.width]);
            self.drop(i % 5 != 0, p, v3(r * a.cos() * s, z * s, r * a.sin() * s) * f64::from(slow));
        }
        (self.state.exact, self.state.life_scale) = (false, 1.0);
    }

    fn pierce(&mut self, body: &Body, ctx: &HitContext, direction: V3, slow: f32, amount: f32) {
        let mut exit = ctx.exit(body);
        if let Some(wound) = ctx.wound {
            exit = v3(exit.x(), wound.y(), exit.z());
        }
        let speed = f64::from(0.22 + 0.22 * ctx.severity);
        for _ in 0..round((2.0 + ctx.severity * 5.0) * amount) {
            let dir = self.turned(direction, 12f64.to_radians());
            let s = speed * (0.7 + self.rng.double() * 0.6);
            let v = dir * s + v3(0.0, 0.01 + self.rng.double() * 0.03, 0.0);
            let p = exit + direction.side() * (self.rng.half() * 0.15);
            let p = p + v3(0.0, self.rng.half() * 0.15, 0.0);
            self.throw(Kind::Streak, p, v * f64::from(slow));
        }
    }

    fn skewer(&mut self, body: &Body, ctx: &HitContext, direction: V3, slow: f32, amount: f32) {
        let side = direction.side();
        let entry = ctx.wound.unwrap_or_else(|| ctx.entry(body));
        let exit = ctx.exit(body);
        let exit = v3(exit.x(), entry.y(), exit.z());
        if ctx.damage >= 5.0 || ctx.crit || ctx.overkill {
            let count = round((5.0 + ctx.severity * 10.0 + if ctx.crit { 3.0 } else { 0.0 }) * amount);
            let speed = f64::from(0.26 + 0.34 * ctx.severity);
            for i in 0..count {
                let dir = self.turned(direction, 9f64.to_radians());
                let s = speed * (0.6 + self.rng.double() * 0.7);
                let v = dir * s + v3(0.0, 0.02 + self.rng.double() * 0.05, 0.0);
                let p = exit + side * (self.rng.half() * 0.12);
                let p = p + v3(0.0, self.rng.half() * 0.12, 0.0);
                self.throw(if i % 2 == 0 { Kind::Streak } else { Kind::Splash }, p, v * f64::from(slow));
            }
        }
        let back = direction * -1.0;
        let before = self.state.size;
        self.state.size = before * 1.4;
        for i in 0..round((4.0 + ctx.severity * 6.0) * amount) {
            let s = 0.03 + self.rng.double() * 0.07;
            let v = back * s + side * (self.rng.half() * 0.04);
            let v = v + v3(0.0, -0.02 - self.rng.double() * 0.04, 0.0);
            let p = entry + side * (self.rng.half() * 0.08);
            let p = p + v3(0.0, self.rng.half() * 0.08, 0.0);
            self.drop(i % 2 == 0, p, v * f64::from(slow));
        }
        self.state.size = before;
    }

    fn slam_stain(&mut self, body: &Body, ctx: &HitContext, share: f32) {
        let config = self.config.clone();
        if !config.surfaces.enabled {
            return;
        }
        let colour = self.state.colour.0.iter().fold(0, |out, c| out << 8 | (c * 255.0) as i32);
        let charge = 0.2 + 0.8 * ctx.charge * ctx.charge;
        let side = config.surfaces.resolution as f32;
        let scale = side * side / 256.0 * config.surface_amount() * charge * share;
        let eager = 0.4 + 0.6 * ctx.charge;
        let reach = (0.8 + body.width * 0.8 + f64::from(ctx.severity) * 1.4) * f64::from(eager);
        for i in 0..3 {
            let at = if i == 0 { body.pos } else { body.pos + self.around([0.6, 0.0, 0.6]) };
            let pixels = if i == 0 { 90.0 + ctx.severity * 110.0 } else { 30.0 + ctx.severity * 40.0 };
            let pixels = round(pixels * scale).max(8);
            self.stains.push(vec![Stain { at, colour, pixels, travel: None }]);
        }
        let spokes = round((8.0 + ctx.severity * 8.0) * eager);
        for i in 0..spokes {
            let a = (f64::from(i) + self.rng.double()) * std::f64::consts::TAU / f64::from(spokes);
            let out = v3(a.cos(), 0.0, a.sin());
            let length = reach * (0.4 + self.rng.double() * 0.6);
            let (mut row, mut r) = (Vec::new(), 0.35);
            while r <= length {
                let falloff = (1.0 - r / (length + 0.3)) as f32;
                let much = 10.0 + self.rng.int(10) as f32 + ctx.severity * 26.0;
                let pixels = round(much * falloff * scale).max(3);
                row.push(Stain { at: body.pos + out * r, colour, pixels, travel: Some(out) });
                r += 0.45;
            }
            self.stains.push(row);
        }
    }

    fn shockwave(&mut self, body: &Body, ctx: &HitContext, slow: f32, amount: f32) {
        let from = body.pos + v3(0.0, 0.25, 0.0);
        let count = round((8.0 + ctx.severity * 10.0) * (0.25 + 0.75 * ctx.charge) * amount);
        let speed = f64::from((0.5 + 0.6 * ctx.severity) * (0.6 + 0.4 * ctx.charge));
        for _ in 0..count {
            let a = self.rng.double() * std::f64::consts::TAU;
            let s = speed * (0.6 + self.rng.double() * 0.7);
            let v = v3(a.cos() * s, 0.04 + self.rng.double() * 0.10, a.sin() * s);
            let p = from + v3(a.cos() * 0.3, self.rng.double() * 0.3, a.sin() * 0.3);
            self.throw(Kind::Streak, p, v * f64::from(slow));
        }
    }

    fn entry_spatter(&mut self, body: &Body, ctx: &HitContext, mut count: i32, slow: f32) {
        let Some(direction) = ctx.direction.filter(|_| count > 0) else { return };
        self.state.part = Part::Exit;
        let side = direction.side();
        let mut exit = ctx.exit(body);
        if let Some(wound) = ctx.wound {
            exit = v3(exit.x(), wound.y(), exit.z());
        }
        let mut speed = 0.10 + 0.16 * ctx.severity;
        if ctx.style == Weapon::Arrow {
            speed *= 1.5;
            count += count / 2;
        }
        if ctx.style == Weapon::Spear {
            speed *= 1.8;
            count *= 2;
        }
        let speed = f64::from(speed);
        for _ in 0..count {
            let p = exit + side * (self.rng.half() * body.width * 0.5 * 0.4);
            let p = p + v3(0.0, self.rng.half() * 0.2, 0.0);
            let v = direction * (speed * (0.5 + self.rng.double())) + side * (self.rng.half() * speed);
            let v = v + v3(0.0, self.rng.double() * 0.05, 0.0);
            self.drop(false, p, v * f64::from(slow));
        }
    }

    fn radial_burst(&mut self, body: &Body, ctx: &HitContext, count: i32, slow: f32) {
        let explosion = ctx.weapon == Weapon::Explosion;
        let hw = body.width * 0.5;
        let mut from = body.pos + v3(0.0, if explosion { body.height * 0.5 } else { 0.1 }, 0.0);
        let mut speed = if explosion { 0.35 } else { 0.18 } + 0.3 * ctx.severity;
        let towards = ctx.direction.filter(|_| explosion).map(|d| d * -1.0);
        if let Some(t) = towards {
            from = from + v3(t.x() * hw, 0.0, t.z() * hw);
            speed *= 0.5 * (1.0 + ctx.blast);
        }
        for i in 0..count {
            let a = self.rng.double() * std::f64::consts::TAU;
            let s = f64::from(speed) * (0.5 + self.rng.double());
            let vy = if explosion { self.rng.double() * s * 1.2 } else { self.rng.double() * 0.04 };
            let mut v = v3(a.cos() * s, vy, a.sin() * s);
            if let Some(t) = towards {
                v = v + v3(t.x(), 0.0, t.z()) * (s * 0.25);
            }
            let p = from + self.around([hw, if explosion { body.height * 0.6 } else { 0.1 }, hw]);
            self.drop(i % 2 == 0, p, v * f64::from(slow));
        }
    }
}

/// `Math.round(float)`
fn round(value: f32) -> i32 {
    crate::kinds::java_round(value)
}

/// `ClientBloodBurstTask`: a hit's blood over a few ticks.
#[derive(Clone, Debug)]
pub struct Burst {
    pub entity: i32,
    ctx: HitContext,
    colour: Rgb,
    in_water: bool,
    ticks: i32,
    left: i32,
    share: f32,
    sounded: bool,
}

impl Burst {
    /// `share`: how much of the blood gets through the armour.
    pub fn new(body: &Body, ctx: HitContext, share: f32, rng: &mut dyn Rng) -> Self {
        let damage = ctx.damage;
        let ticks = if damage < 3.0 {
            3 + (damage * 0.5) as i32
        } else {
            3 + (13.0 * (damage / 20.0).min(1.0)) as i32
        };
        let mut ticks = ((ticks as f32 * config::get().burst_duration_multiplier()) as i32).max(1);
        if ctx.weapon == Weapon::Explosion {
            ticks = ticks.min(2);
        }
        if body.kind().is_solid() {
            ticks = 1;
        }
        let colour = body.colour(rng);
        Self { entity: body.id, ctx, colour, in_water: body.in_water, ticks, left: ticks, share, sounded: false }
    }

    /// `tick`, not while paused: `wound` is where the wound is now. False when it is over.
    pub fn tick(&mut self, e: &mut Emitter<'_>, body: &Body, wound: Option<V3>) -> bool {
        if self.left <= 0 || body.health <= 0.0 {
            return false;
        }
        let config = e.config.clone();
        let ctx = &self.ctx;
        let damage = ctx.damage;
        e.state = State::of(body, self.colour);
        if !self.sounded {
            e.sounds.push(Sound::Hit { volume: (0.4 + damage * 0.02).min(1.0), death: false });
            self.sounded = true;
        }
        let wound = wound.filter(|_| ctx.wound.is_some());
        let patch = 0.06 + body.width * 0.12;
        let spread = config.burst_spread_multiplier();
        let mut intensity = config.burst_intensity_multiplier() * self.share * body.burst_intensity();
        if ctx.weapon == Weapon::Explosion {
            intensity *= HitContext::BLAST_BLOOD;
        }
        let factor = f64::from((damage / 10.0).min(2.0) * spread);
        let tick = self.ticks - self.left;
        let share_of = |total: i32| {
            let part = |t: i32| i64::from(total) * i64::from(t) / i64::from(self.ticks);
            (part(tick + 1) - part(tick)) as i32
        };
        let drips = share_of(((1 + (damage * 1.2) as i32).min(15) as f32 * intensity) as i32);
        let mut splashes = share_of(((1 + (damage * 1.8) as i32).min(23) as f32 * intensity) as i32);
        let slow = if self.in_water { 0.3f32 } else { 1.0 };
        let slowed = f64::from(slow);
        e.state.speed_scale = spread * slow;
        let place = |e: &mut Emitter<'_>| match wound {
            Some(wound) => wound + e.around([2.0 * patch; 3]),
            None => {
                let x = e.rng.double() * body.width;
                let y = e.rng.double() * body.height;
                let z = e.rng.double() * body.width;
                body.pos + v3(x - body.width * 0.5, y, z - body.width * 0.5)
            }
        };
        e.state.part = Part::Drips;
        for _ in 0..drips {
            let at = place(e);
            let vx = e.rng.half() * 0.2 * factor;
            let vy = (-1.2 - e.rng.double() * 0.8 * factor) * slowed;
            let vz = e.rng.half() * 0.2 * factor;
            e.throw(Kind::Drip, at, v3(vx, vy, vz));
        }
        let first = self.left == self.ticks;
        if matches!(ctx.weapon, Weapon::Explosion | Weapon::Fall) {
            e.radial_burst(body, ctx, splashes, slow);
            splashes = 0;
        } else if e.is_directional(ctx) {
            let directional = round(splashes as f32 * config.directional_share());
            e.exit_spray(body, ctx, directional, slow, first, self.share);
            if config.directional.entry_spatter && first {
                let count = round((2 + (ctx.severity * 3.0) as i32) as f32 * self.share);
                e.entry_spatter(body, ctx, count, slow);
            }
            splashes -= directional;
        }
        e.state.part = Part::Splash;
        for _ in 0..splashes {
            let at = place(e);
            let angle = e.rng.double() * std::f64::consts::TAU;
            let speed = (0.1 + e.rng.double() * 0.15) * factor;
            let vy = (-0.8 - e.rng.double() * 0.6) * factor * slowed;
            e.throw(Kind::Splash, at, v3(angle.cos() * speed * 0.5, vy, angle.sin() * speed * 0.5));
        }
        self.left -= 1;
        self.left > 0
    }
}

/// `dripLowHealth`'s tests on an entity, `last_damage` in milliseconds.
pub fn drips_now(body: &Body, since_damage_ms: i64, may_bleed: bool, environmental: bool) -> bool {
    let config = config::get();
    config.general.mod_enabled
        && config.particles.low_health_drip
        && body.health <= body.max_health * config.low_health_threshold()
        && since_damage_ms <= config.drip_window_ms()
        && (body.who == Who::Mob || may_bleed)
        && !environmental
        && body.drips_at_low_health()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::hit::{Attacker, Living, Source};

    pub(crate) struct Lcg(pub u64);
    impl Rng for Lcg {
        fn double(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
        fn float(&mut self) -> f32 {
            (self.double() as f32).min(0.999_999)
        }
        fn int(&mut self, bound: i32) -> i32 {
            (self.double() * f64::from(bound)) as i32
        }
    }

    fn zombie() -> Body {
        Body {
            id: 7,
            kind_id: "minecraft:zombie".into(),
            who: Who::Mob,
            pos: v3(0.0, 64.0, 0.0),
            moved: V3::default(),
            width: 0.6,
            height: 1.95,
            health: 13.0,
            max_health: 20.0,
            in_water: false,
            hurt_time: 10,
            hurt_dir: 0.0,
            y_rot: 0.0,
            y_body_rot: 0.0,
            skin: None,
        }
    }

    fn sword(at: V3) -> Source {
        let living = Living { eye_y: 65.6, on_ground: true, ..Living::default() };
        let who = Attacker { id: 1, pos: at, me: true, living: Some(living), flight: None };
        Source { kind: "minecraft:player_attack".into(), direct: Some(who.clone()), attacker: Some(who), ..Source::default() }
    }

    #[test]
    fn a_hit_from_the_north_wounds_the_north_side() {
        let body = zombie();
        let ctx = HitContext::of(&body, 7.0, Some(&sword(v3(0.0, 64.0, -2.0))), false, 20.0, None, None);
        let direction = ctx.direction.unwrap();
        assert!(direction.z() > 0.9 && direction.x().abs() < 1e-9, "{direction:?}");
        let wound = ctx.wound.unwrap();
        assert!((wound.z() + 0.24).abs() < 1e-6, "{wound:?}");
        assert!(ctx.severity > 0.34 && ctx.severity < 0.36 && !ctx.overkill);
    }

    #[test]
    fn a_burst_ends_and_throws_all_its_blood() {
        let body = zombie();
        let (mut rng, mut clouds) = (Lcg(1), 0);
        let ctx = HitContext::of(&body, 7.0, None, false, 20.0, None, None);
        let mut burst = Burst::new(&body, ctx, 1.0, &mut rng);
        assert_eq!(burst.ticks, 7);
        let mut e = Emitter::new(&mut rng, &|_| false, 0, &mut clouds);
        let mut ticks = 1;
        while burst.tick(&mut e, &body, None) {
            ticks += 1;
        }
        // No source: nothing directional, so min(1 + 8, 15) drips and min(1 + 12, 23) splashes.
        let share = config::get().burst_intensity_multiplier();
        assert_eq!(ticks, 7);
        let count = |k| e.out.iter().filter(|s| s.what == k).count();
        assert_eq!(count(Kind::Drip), (9.0 * share) as usize);
        assert_eq!(count(Kind::Splash), (13.0 * share) as usize);
        assert_eq!(e.sounds.len(), 1);
    }

    #[test]
    fn under_water_every_fourth_drop_is_a_cloud() {
        let body = Body { in_water: true, ..zombie() };
        let (mut rng, mut clouds) = (Lcg(2), 0);
        let mut e = Emitter::new(&mut rng, &|_| true, 0, &mut clouds);
        e.state = State::of(&body, Rgb::DEFAULT);
        for _ in 0..8 {
            e.emit(Kind::Drip, body.pos, V3::default());
        }
        assert!(e.out.len() == 2 && e.out.iter().all(|s| s.what == Kind::Fog));
    }

    #[test]
    fn the_budget_holds() {
        let (mut rng, mut clouds) = (Lcg(3), 0);
        let budget = config::get().particle_budget() as usize;
        let mut e = Emitter::new(&mut rng, &|_| false, budget - 3, &mut clouds);
        for _ in 0..10 {
            e.emit(Kind::Drip, V3::default(), V3::default());
        }
        assert_eq!(e.out.len(), 3);
    }
}
