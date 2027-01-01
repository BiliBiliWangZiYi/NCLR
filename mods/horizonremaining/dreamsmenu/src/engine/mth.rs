// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Vanilla 26.4's `Mth`: the sine table and the helpers the menu uses.
pub use mod_dreamsmenu::mth::{cos, lerp, sin};

pub const DEG: f32 = std::f32::consts::PI / 180.0;

pub fn wrap_degrees(v: f32) -> f32 {
    let mut w = v % 360.0;
    if w >= 180.0 {
        w -= 360.0;
    }
    if w < -180.0 {
        w += 360.0;
    }
    w
}
/// 0 below 0, 1 above 1, and a soft curve between.
pub fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
/// How far to go this frame towards a goal chased at `rate`.
pub fn ease(dt: f32, rate: f32) -> f32 {
    1.0 - (-dt * rate).exp()
}

/// Chance, different each time the game starts.
pub struct Dice(u64);

impl Dice {
    pub fn new() -> Self {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        Self(now.map_or(1, |t| t.as_nanos() as u64) | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// From 0 up to 1.
    pub fn float(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1 << 24) as f32
    }
    pub fn between(&mut self, min: f32, max: f32) -> f32 {
        min + self.float() * (max - min)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() >> 33) as usize % n
    }
    pub fn coin(&mut self) -> bool {
        self.next() >> 63 == 1
    }
}
/// A Catmull-Rom curve from `p1` to `p2`.
pub fn catmull(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let (t2, t3) = (t * t, t * t * t);
    0.5 * (2.0 * p1 + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3)
}
