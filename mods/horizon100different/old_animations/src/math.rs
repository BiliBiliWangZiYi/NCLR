//! Pure-std 1.7.10 first-person swing state machine and rigid transform math.
//!
//! Computes the exact rigid delta `H = T(P) * R_swing * T(-P)` that transforms
//! a non-swinging first-person item pose (`attack == 0`) into Minecraft 1.7.10's
//! swinging pose (`transformFirstPersonItem(equip, swing)`), decomposed into
//! Horizon's `HandRender` `(translation, [pitch, yaw, roll])` convention:
//! `T(x, y, z) * Rx(pitch) * Ry(yaw) * Rz(roll)`.

use std::f32::consts::PI;

/// Classic Minecraft 1.7 / vanilla `LivingEntity.SwingState` (default 6 ticks).
#[derive(Clone, Copy, Debug, Default)]
pub struct SwingState {
    pub active: bool,
    pub ticks: i32,
    pub duration: i32,
    pub old_animation: f32,
    pub animation: f32,
}

impl SwingState {
    /// Start or restart a swing if idle or past halfway through the current swing
    /// (matches Minecraft 1.7.10 `EntityLivingBase.swingItem()`).
    pub fn start_if_able(&mut self, duration: i32) -> bool {
        let duration = duration.max(2);
        if self.active && self.ticks <= self.duration / 2 && self.ticks > 0 {
            return false;
        }
        if !self.active {
            self.old_animation = 0.0;
            self.animation = 0.0;
        }
        self.active = true;
        self.duration = duration;
        self.ticks = 0;
        true
    }

    /// Advance one client tick (20 TPS).
    pub fn tick(&mut self) {
        self.old_animation = self.animation;
        if self.active {
            if self.duration > 0 {
                self.animation = (self.ticks as f32 / self.duration as f32).min(1.0);
            }
            let current = self.ticks;
            self.ticks += 1;
            if current >= self.duration {
                self.active = false;
                self.animation = 0.0;
            }
        } else {
            self.animation = 0.0;
        }
    }

    /// Interpolated swing progress `[0.0, 1.0)` for `partial_tick`, with 1.7.10
    /// wrap-around continuity when a swing restarts halfway through.
    pub fn progress(&self, partial: f32) -> f32 {
        let partial = partial.clamp(0.0, 1.0);
        let raw = if self.animation >= self.old_animation {
            self.old_animation + (self.animation - self.old_animation) * partial
        } else {
            self.old_animation + (self.animation + 1.0 - self.old_animation) * partial
        };
        if raw >= 1.0 { raw - 1.0 } else { raw.max(0.0) }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// 3x3 row-major matrix.
type Mat3 = [[f32; 3]; 3];

fn mul3(a: Mat3, b: Mat3) -> Mat3 {
    let mut out = [[0.0f32; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

fn mul_vec3(m: Mat3, v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn rot_x(deg: f32) -> Mat3 {
    let (s, c) = deg.to_radians().sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

fn rot_y(deg: f32) -> Mat3 {
    let (s, c) = deg.to_radians().sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

fn rot_z(deg: f32) -> Mat3 {
    let (s, c) = deg.to_radians().sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

/// Conjugate a 3x3 rotation matrix by `diag(-1, 1, 1)` to mirror right-hand -> left-hand.
fn mirror_x(m: Mat3) -> Mat3 {
    [
        [m[0][0], -m[0][1], -m[0][2]],
        [-m[1][0], m[1][1], m[1][2]],
        [-m[2][0], m[2][1], m[2][2]],
    ]
}

/// Decompose an orthonormal rotation matrix `R` into `(pitch, yaw, roll)` in degrees
/// such that `Rx(pitch) * Ry(yaw) * Rz(roll) == R`.
pub fn decompose_xyz_deg(r: Mat3) -> [f32; 3] {
    let sb = r[0][2].clamp(-1.0, 1.0);
    let b = sb.asin();
    let cb = b.cos();
    let (a, c) = if cb.abs() > 1e-5 {
        ((-r[1][2]).atan2(r[2][2]), (-r[0][1]).atan2(r[0][0]))
    } else {
        (r[2][1].atan2(r[1][1]), 0.0)
    };
    [a.to_degrees(), b.to_degrees(), c.to_degrees()]
}

/// Compute Horizon `HandRender` `(translation, rotation_deg)` for a 1.7.10 swing
/// of progress `swing` in `[0.0, 1.0]` around the first-person arm pivot.
///
/// Applying `T(translation) * Rx(pitch) * Ry(yaw) * Rz(roll)` on the left of
/// Horizon's `legacy_item_pose(..., attack = 0.0, ...)` produces the exact
/// Minecraft 1.7.10 `transformFirstPersonItem(equip, swing)` pose.
pub fn swing_hand_delta(left: bool, equip: f32, swing: f32) -> ([f32; 3], [f32; 3]) {
    let s = swing.clamp(0.0, 1.0);
    if s <= 1e-5 {
        return ([0.0; 3], [0.0; 3]);
    }

    let f = (s * s * PI).sin();
    let f1 = (s.sqrt() * PI).sin();

    // Right-hand 1.7.10 swing rotation conjugated into hand view space:
    // Ry(45) * Ry(f * -20) * Rz(f1 * -20) * Rx(f1 * -80) * Ry(-45)
    let r_swing = mul3(
        mul3(rot_y(45.0 + f * -20.0), rot_z(f1 * -20.0)),
        mul3(rot_x(f1 * -80.0), rot_y(-45.0)),
    );
    let r = if left { mirror_x(r_swing) } else { r_swing };

    // Arm pivot in hand view space (matches `first_person.rs`).
    let invert = if left { -1.0 } else { 1.0 };
    let pivot = [invert * 0.56, -0.52 - equip * 0.6, -0.72];
    let rotated_pivot = mul_vec3(r, pivot);
    let translation = [
        pivot[0] - rotated_pivot[0],
        pivot[1] - rotated_pivot[1],
        pivot[2] - rotated_pivot[2],
    ];
    let rotation_deg = decompose_xyz_deg(r);

    (translation, rotation_deg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn euler_decomposition_reconstructs_rotation_for_all_swings() {
        for &left in &[false, true] {
            for i in 0..=100 {
                let s = i as f32 / 100.0;
                let (t, [pitch, yaw, roll]) = swing_hand_delta(left, 0.15, s);
                let recon = mul3(mul3(rot_x(pitch), rot_y(yaw)), rot_z(roll));

                // Recompute expected rotation directly.
                let f = (s * s * PI).sin();
                let f1 = (s.sqrt() * PI).sin();
                let mut expected = mul3(
                    mul3(rot_y(45.0 + f * -20.0), rot_z(f1 * -20.0)),
                    mul3(rot_x(f1 * -80.0), rot_y(-45.0)),
                );
                if left {
                    expected = mirror_x(expected);
                }

                for r in 0..3 {
                    for c in 0..3 {
                        let diff = (recon[r][c] - expected[r][c]).abs();
                        assert!(
                            diff < 1e-4,
                            "left={left} s={s} [{r}][{c}] recon={} expected={}",
                            recon[r][c],
                            expected[r][c]
                        );
                    }
                }
                // Check pivot invariance: H * pivot == pivot.
                let invert = if left { -1.0 } else { 1.0 };
                let pivot = [invert * 0.56, -0.52 - 0.15 * 0.6, -0.72];
                let moved = mul_vec3(recon, pivot);
                for k in 0..3 {
                    let diff = (moved[k] + t[k] - pivot[k]).abs();
                    assert!(diff < 1e-4, "pivot moved on axis {k}: diff={diff}");
                }
            }
        }
    }

    #[test]
    fn swing_state_cycles_smoothly_when_held() {
        let mut sw = SwingState::default();
        assert!(sw.start_if_able(6));
        for _ in 0..3 {
            sw.tick();
        }
        // Halfway through 6-tick swing (ticks == 3): still in first half -> false
        assert!(!sw.start_if_able(6));
        sw.tick();
        // Now ticks == 4 (> 3) -> restarts cleanly
        assert!(sw.start_if_able(6));
        sw.tick();
        let mid = sw.progress(0.5);
        assert!((0.0..=1.0).contains(&mid));
    }
}
