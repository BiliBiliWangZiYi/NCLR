// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Small tumbling cubes: snow falling, embers over the campfire, and snow thrown up.
use super::{
    fnr_dreams_fx::Vertex,
    fnr_dreams_mth::{self as mth, DEG, Dice, lerp},
};
use glam::{Mat3, Quat, Vec3};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Sphere,
    Box,
    Disc,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Heading {
    Up,
    Down,
    Outward,
    /// The way the emitter points.
    Forward,
}

/// How a kind of particle is born and moves.
pub struct Effect {
    shape: Shape,
    radius: f32,
    burst: usize,
    rate: f32,
    /// Negative: for ever.
    duration: f32,
    life: [f32; 2],
    size: [f32; 2],
    size_random: f32,
    colors: &'static [u32],
    /// Each keeps one of the colours, rather than going through them.
    random_color: bool,
    alpha: [f32; 2],
    fade_start: f32,
    heading: Heading,
    speed: [f32; 2],
    spread: f32,
    gravity: f32,
    drag: f32,
    turbulence: f32,
    spin: [f32; 2],
    /// Added to the picture instead of covering it.
    glows: bool,
}

pub static SNOWFALL: Effect = Effect {
    shape: Shape::Box,
    radius: 13.0,
    burst: 600,
    rate: 80.0,
    duration: -1.0,
    life: [7.0, 11.0],
    size: [0.05, 0.05],
    size_random: 0.4,
    colors: &[0xF2F6FF, 0xE4ECFA],
    random_color: true,
    alpha: [0.95, 0.0],
    fade_start: 0.85,
    heading: Heading::Down,
    speed: [0.6, 1.1],
    spread: 12.0,
    gravity: 0.0,
    drag: 0.0,
    turbulence: 0.5,
    spin: [20.0, 90.0],
    glows: false,
};

pub static EMBERS: Effect = Effect {
    shape: Shape::Disc,
    radius: 0.35,
    burst: 0,
    rate: 10.0,
    duration: -1.0,
    life: [1.2, 2.6],
    size: [0.05, 0.0],
    size_random: 0.4,
    colors: &[0xFFD27A, 0xF2662A, 0x7A1E0E],
    random_color: false,
    alpha: [1.0, 0.0],
    fade_start: 0.0,
    heading: Heading::Up,
    speed: [0.5, 1.4],
    spread: 18.0,
    gravity: -0.5,
    drag: 0.6,
    turbulence: 1.6,
    spin: [40.0, 200.0],
    glows: true,
};

/// The fox lands in the snow, or pulls itself out.
pub static SNOW_PUFF: Effect = Effect {
    radius: 0.25,
    life: [0.5, 1.0],
    size: [0.07, 0.02],
    spread: 55.0,
    ..burst(34, 0.25, 0.07, [1.4, 3.2], 7.0)
};
/// A snowball comes apart in the hand.
pub static BREAK: Effect = burst(16, 0.12, 0.045, [0.8, 1.8], 5.0);
pub static PACK: Effect = burst(5, 0.08, 0.035, [0.4, 1.0], 5.0);
/// It hits something.
pub static SHATTER: Effect = Effect { heading: Heading::Forward, spread: 70.0, ..burst(20, 0.05, 0.045, [1.5, 3.4], 9.0) };
pub static POWDER: Effect = Effect {
    heading: Heading::Forward,
    spread: 85.0,
    size: [0.1, 0.2],
    alpha: [0.8, 0.0],
    life: [0.5, 0.9],
    spin: [20.0, 90.0],
    ..burst(8, 0.1, 0.1, [0.3, 0.9], -0.3)
};
/// An animal shakes the snow off.
pub static SHAKE_OFF: Effect = Effect { heading: Heading::Outward, ..burst(10, 0.3, 0.06, [1.6, 3.4], 8.0) };

const fn burst(count: usize, radius: f32, size: f32, speed: [f32; 2], gravity: f32) -> Effect {
    Effect {
        shape: Shape::Sphere,
        radius,
        burst: count,
        rate: 0.0,
        duration: 0.1,
        life: [0.4, 0.9],
        size: [size, size * 0.3],
        size_random: 0.4,
        colors: &[0xF4F7FF, 0xDCE4F2],
        random_color: true,
        alpha: [1.0, 0.0],
        fade_start: 0.0,
        heading: Heading::Up,
        speed,
        spread: 60.0,
        gravity,
        drag: 0.4,
        turbulence: 0.0,
        spin: [60.0, 240.0],
        glows: false,
    }
}

const fn glow(colors: &'static [u32], rate: f32, life: [f32; 2], size: f32, speed: [f32; 2]) -> Effect {
    Effect {
        shape: Shape::Sphere,
        radius: 0.7,
        burst: 0,
        rate,
        duration: -1.0,
        life,
        size: [size, 0.0],
        size_random: 0.3,
        colors,
        random_color: false,
        alpha: [1.0, 0.0],
        fade_start: 0.0,
        heading: Heading::Outward,
        speed,
        spread: 35.0,
        gravity: 0.0,
        drag: 1.2,
        turbulence: 0.0,
        spin: [90.0, 360.0],
        glows: true,
    }
}

/// The air rushing past the player as they fall.
pub static WIND: Effect = Effect {
    shape: Shape::Box,
    radius: 3.5,
    size: [0.05, 0.05],
    alpha: [0.55, 0.0],
    heading: Heading::Up,
    spread: 3.0,
    drag: 0.0,
    spin: [0.0, 0.0],
    ..glow(&[0xDDE8FF], 70.0, [0.25, 0.5], 0.05, [16.0, 24.0])
};
/// Round a hardcore world.
pub static HARDCORE: Effect = Effect {
    radius: 0.62,
    burst: 10,
    drag: 0.6,
    turbulence: 0.6,
    ..glow(&[0xFF6A5A, 0xE01020, 0x600008], 22.0, [0.8, 1.6], 0.07, [0.1, 0.35])
};
/// Round the planet that makes a new world.
pub static SPARKLE: Effect =
    Effect { burst: 4, heading: Heading::Up, gravity: -0.2, ..glow(&[0xC9FFB8, 0x5BE37A], 7.0, [0.8, 1.6], 0.06, [0.1, 0.3]) };
/// Off a star of each colour; the sun has the first.
pub static FLARES: [(u32, Effect); 5] = [
    (0xFFDB72, flare(&[0xFFF6D0, 0xFFDB72, 0x7A2A0A])),
    (0xFF9E4C, flare(&[0xFFF6D0, 0xFF9E4C, 0x7A2A0A])),
    (0xF2F2FF, flare(&[0xFFF6D0, 0xF2F2FF, 0x7A2A0A])),
    (0x8CBFFF, flare(&[0xFFF6D0, 0x8CBFFF, 0x7A2A0A])),
    (0xFF6B59, flare(&[0xFFF6D0, 0xFF6B59, 0x7A2A0A])),
];
/// The player on the way into a world; both last as long as the way is.
pub static DISSOLVE: Effect = Effect { radius: 0.35, burst: 160, rate: 0.0, duration: 0.0, size: [0.07, 0.02], spread: 10.0, ..STREAM };
pub static STREAM: Effect = Effect {
    radius: 0.12,
    size: [0.055, 0.02],
    size_random: 0.4,
    alpha: [1.0, 0.6],
    heading: Heading::Forward,
    spread: 4.0,
    drag: 0.0,
    turbulence: 0.35,
    ..glow(&[0xFFFFFF, 0xC8ECFF, 0x7FC4FF], 55.0, [1.0, 1.0], 0.055, [2.0, 2.0])
};

const fn flare(colors: &'static [u32]) -> Effect {
    Effect { radius: 0.9, burst: 10, drag: 0.5, turbulence: 0.8, ..glow(colors, 18.0, [1.0, 2.2], 0.18, [0.3, 0.9]) }
}

/// Where an effect starts.
pub struct Emitter {
    effect: &'static Effect,
    at: Vec3,
    /// Which way `Heading::Forward` is.
    way: Vec3,
    scale: f32,
    age: f32,
    due: f32,
    begun: bool,
    /// In place of how long the effect's particles last.
    life: Option<f32>,
    /// What it is moved and stopped by.
    name: u32,
}

impl Emitter {
    pub fn new(effect: &'static Effect, at: Vec3) -> Self {
        Self { effect, at, way: Vec3::Y, scale: 1.0, age: 0.0, due: 0.0, begun: false, life: None, name: 0 }
    }
    pub fn toward(self, way: Vec3) -> Self {
        Self { way: way.normalize_or(self.way), ..self }
    }
    pub fn scale(self, scale: f32) -> Self {
        Self { scale, ..self }
    }
    pub fn life(self, seconds: f32) -> Self {
        Self { life: Some(seconds), ..self }
    }
    pub fn named(self, name: u32) -> Self {
        Self { name, ..self }
    }
}

struct Particle {
    effect: &'static Effect,
    at: Vec3,
    speed: Vec3,
    age: f32,
    life: f32,
    size: f32,
    axis: Vec3,
    angle: f32,
    spin: f32,
    phase: Vec3,
    color: usize,
}

const MOST: usize = 2500;
/// Nothing is drawn closer to the camera, and it fades in up to three times as far.
const NEAR: f32 = 0.75;

pub struct Particles {
    emitters: Vec<Emitter>,
    all: Vec<Particle>,
    dice: Dice,
}

impl Particles {
    pub fn new() -> Self {
        Self { emitters: Vec::new(), all: Vec::new(), dice: Dice::new() }
    }

    pub fn spawn(&mut self, emitter: Emitter) {
        self.emitters.push(emitter);
    }

    pub fn move_to(&mut self, name: u32, at: Vec3, scale: f32) {
        self.emitters.iter_mut().filter(|e| e.name == name).for_each(|e| (e.at, e.scale) = (at, scale));
    }

    /// What it made already stays till its end.
    pub fn stop(&mut self, name: u32) {
        self.emitters.retain(|e| e.name != name);
    }

    pub fn update(&mut self, dt: f32) {
        let dt = dt.min(0.1);
        if dt <= 0.0 {
            return;
        }
        let Self { emitters, all, dice } = self;
        emitters.retain_mut(|e| {
            if !std::mem::replace(&mut e.begun, true) {
                (0..e.effect.burst).for_each(|_| emit(e, all, dice));
            }
            e.age += dt;
            let running = e.effect.duration < 0.0 || e.age <= e.effect.duration;
            if running {
                e.due += e.effect.rate * dt;
                while e.due >= 1.0 {
                    e.due -= 1.0;
                    emit(e, all, dice);
                }
            }
            running
        });
        all.retain_mut(|p| {
            p.age += dt;
            if p.age < p.life {
                p.step(dt);
            }
            p.age < p.life
        });
    }

    /// Adds the cubes seen from `eye` to what covers the picture and what glows over it.
    pub fn draw(&self, eye: Vec3, solid: &mut Vec<Vertex>, glow: &mut Vec<Vertex>) {
        for p in &self.all {
            let def = p.effect;
            let far = (p.at - eye).length();
            if far < NEAR {
                continue;
            }
            let near_fade = ((far - NEAR) / (2.0 * NEAR)).clamp(0.0, 1.0);
            let t = p.age / p.life;
            let size = lerp(t, def.size[0], def.size[1]) * p.size;
            let fade = ((t - def.fade_start) / (1.0 - def.fade_start)).max(0.0);
            let alpha = lerp(fade, def.alpha[0], def.alpha[1]) * near_fade;
            if size <= 0.001 || alpha <= 0.004 {
                continue;
            }
            let color = if def.random_color { rgb(def.colors[p.color]) } else { through(def.colors, t) };
            let turn = Quat::from_axis_angle(p.axis, p.angle);
            cube(p.at, size * 0.5, turn, color, alpha, def.glows, if def.glows { &mut *glow } else { &mut *solid });
        }
    }
}

impl Particle {
    fn step(&mut self, dt: f32) {
        let def = self.effect;
        let sway = [3.1, 2.7, 3.4];
        self.speed += Vec3::from_array(std::array::from_fn(|i| mth::sin(self.age * sway[i] + self.phase[i]))) * (def.turbulence * dt);
        self.speed.y -= def.gravity * dt;
        self.speed *= (-def.drag * dt).exp();
        self.at += self.speed * dt;
        self.angle += self.spin * dt;
    }
}

fn emit(e: &Emitter, all: &mut Vec<Particle>, dice: &mut Dice) {
    if all.len() >= MOST {
        return;
    }
    let def = e.effect;
    let r = def.radius * e.scale;
    let off = match def.shape {
        Shape::Sphere => unit(dice) * (r * dice.float().cbrt()),
        Shape::Box => Vec3::from_array([0; 3].map(|_| dice.between(-r, r))),
        Shape::Disc => {
            let (a, far) = (dice.float() * TAU, r * dice.float().sqrt());
            Vec3::new(mth::cos(a) * far, 0.0, mth::sin(a) * far)
        }
    };
    let way = match def.heading {
        Heading::Up => cone(Vec3::Y, def.spread, dice),
        Heading::Down => cone(Vec3::NEG_Y, def.spread, dice),
        Heading::Forward => cone(e.way, def.spread, dice),
        Heading::Outward if off.length() > 1.0e-4 => cone(off.normalize(), def.spread, dice),
        Heading::Outward => unit(dice),
    };
    all.push(Particle {
        effect: def,
        at: e.at + off,
        speed: way * dice.between(def.speed[0], def.speed[1]),
        age: 0.0,
        life: e.life.unwrap_or_else(|| dice.between(def.life[0], def.life[1])),
        size: (1.0 + dice.between(-1.0, 1.0) * def.size_random) * e.scale,
        axis: unit(dice),
        angle: dice.float() * TAU,
        spin: dice.between(def.spin[0], def.spin[1]) * DEG * if dice.coin() { 1.0 } else { -1.0 },
        phase: Vec3::from_array([0; 3].map(|_| dice.float() * TAU)),
        color: dice.below(def.colors.len()),
    });
}

/// Any direction, each as likely as another.
fn unit(dice: &mut Dice) -> Vec3 {
    let z = dice.between(-1.0, 1.0);
    let a = dice.float() * TAU;
    let s = (1.0 - z * z).sqrt();
    Vec3::new(s * mth::cos(a), z, s * mth::sin(a))
}

/// Within `spread` degrees of `way`.
fn cone(way: Vec3, spread: f32, dice: &mut Dice) -> Vec3 {
    let up = 1.0 - dice.float() * (1.0 - mth::cos(spread * DEG));
    let out = (1.0 - up * up).max(0.0).sqrt();
    let round = dice.float() * TAU;
    let (u, v) = way.any_orthonormal_pair();
    way * up + u * (mth::cos(round) * out) + v * (mth::sin(round) * out)
}

fn rgb(c: u32) -> [f32; 3] {
    [c >> 16, c >> 8, c].map(|c| (c & 0xFF) as f32 / 255.0)
}

/// The colour a part of the way through a list of them.
fn through(colors: &[u32], t: f32) -> [f32; 3] {
    let at = t.clamp(0.0, 1.0) * (colors.len() - 1) as f32;
    let i = (at as usize).min(colors.len().saturating_sub(2));
    let (a, b) = (rgb(colors[i]), rgb(colors[(i + 1).min(colors.len() - 1)]));
    std::array::from_fn(|c| lerp(at - i as f32, a[c], b[c]))
}

/// A cube, lighter on top; one that glows is the same all round.
pub fn cube(at: Vec3, half: f32, turn: Quat, color: [f32; 3], alpha: f32, glows: bool, out: &mut Vec<Vertex>) {
    const FACES: [([usize; 4], Vec3); 6] = [
        ([2, 6, 7, 3], Vec3::Y),
        ([0, 1, 5, 4], Vec3::NEG_Y),
        ([0, 2, 3, 1], Vec3::NEG_Z),
        ([4, 5, 7, 6], Vec3::Z),
        ([0, 4, 6, 2], Vec3::NEG_X),
        ([1, 3, 7, 5], Vec3::X),
    ];
    let turn = Mat3::from_quat(turn);
    let corners: [Vec3; 8] = std::array::from_fn(|i| {
        let side = |bit: usize| if i & bit != 0 { half } else { -half };
        at + turn * Vec3::new(side(1), side(2), side(4))
    });
    let byte = |c: f32| (c * 255.0).round().clamp(0.0, 255.0) as u8;
    for (face, normal) in FACES {
        let n = turn * normal;
        let (shade, a) = if glows { (alpha, 1.0) } else { ((0.66 + 0.34 * n.y + 0.08 * n.z).clamp(0.42, 1.0), alpha) };
        let [r, g, b] = color.map(|c| byte(c * shade));
        out.extend(face.map(|i| Vertex {
            pos: corners[i].to_array(),
            color: [r, g, b, byte(a)],
            uv: [0.5; 2],
            light: [240; 2],
            normal: [0, 127, 0, 0],
        }));
    }
}
