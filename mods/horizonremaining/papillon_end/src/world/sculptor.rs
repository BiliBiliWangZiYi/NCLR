//! Draws big structures one chunk at a time. Shapes clip themselves to the chunk being generated,
//! and every per-block choice is a hash of the position, so the parts drawn in different chunks
//! always agree. No game types here: the game sits behind [`Canvas`], and so do the tests.

/// A block as `name[property=value,…]`; without a namespace it is one of this mod's blocks.
pub type B = &'static str;
pub const AIR: B = "minecraft:air";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    North,
    East,
    South,
    West,
}
use Dir::*;
pub const DIRS: [Dir; 4] = [North, East, South, West];
impl Dir {
    pub fn step(self) -> (i32, i32) {
        [(0, -1), (1, 0), (0, 1), (-1, 0)][self as usize]
    }
    pub fn clockwise(self) -> Self {
        DIRS[(self as usize + 1) % 4]
    }
    pub fn opposite(self) -> Self {
        DIRS[(self as usize + 2) % 4]
    }
    pub fn along_x(self) -> bool {
        matches!(self, East | West)
    }
    /// The side of `from` that looks at `to`.
    pub fn towards(from: (i32, i32), to: (i32, i32)) -> Self {
        let (dx, dz) = (to.0 - from.0, to.1 - from.1);
        match (dx.abs() > dz.abs(), dx > 0, dz > 0) {
            (true, true, _) => East,
            (true, false, _) => West,
            (_, _, true) => South,
            _ => North,
        }
    }
}

/// `facing!(dir, "chest")`: the block turned to `dir`, as one of four constants.
#[macro_export]
macro_rules! facing {
    ($dir:expr, $name:literal $(, $more:literal)?) => {
        [
            concat!($name, "[facing=north", $($more,)? "]"),
            concat!($name, "[facing=east", $($more,)? "]"),
            concat!($name, "[facing=south", $($more,)? "]"),
            concat!($name, "[facing=west", $($more,)? "]"),
        ][$dir as usize]
    };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spawn {
    Mob(&'static str),
    /// An End crystal whose beam points at a block.
    Crystal([i32; 3]),
    /// An item frame holding an elytra, on the wall behind it.
    Elytra(Dir),
}

/// Where the blocks go. Callers only pass positions inside the clip box.
pub trait Canvas {
    fn set(&mut self, at: [i32; 3], block: B);
    fn is_air(&mut self, at: [i32; 3]) -> bool;
    fn chest(&mut self, at: [i32; 3], facing: Dir, loot: &'static str, seed: i64);
    fn spawn(&mut self, at: [i32; 3], what: Spawn, yaw: f32);
}

/// What to put at a position: one block, or a function of the position.
pub trait Paint {
    fn at(&self, x: i32, y: i32, z: i32) -> B;
}
impl Paint for B {
    fn at(&self, _: i32, _: i32, _: i32) -> B {
        self
    }
}
impl<F: Fn(i32, i32, i32) -> B> Paint for F {
    fn at(&self, x: i32, y: i32, z: i32) -> B {
        self(x, y, z)
    }
}

/// Position noise: the same answer whichever chunk asks.
#[derive(Clone, Copy)]
pub struct Noise(pub i64);
impl Noise {
    pub fn hash(self, x: i32, y: i32, z: i32) -> i32 {
        let mut h = self.0 as u64
            ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ (z as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
        h ^= h >> 31;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 29;
        (h & 0x7FFF_FFFF) as i32
    }
    pub fn chance(self, x: i32, y: i32, z: i32, one_in: i32) -> bool {
        self.hash(x, y, z) % one_in == 0
    }
    /// Mostly `main`, one block in `one_in` swapped for `alt`.
    pub fn mix(self, main: B, alt: B, one_in: i32) -> impl Fn(i32, i32, i32) -> B + Copy {
        move |x, y, z| if self.chance(x, y, z, one_in) { alt } else { main }
    }
}

/// The layout's own random: every chunk replays it from the start, in the same order.
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: i64) -> Self {
        Self((seed as u64 ^ 0x5DEE_CE66D) & ((1 << 48) - 1))
    }
    fn bits(&mut self, bits: u32) -> u32 {
        self.0 = self.0.wrapping_mul(0x5DEE_CE66D).wrapping_add(0xB) & ((1 << 48) - 1);
        (self.0 >> (48 - bits)) as u32
    }
    pub fn below(&mut self, bound: i32) -> i32 {
        ((u64::from(self.bits(31)) * bound as u64) >> 31) as i32
    }
    pub fn unit(&mut self) -> f64 {
        f64::from(self.bits(31)) / f64::from(1u32 << 31)
    }
}

pub fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}
/// A point `radius` blocks from the centre.
pub fn polar(cx: i32, cz: i32, angle: f64, radius: f64) -> (i32, i32) {
    (cx + round(angle.cos() * radius), cz + round(angle.sin() * radius))
}
pub fn dist(dx: i32, dz: i32) -> f64 {
    f64::from(dx * dx + dz * dz).sqrt()
}
/// `n` angles evenly around a circle.
pub fn around(n: i32) -> impl Iterator<Item = f64> {
    (0..n).map(move |i| std::f64::consts::TAU * f64::from(i) / f64::from(n))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub min: [i32; 3],
    pub max: [i32; 3],
}
impl Bounds {
    pub fn contains(&self, at: [i32; 3]) -> bool {
        (0..3).all(|i| self.min[i] <= at[i] && at[i] <= self.max[i])
    }
}

pub struct Sculptor<'a> {
    canvas: &'a mut dyn Canvas,
    clip: Bounds,
    seed: i64,
    pub noise: Noise,
    pub rng: Rng,
    /// What a town's part turns to: the centre, or a bridge's other end.
    pub toward: [i32; 3],
}
impl<'a> Sculptor<'a> {
    pub fn new(canvas: &'a mut dyn Canvas, clip: Bounds, seed: i64) -> Self {
        Self { canvas, clip, seed, noise: Noise(seed), rng: Rng::new(seed), toward: [0; 3] }
    }
    pub fn set(&mut self, x: i32, y: i32, z: i32, paint: impl Paint) {
        if self.clip.contains([x, y, z]) {
            self.canvas.set([x, y, z], paint.at(x, y, z));
        }
    }
    /// Only where there is air, for plants that must not cut into walls.
    pub fn decorate(&mut self, x: i32, y: i32, z: i32, block: B) {
        if self.clip.contains([x, y, z]) && self.canvas.is_air([x, y, z]) {
            self.canvas.set([x, y, z], block);
        }
    }
    /// The part of a range inside the clip box on one axis.
    fn span(&self, axis: usize, a: i32, b: i32) -> std::ops::RangeInclusive<i32> {
        a.min(b).max(self.clip.min[axis])..=a.max(b).min(self.clip.max[axis])
    }
    /// The columns of a rectangle that are in the clip box.
    pub fn columns(&self, x0: i32, z0: i32, x1: i32, z1: i32) -> Vec<(i32, i32)> {
        self.span(0, x0, x1).flat_map(|x| self.span(2, z0, z1).map(move |z| (x, z))).collect()
    }
    #[allow(clippy::too_many_arguments)] // two corners read best as six numbers here
    pub fn fill(&mut self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, paint: impl Paint) {
        for x in self.span(0, x0, x1) {
            for z in self.span(2, z0, z1) {
                for y in self.span(1, y0, y1) {
                    self.canvas.set([x, y, z], paint.at(x, y, z));
                }
            }
        }
    }
    /// The four walls of a box, without floor or ceiling.
    #[allow(clippy::too_many_arguments)]
    pub fn walls(&mut self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, paint: impl Paint) {
        let p = |x: i32, y: i32, z: i32| paint.at(x, y, z);
        self.fill(x0, y0, z0, x1, y1, z0, p);
        self.fill(x0, y0, z1, x1, y1, z1, p);
        self.fill(x0, y0, z0, x0, y1, z1, p);
        self.fill(x1, y0, z0, x1, y1, z1, p);
    }
    /// Floor, four walls, ceiling, and air inside.
    #[allow(clippy::too_many_arguments)]
    pub fn room(&mut self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, floor: impl Paint, wall: impl Paint, ceiling: impl Paint) {
        self.fill(x0 + 1, y0 + 1, z0 + 1, x1 - 1, y1 - 1, z1 - 1, AIR);
        self.walls(x0, y0, z0, x1, y1, z1, wall);
        self.fill(x0, y0, z0, x1, y0, z1, floor);
        self.fill(x0, y1, z0, x1, y1, z1, ceiling);
    }
    /// Every column within `radius` of the axis.
    pub fn cylinder(&mut self, cx: i32, y0: i32, y1: i32, cz: i32, radius: f64, paint: impl Paint) {
        self.ring(cx, y0, y1, cz, -1.0, radius, paint);
    }
    /// Columns whose distance to the axis is in (inner, outer].
    #[allow(clippy::too_many_arguments)]
    pub fn ring(&mut self, cx: i32, y0: i32, y1: i32, cz: i32, inner: f64, outer: f64, paint: impl Paint) {
        let r = outer.ceil() as i32;
        for x in self.span(0, cx - r, cx + r) {
            for z in self.span(2, cz - r, cz + r) {
                let d = dist(x - cx, z - cz);
                if d > inner && d <= outer {
                    for y in self.span(1, y0, y1) {
                        self.canvas.set([x, y, z], paint.at(x, y, z));
                    }
                }
            }
        }
    }
    /// A hollow round tower with a floor at the bottom.
    #[allow(clippy::too_many_arguments)]
    pub fn tower(&mut self, cx: i32, y0: i32, y1: i32, cz: i32, radius: f64, wall: impl Paint, floor: impl Paint) {
        self.cylinder(cx, y0 + 1, y1, cz, radius - 1.0, AIR);
        self.ring(cx, y0, y1, cz, radius - 1.0, radius, wall);
        self.cylinder(cx, y0, y0, cz, radius, floor);
    }
    pub fn cone(&mut self, cx: i32, y0: i32, cz: i32, radius: f64, height: i32, paint: impl Paint) {
        for k in 0..height {
            let r = (radius * (1.0 - f64::from(k) / f64::from(height))).max(0.5);
            self.cylinder(cx, y0 + k, y0 + k, cz, r, |x: i32, y: i32, z: i32| paint.at(x, y, z));
        }
    }
    /// A half sphere, hollow when `shell` is above zero.
    pub fn dome(&mut self, cx: i32, cy: i32, cz: i32, radius: f64, shell: f64, paint: impl Paint) {
        let r = radius.ceil() as i32;
        for x in self.span(0, cx - r, cx + r) {
            for z in self.span(2, cz - r, cz + r) {
                for y in self.span(1, cy, cy + r) {
                    let d = f64::from((x - cx).pow(2) + (y - cy).pow(2) + (z - cz).pow(2)).sqrt();
                    if d <= radius && (shell <= 0.0 || d > radius - shell) {
                        self.canvas.set([x, y, z], paint.at(x, y, z));
                    }
                }
            }
        }
    }
    /// The ragged underside of a floating platform whose top is at `top`.
    pub fn floating_rock(&mut self, cx: i32, top: i32, cz: i32, radius: f64, depth: i32, rock: impl Paint) {
        let r = radius.ceil() as i32;
        for x in self.span(0, cx - r, cx + r) {
            for z in self.span(2, cz - r, cz + r) {
                let d = dist(x - cx, z - cz);
                if d <= radius {
                    let bottom = top - round(f64::from(depth) * (1.0 - d / radius).sqrt()) - self.noise.hash(x, 0, z) % 3;
                    for y in self.span(1, bottom, top) {
                        self.canvas.set([x, y, z], rock.at(x, y, z));
                    }
                }
            }
        }
    }
    /// A straight beam `2 * half + 1` wide.
    pub fn line(&mut self, a: [i32; 3], b: [i32; 3], half: i32, paint: impl Paint) {
        let steps = (0..3).map(|i| (b[i] - a[i]).abs()).max().unwrap_or(0);
        for i in 0..=steps {
            let t = f64::from(i) / f64::from(steps.max(1));
            let [x, y, z] = [0, 1, 2].map(|k| round(f64::from(a[k]) + f64::from(b[k] - a[k]) * t));
            self.fill(x - half, y, z - half, x + half, y, z + half, |x: i32, y: i32, z: i32| paint.at(x, y, z));
        }
    }
    pub fn chest(&mut self, x: i32, y: i32, z: i32, facing: Dir, loot: &'static str) {
        if self.clip.contains([x, y, z]) {
            let seed = self.seed ^ (i64::from(self.noise.hash(x, y, z)) << 20);
            self.canvas.chest([x, y, z], facing, loot, seed);
        }
    }
    pub fn mob(&mut self, x: i32, y: i32, z: i32, kind: &'static str) {
        self.spawn(x, y, z, Spawn::Mob(kind));
    }
    /// A Wanderer; `None` lets the place decide the trade.
    pub fn errant(&mut self, x: i32, y: i32, z: i32, trade: Option<usize>) {
        let trade = trade.unwrap_or(self.noise.hash(x, y, z) as usize) % 3;
        self.mob(x, y, z, ERRANTS[trade]);
    }
    pub fn spawn(&mut self, x: i32, y: i32, z: i32, what: Spawn) {
        if self.clip.contains([x, y, z]) {
            let yaw = (self.noise.hash(x, y, z) % 360) as f32;
            self.canvas.spawn([x, y, z], what, yaw);
        }
    }
}
/// The three trades of the Wanderers: cartographer, smith, gardener.
pub const ERRANTS: [&str; 3] = ["errant", "errant_smith", "errant_gardener"];
