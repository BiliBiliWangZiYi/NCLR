//! `Vec3`, as far as the mod needs it.

use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3(pub [f64; 3]);

pub const fn v3(x: f64, y: f64, z: f64) -> V3 {
    V3([x, y, z])
}

impl Add for V3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] + o.0[i]))
    }
}
impl Sub for V3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] - o.0[i]))
    }
}
impl Mul<f64> for V3 {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self(self.0.map(|c| c * k))
    }
}

impl V3 {
    pub fn x(self) -> f64 {
        self.0[0]
    }
    pub fn y(self) -> f64 {
        self.0[1]
    }
    pub fn z(self) -> f64 {
        self.0[2]
    }
    pub fn length_sqr(self) -> f64 {
        self.0.iter().map(|c| c * c).sum()
    }
    pub fn length(self) -> f64 {
        self.length_sqr().sqrt()
    }
    /// `Vec3.normalize`: zero when shorter than 1.0E-5.
    pub fn normalize(self) -> Self {
        let length = self.length();
        if length < f64::from(1.0e-5f32) { Self::default() } else { self * (1.0 / length) }
    }
    /// The level direction to its side: `new Vec3(-z, 0, x).normalize()`.
    pub fn side(self) -> Self {
        v3(-self.z(), 0.0, self.x()).normalize()
    }
    /// `Vec3.yRot`
    pub fn y_rot(self, angle: f32) -> Self {
        let (sin, cos) = (f64::from(angle.sin()), f64::from(angle.cos()));
        v3(self.x() * cos + self.z() * sin, self.y(), self.z() * cos - self.x() * sin)
    }
    pub fn dot(self, o: Self) -> f64 {
        self.x() * o.x() + self.y() * o.y() + self.z() * o.z()
    }
    pub fn cross(self, o: Self) -> Self {
        v3(
            self.y() * o.z() - self.z() * o.y(),
            self.z() * o.x() - self.x() * o.z(),
            self.x() * o.y() - self.y() * o.x(),
        )
    }
    pub fn distance_sqr(self, o: Self) -> f64 {
        (self - o).length_sqr()
    }
    pub fn plus(self, x: f64, y: f64, z: f64) -> Self {
        self + v3(x, y, z)
    }
    pub fn of(pos: [i32; 3]) -> Self {
        Self(pos.map(f64::from))
    }
    pub fn block(self) -> [i32; 3] {
        self.0.map(|c| c.floor() as i32)
    }
}

/// `RandomSource`
pub trait Rng {
    fn float(&mut self) -> f32;
    fn double(&mut self) -> f64;
    fn int(&mut self, bound: i32) -> i32;
    /// `(nextDouble() - 0.5)`
    fn half(&mut self) -> f64 {
        self.double() - 0.5
    }
    fn coin(&mut self) -> bool {
        self.int(2) == 0
    }
}

/// `RandomSource.create()`: Java's generator with a seed of its own.
#[derive(Clone, Copy, Debug)]
pub struct JRandom(u64);

impl JRandom {
    pub fn seeded(seed: u64) -> Self {
        Self((seed ^ 0x5_DEEC_E66D) & ((1 << 48) - 1))
    }
    pub fn new() -> Self {
        use std::hash::{BuildHasher, Hasher};
        Self::seeded(std::collections::hash_map::RandomState::new().build_hasher().finish())
    }
    fn next(&mut self, bits: u32) -> i32 {
        self.0 = self.0.wrapping_mul(0x5_DEEC_E66D).wrapping_add(0xB) & ((1 << 48) - 1);
        (self.0 >> (48 - bits)) as i32
    }
}

impl Default for JRandom {
    fn default() -> Self {
        Self::new()
    }
}

impl Rng for JRandom {
    fn float(&mut self) -> f32 {
        self.next(24) as f32 * 5.960_464_5e-8
    }
    fn double(&mut self) -> f64 {
        let high = i64::from(self.next(26)) << 27;
        (high + i64::from(self.next(27))) as f64 * 1.110_223_024_625_156_5e-16
    }
    fn int(&mut self, bound: i32) -> i32 {
        if bound <= 1 {
            return 0;
        }
        if bound & (bound - 1) == 0 {
            return ((i64::from(bound) * i64::from(self.next(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }
}
