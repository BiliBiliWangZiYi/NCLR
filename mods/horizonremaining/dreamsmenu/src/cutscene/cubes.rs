// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The light the player is built of: cubes that come together, fly apart, and sparks round them.
use super::cine::{V3, forward, progress, right, smooth};
use crate::mth::{self, Random, lerp};
use mod_api::{WorldDepth, WorldDrawContext, WorldQuad};
use std::f32::consts::TAU;

/// Half of a cube's side: a player's pixel.
const PIXEL: f32 = 0.05859375;
/// The first cube is in its place so long after the start.
const FIRST: f32 = 1.3;
/// Each face's normal and the two ways along it.
const FACES: [[[f64; 3]; 3]; 6] = [
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
    [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
    [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
    [[0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
];

/// Cubes as the world draws them, seen from `eye`.
pub struct Cubes {
    eye: V3,
    quads: Vec<WorldQuad>,
}

impl Cubes {
    pub fn new(eye: V3) -> Self {
        Self { eye, quads: Vec::new() }
    }

    /// A cube turned about two of its axes.
    fn add(&mut self, at: V3, half: f32, [turn_x, turn_y]: [f32; 2], rgb: [f32; 3], alpha: f32) {
        let part = |c: f32| (c.clamp(0.0, 1.0) * 255.0) as u32;
        let [r, g, b] = rgb.map(part);
        let color = part(alpha) << 24 | r << 16 | g << 8 | b;
        if color >> 24 == 0 || half <= 0.0 {
            return;
        }
        let [sx, cx, sy, cy] = [mth::sin(turn_x), mth::cos(turn_x), mth::sin(turn_y), mth::cos(turn_y)].map(f64::from);
        let turned = |[x, y, z]: [f64; 3]| {
            let (x, z) = (x * cy + z * sy, z * cy - x * sy);
            V3::new(x, y * cx - z * sx, y * sx + z * cx) * f64::from(half)
        };
        for face in FACES {
            let [n, u, v] = face.map(turned);
            if n.dot(at + n - self.eye) >= 0.0 {
                continue;
            }
            let corner = |a: f64, b: f64| (at + n + u * a + v * b).0;
            let corners = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
            self.quads.push(WorldQuad::new(corners, color, WorldDepth::Tested));
        }
    }

    /// As many as there is room for.
    pub fn draw(mut self, out: &mut dyn WorldDrawContext) {
        let usage = out.usage();
        self.quads.truncate(usage.quad_capacity.saturating_sub(usage.quads) as usize);
        // Refused as a whole for a place that isn't finite: then this frame goes without them.
        let _ = out.quads(&self.quads);
    }
}

/// The middle of each cube of a player, in pixels from the feet.
fn body() -> impl Iterator<Item = [f32; 3]> {
    let parts = [[-4, 0, -2, 4, 12, 4], [0, 0, -2, 4, 12, 4], [-4, 12, -2, 8, 12, 4], [-8, 12, -2, 4, 12, 4], [4, 12, -2, 4, 12, 4], [-4, 24, -4, 8, 8, 8]];
    let steps = |from: i32, long: i32| (from..from + long).step_by(2);
    parts.into_iter().flat_map(move |[x, y, z, w, h, d]| {
        steps(x, w).flat_map(move |x| steps(y, h).flat_map(move |y| steps(z, d).map(move |z| [x, y, z].map(|c| (c + 1) as f32))))
    })
}

/// The same, in blocks, for a player who faces `yaw`.
fn standing(yaw: f32) -> Vec<V3> {
    let (right, forward) = (right(yaw), forward(yaw));
    body()
        .map(|cube| {
            let [x, y, z] = cube.map(|c| f64::from(c * PIXEL));
            (right * x - forward * z).up(y)
        })
        .collect()
}

struct Flight {
    target: V3,
    /// From the sky: the place it comes from. Else the angle, the radius and the height of its spiral.
    start: [f32; 3],
    lands: f32,
    takes: f32,
    spin: f32,
}

/// The player, built out of the sky or out of the air round them.
pub struct Silhouette {
    feet: V3,
    from_sky: bool,
    pub length: f32,
    flights: Vec<Flight>,
}

impl Silhouette {
    pub fn new(feet: V3, yaw: f32, length: f32, seed: i64, from_sky: bool) -> Self {
        let mut random = Random::new(seed);
        let length = length.max(1.8);
        let mut order: Vec<(f32, V3)> = standing(yaw).into_iter().map(|at| (at.0[1] as f32 / (32.0 * PIXEL) * 0.65 + random.float() * 0.35, at)).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let count = order.len() as f32;
        let span = length - FIRST - 0.12;
        let flights = order.into_iter().enumerate().map(|(rank, (_, target))| {
            let lands = FIRST + span * ((rank + 1) as f32 / count).powf(1.0 / 2.4);
            let angle = random.float() * TAU;
            let y = target.0[1] as f32;
            let start = if from_sky {
                let r = 1.5 + random.float() * 6.0;
                let up = 13.0 + random.float() * 12.0;
                [target.0[0] as f32 + mth::cos(angle) * r, y + up, target.0[2] as f32 + mth::sin(angle) * r]
            } else {
                let r = 1.6 + random.float() * 2.0;
                [angle, r, ((random.float() - 0.5) * 2.4).max(0.1 - y)]
            };
            Flight { target, start, lands, takes: lerp(lands / length, 1.3, 0.45), spin: random.float() * 1000.0 }
        });
        let flights = flights.collect();
        Self { feet, from_sky, length, flights }
    }

    /// Where cubes got to their places between two times, and how much was built by then.
    pub fn landings(&self, from: f32, to: f32) -> impl Iterator<Item = (V3, f32)> {
        let landed = move |f: &&Flight| f.lands > from && f.lands <= to;
        self.flights.iter().filter(landed).map(|f| (self.feet + f.target, f.lands / self.length))
    }

    /// `boost` lights it all up before the end.
    pub fn draw(&self, time: f32, boost: f32, out: &mut Cubes) {
        for f in &self.flights {
            let u = (time - f.lands + f.takes) / f.takes;
            if u < 0.0 {
                continue;
            }
            if u >= 1.0 {
                let at = self.feet + f.target;
                let pulse = (-(time - f.lands) * 9.0).exp();
                let half = PIXEL * (1.0 + 0.45 * pulse);
                out.add(at, half * 1.8, [0.0; 2], [0.75, 0.9, 1.0], 0.07 + 0.2 * boost + 0.12 * pulse);
                out.add(at, half, [0.0; 2], [1.0; 3], 0.55 + 0.45 * pulse + boost * 0.45);
                continue;
            }
            let shown = (u / 0.2).min(1.0);
            let turn = [f.spin + time * 3.1, f.spin * 0.7 + time * 2.3];
            for (behind, size, alpha) in [(0.07, 0.8, 0.18), (0.035, 0.8, 0.4), (0.0, 1.0, 1.0)] {
                let u = (u - behind).max(0.0);
                out.add(self.feet + self.on_way(f, u), lerp(u, 0.025, 0.05) * size, turn, [0.85, 0.95, 1.0], shown * alpha);
            }
        }
    }

    fn on_way(&self, f: &Flight, u: f32) -> V3 {
        let [a, b, c] = f.start;
        if self.from_sky {
            let (across, down) = (1.0 - (1.0 - u) * (1.0 - u), u * u);
            let from = V3::new(a.into(), b.into(), c.into());
            let (flat, tall) = (from.toward(f.target, across), from.toward(f.target, down));
            return V3::new(flat.0[0], tall.0[1], flat.0[2]);
        }
        let near = smooth(u);
        let (angle, radius) = (a + TAU * 1.5 * near, b * (1.0 - near));
        f.target + V3::new((mth::cos(angle) * radius).into(), (c * (1.0 - near)).into(), (mth::sin(angle) * radius).into())
    }
}

struct Piece {
    start: V3,
    velocity: [f32; 3],
    spin: [f32; 3],
    shade: f32,
}

/// The player, coming apart.
pub struct Burst {
    feet: V3,
    pieces: Vec<Piece>,
}

impl Burst {
    const LIFE: f32 = 1.7;

    pub fn new(feet: V3, yaw: f32, seed: i64) -> Self {
        let mut random = Random::new(seed);
        let pieces = standing(yaw).into_iter().map(|start| {
            let [x, y, z] = start.0.map(|c| c as f32);
            let far = x.hypot(z);
            let mut out = |c: f32| if far > 0.05 { c / far } else { random.float() - 0.5 };
            let (ox, oz) = (out(x), out(z));
            let speed = 0.8 + random.float() * 2.6;
            let mut stray = |by: f32| (random.float() - 0.5) * by;
            let (sx, sz, turn) = (stray(0.8), stray(0.8), stray(5.0));
            let up = 1.4 + random.float() * 3.0 + y * 0.9;
            Piece { start, velocity: [ox * speed + sx, up, oz * speed + sz], spin: [random.float() * 6.0, random.float() * 6.0, turn], shade: random.float() }
        });
        let pieces = pieces.collect();
        Self { feet, pieces }
    }

    pub fn draw(&self, t: f32, out: &mut Cubes) {
        if t > Self::LIFE {
            return;
        }
        let u = t / Self::LIFE;
        let fade = 1.0 - smooth(progress(u, 0.5, 1.0));
        let half = PIXEL * (1.0 + 0.5 * (-t * 6.0).exp()) * (1.0 - 0.6 * smooth(u));
        let run = (1.0 - (-1.1 * t).exp()) / 1.1;
        for (i, piece) in self.pieces.iter().enumerate() {
            let [x, y, z] = piece.velocity.map(|v| f64::from(v * run));
            let at = self.feet + piece.start + V3::new(x, y + f64::from(0.25 * t), z);
            let turn = [piece.spin[0] + t * piece.spin[2], piece.spin[1] + t * 1.7];
            if i % 4 == 0 {
                out.add(at, half * 1.9, [0.0; 2], [0.75, 0.9, 1.0], 0.1 * fade);
            }
            out.add(at, half, turn, [0.9, 0.97, 1.0], fade * (0.7 + 0.3 * piece.shade));
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Box,
    Ball,
    Ring,
    Disc,
}

#[derive(Clone, Copy, PartialEq)]
enum Heading {
    Down,
    Up,
    Out,
    Any,
}

/// A kind of sparks, by the original's own numbers.
pub struct Effect {
    shape: Shape,
    radius: f32,
    burst: u32,
    rate: f32,
    /// How long it goes on; below 0 until it is stopped.
    lasts: f32,
    life: [f32; 2],
    size: [f32; 2],
    colors: [[f32; 3]; 2],
    fade_from: f32,
    heading: Heading,
    speed: [f32; 2],
    /// In degrees.
    spread: f32,
    gravity: f32,
    drag: f32,
    spin: [f32; 2],
    bounces: bool,
}

const WHITE: [f32; 3] = [1.0; 3];

pub static SKY_MOTES: Effect = Effect {
    shape: Shape::Box, radius: 6.0, burst: 6, rate: 14.0, lasts: -1.0, life: [2.6, 3.6], size: [0.05, 0.03], colors: [WHITE, [0.85, 0.94, 1.0]],
    fade_from: 0.75, heading: Heading::Down, speed: [3.5, 5.5], spread: 6.0, gravity: 0.4, drag: 0.0, spin: [30.0, 180.0], bounces: false,
};
pub static SKY_RUSH: Effect = Effect {
    shape: Shape::Box, radius: 5.0, burst: 30, rate: 120.0, lasts: 1.3, life: [1.2, 1.8], size: [0.06, 0.03], colors: [WHITE, [0.78, 0.93, 1.0]],
    fade_from: 0.7, heading: Heading::Down, speed: [8.0, 12.0], spread: 4.0, gravity: 2.0, drag: 0.0, spin: [60.0, 300.0], bounces: false,
};
pub static LANDING: Effect = Effect {
    shape: Shape::Ball, radius: 0.05, burst: 5, rate: 0.0, lasts: 0.0, life: [0.2, 0.45], size: [0.04, 0.0], colors: [WHITE, [0.75, 0.9, 1.0]],
    fade_from: 0.0, heading: Heading::Any, speed: [0.6, 1.6], spread: 0.0, gravity: 2.0, drag: 2.0, spin: [90.0, 360.0], bounces: false,
};
pub static IMPACT: Effect = Effect {
    shape: Shape::Ball, radius: 0.55, burst: 150, rate: 0.0, lasts: 0.0, life: [0.5, 1.3], size: [0.12, 0.0], colors: [WHITE, [0.62, 0.83, 1.0]],
    fade_from: 0.3, heading: Heading::Out, speed: [3.0, 9.0], spread: 0.0, gravity: 1.5, drag: 3.0, spin: [180.0, 720.0], bounces: false,
};
pub static RING: Effect = Effect {
    shape: Shape::Ring, radius: 0.4, burst: 72, rate: 0.0, lasts: 0.0, life: [0.35, 0.7], size: [0.1, 0.02], colors: [WHITE, [0.81, 0.94, 1.0]],
    fade_from: 0.0, heading: Heading::Out, speed: [7.0, 10.0], spread: 3.0, gravity: 0.0, drag: 4.0, spin: [90.0, 400.0], bounces: false,
};
pub static CRUMBS: Effect = Effect {
    shape: Shape::Disc, radius: 0.9, burst: 36, rate: 0.0, lasts: 0.0, life: [0.8, 1.4], size: [0.13, 0.08], colors: [WHITE, WHITE],
    fade_from: 0.7, heading: Heading::Up, speed: [2.5, 5.0], spread: 45.0, gravity: 16.0, drag: 0.6, spin: [90.0, 540.0], bounces: true,
};
pub static AFTERGLOW: Effect = Effect {
    shape: Shape::Ball, radius: 0.7, burst: 20, rate: 22.0, lasts: 1.4, life: [0.8, 1.6], size: [0.05, 0.0], colors: [WHITE, [0.75, 0.9, 1.0]],
    fade_from: 0.0, heading: Heading::Up, speed: [0.1, 0.5], spread: 70.0, gravity: -0.4, drag: 0.8, spin: [60.0, 300.0], bounces: false,
};

struct Emitter {
    effect: &'static Effect,
    at: V3,
    tint: [f32; 3],
    age: f32,
    owed: f32,
}

struct Spark {
    effect: &'static Effect,
    at: V3,
    velocity: V3,
    floor: f64,
    age: f32,
    life: f32,
    scale: f32,
    color: [f32; 3],
    turn: f32,
    spin: f32,
}

pub struct Sparks {
    random: Random,
    emitters: Vec<Emitter>,
    alive: Vec<Spark>,
}

impl Sparks {
    pub fn new(seed: i64) -> Self {
        Self { random: Random::new(seed), emitters: Vec::new(), alive: Vec::new() }
    }

    pub fn play(&mut self, effect: &'static Effect, at: V3, tint: [f32; 3]) {
        self.emitters.push(Emitter { effect, at, tint, age: 0.0, owed: effect.burst as f32 });
    }

    /// What is in the air goes on.
    pub fn stop(&mut self) {
        self.emitters.clear();
    }

    pub fn update(&mut self, dt: f32) {
        for spark in &mut self.alive {
            spark.update(dt);
        }
        self.alive.retain(|s| s.age < s.life);
        let mut emitters = std::mem::take(&mut self.emitters);
        for emitter in &mut emitters {
            for _ in 0..emitter.owed as u32 {
                let spark = self.spark(emitter);
                self.alive.push(spark);
            }
            emitter.owed = emitter.owed.fract() + emitter.effect.rate * dt;
            emitter.age += dt;
        }
        emitters.retain(|e| e.effect.lasts < 0.0 || e.age < e.effect.lasts);
        self.emitters = emitters;
    }

    fn between(&mut self, [low, high]: [f32; 2]) -> f32 {
        lerp(self.random.float(), low, high)
    }

    /// Any way, one block long.
    fn any(&mut self) -> V3 {
        let (y, angle) = (self.between([-1.0, 1.0]), self.random.float() * TAU);
        let flat = (1.0 - y * y).sqrt();
        V3::new((mth::cos(angle) * flat).into(), y.into(), (mth::sin(angle) * flat).into())
    }

    fn spark(&mut self, from: &Emitter) -> Spark {
        let e = from.effect;
        let around = self.any();
        let flat = V3::new(around.0[0], 0.0, around.0[2]).unit_or(V3::new(1.0, 0.0, 0.0));
        let place = match e.shape {
            Shape::Box => V3(std::array::from_fn(|_| f64::from(self.between([-1.0, 1.0])))),
            Shape::Ball => around * f64::from(self.random.float()).cbrt(),
            Shape::Ring => flat,
            Shape::Disc => flat * f64::from(self.random.float()).sqrt(),
        } * f64::from(e.radius);
        let way = match e.heading {
            Heading::Down => V3::new(0.0, -1.0, 0.0),
            Heading::Up => V3::new(0.0, 1.0, 0.0),
            Heading::Any => self.any(),
            Heading::Out => place.unit_or(flat),
        };
        let way = (way + self.any() * f64::from((e.spread * super::cine::RAD).min(1.2).tan())).unit_or(way);
        let color = if self.random.float() < 0.5 { e.colors[0] } else { e.colors[1] };
        Spark {
            effect: e,
            at: from.at + place,
            velocity: way * f64::from(self.between(e.speed)),
            floor: from.at.0[1],
            age: 0.0,
            life: self.between(e.life),
            scale: self.between([0.6, 1.2]),
            color: std::array::from_fn(|i| color[i] * from.tint[i]),
            turn: self.random.float() * TAU,
            spin: self.between(e.spin) * super::cine::RAD,
        }
    }

    pub fn draw(&self, out: &mut Cubes) {
        for spark in &self.alive {
            let u = spark.age / spark.life;
            let half = lerp(u, spark.effect.size[0], spark.effect.size[1]) * spark.scale * 0.5;
            let alpha = 1.0 - progress(u, spark.effect.fade_from, 1.0).max(0.0);
            out.add(spark.at, half, [spark.turn, spark.turn * 0.7], spark.color, alpha);
        }
    }
}

impl Spark {
    fn update(&mut self, dt: f32) {
        let e = self.effect;
        self.age += dt;
        self.turn += self.spin * dt;
        self.velocity = self.velocity.up(f64::from(-e.gravity * dt)) * f64::from((-e.drag * dt).exp());
        self.at = self.at + self.velocity * f64::from(dt);
        if e.bounces && self.at.0[1] < self.floor && self.velocity.0[1] < 0.0 {
            self.at.0[1] = self.floor;
            self.velocity = V3::new(self.velocity.0[0] * 0.6, -self.velocity.0[1] * 0.35, self.velocity.0[2] * 0.6);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cube_shows_no_more_than_three_faces() {
        let mut cubes = Cubes::new(V3::new(5.0, 6.0, 7.0));
        cubes.add(V3::default(), 0.5, [0.0; 2], [1.0; 3], 1.0);
        assert_eq!(cubes.quads.len(), 3);
        assert_eq!(cubes.quads[0].color, 0xFFFF_FFFF);
        cubes.add(V3::default(), 0.5, [0.3, 0.8], [1.0; 3], 0.0);
        assert_eq!(cubes.quads.len(), 3);
    }

    #[test]
    fn every_cube_lands_in_time_where_the_player_is() {
        for sky in [true, false] {
            let player = Silhouette::new(V3::default(), 40.0, 5.0, 3, sky);
            let landed: Vec<_> = player.landings(0.0, 5.0).collect();
            assert_eq!(landed.len(), body().count());
            assert!(landed.iter().all(|(at, _)| at.0[1] < 1.9 && at.0[0].abs() < 0.6 && at.0[2].abs() < 0.6));
            for f in &player.flights {
                assert!((player.on_way(f, 1.0) - f.target).length() < 0.001);
            }
        }
    }

    #[test]
    fn sparks_go_out() {
        let mut sparks = Sparks::new(1);
        sparks.play(&IMPACT, V3::default(), [1.0; 3]);
        sparks.play(&SKY_MOTES, V3::default(), [1.0; 3]);
        sparks.update(0.05);
        assert_eq!(sparks.alive.len(), 156);
        sparks.stop();
        (0..80).for_each(|_| sparks.update(0.05));
        assert!(sparks.alive.is_empty());
    }
}
