// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The cutscenes' places, turns and curves.
use crate::mth::{self, lerp};
use std::ops::{Add, Mul, Sub};

pub const RAD: f32 = std::f32::consts::PI / 180.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3(pub [f64; 3]);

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
    fn mul(self, by: f64) -> Self {
        Self(self.0.map(|c| c * by))
    }
}

impl V3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self([x, y, z])
    }

    pub fn up(self, by: f64) -> Self {
        self + Self::new(0.0, by, 0.0)
    }

    pub fn dot(self, o: Self) -> f64 {
        self.0.iter().zip(o.0).map(|(a, b)| a * b).sum()
    }

    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    pub fn unit_or(self, or: Self) -> Self {
        let length = self.length();
        if length > 1.0e-6 { self * (1.0 / length) } else { or }
    }

    pub fn toward(self, o: Self, t: f32) -> Self {
        self + (o - self) * f64::from(t)
    }

    pub fn block(self) -> [i32; 3] {
        self.0.map(|c| c.floor() as i32)
    }
}

/// Where the camera is and how it looks, in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub at: V3,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub fov: f32,
}

impl Pose {
    pub fn looking(at: V3, target: V3, roll: f32, fov: f32) -> Self {
        let [yaw, pitch] = angles(target - at);
        Self { at, yaw, pitch, roll, fov }
    }
}

/// The yaw and the pitch that look along `way`.
pub fn angles(way: V3) -> [f32; 2] {
    let [x, y, z] = way.0;
    [(-x).atan2(z).to_degrees() as f32, -y.atan2(x.hypot(z)).to_degrees() as f32]
}

pub fn clamp01(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}

pub fn smooth(t: f32) -> f32 {
    let t = clamp01(t);
    t * t * (3.0 - 2.0 * t)
}

pub fn smoother(t: f32) -> f32 {
    let t = clamp01(t);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

pub fn sine(t: f32) -> f32 {
    (1.0 - (std::f32::consts::PI * clamp01(t)).cos()) / 2.0
}

pub fn drift(t: f32) -> f32 {
    lerp(0.55, clamp01(t), sine(t))
}

/// How far `value` is from `a` to `b`.
pub fn progress(value: f32, a: f32, b: f32) -> f32 {
    if a == b { 1.0 } else { (value - a) / (b - a) }
}

pub fn wrap(degrees: f32) -> f32 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

pub fn lerp_angle(t: f32, from: f32, to: f32) -> f32 {
    from + wrap(to - from) * t
}

pub fn forward(yaw: f32) -> V3 {
    V3::new(f64::from(-mth::sin(yaw * RAD)), 0.0, f64::from(mth::cos(yaw * RAD)))
}

pub fn right(yaw: f32) -> V3 {
    V3::new(f64::from(-mth::cos(yaw * RAD)), 0.0, f64::from(-mth::sin(yaw * RAD)))
}

/// Slow waves that never look the same, from -1 to 1.
pub fn noise(t: f32, seed: u8) -> f32 {
    let p = f32::from(seed) * 1.618;
    mth::sin(t + p) * 0.5 + mth::sin(t * 2.13 + p * 2.7) * 0.3 + mth::sin(t * 4.57 + p * 5.1) * 0.2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_goes_along_its_way() {
        for yaw in [-170.0f32, -45.0, 0.0, 30.0, 120.0] {
            let [seen, pitch] = angles(forward(yaw));
            assert!(wrap(seen - yaw).abs() < 0.05 && pitch.abs() < 0.01, "{yaw} {seen}");
        }
        assert!(angles(V3::new(0.0, 1.0, 1.0))[1] < -44.9);
    }

    #[test]
    fn angles_turn_the_short_way() {
        assert!((lerp_angle(0.5, 170.0, -170.0) - 180.0).abs() < 0.001);
    }
}
