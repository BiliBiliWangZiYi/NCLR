// SPDX-License-Identifier: MPL-2.0
// A port to Horizon of Elytra Contrails by dbrighthd (https://github.com/dbrighthd/elytratrails).

//! Where a gliding player's wingtips are. The original asks the game's own renderer to pose the
//! elytra model and reads the wingtips through its parts; Horizon gives a mod no renderer to ask,
//! so this builds the same pose from the same rules: Horizon's `ElytraAnimation`, its
//! `base_transform` for a gliding avatar (`AvatarRenderer.setupRotations`), `WingsLayer`'s offset
//! and the elytra model's two wings. No game code here, so it is tested on its own.

use std::f64::consts::PI;

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn length_sqr(a: V3) -> f64 {
    dot(a, a)
}
pub fn length(a: V3) -> f64 {
    length_sqr(a).sqrt()
}
pub fn distance(a: V3, b: V3) -> f64 {
    length(sub(a, b))
}
/// `Vec3.normalize`: zero for a vector shorter than 1e-5.
pub fn normalize(a: V3) -> V3 {
    let l = length(a);
    if l < 1.0e-5 { [0.0; 3] } else { scale(a, 1.0 / l) }
}
pub fn lerp3(t: f64, a: V3, b: V3) -> V3 {
    add(a, scale(sub(b, a), t))
}
pub fn finite(a: V3) -> bool {
    a.iter().all(|v| v.is_finite())
}

/// A 4x4 transform, row-major, acting on column vectors (`m * p`), as JOML's and glam's do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M4(pub [[f64; 4]; 4]);

impl M4 {
    pub const IDENTITY: M4 = M4([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);

    pub fn mul(&self, o: &M4) -> M4 {
        let mut r = [[0.0; 4]; 4];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = (0..4).map(|k| self.0[i][k] * o.0[k][j]).sum();
            }
        }
        M4(r)
    }
    pub fn translation(t: V3) -> M4 {
        let mut m = Self::IDENTITY;
        m.0[0][3] = t[0];
        m.0[1][3] = t[1];
        m.0[2][3] = t[2];
        m
    }
    pub fn scaling(s: V3) -> M4 {
        let mut m = Self::IDENTITY;
        m.0[0][0] = s[0];
        m.0[1][1] = s[1];
        m.0[2][2] = s[2];
        m
    }
    pub fn rot_x(a: f64) -> M4 {
        let (s, c) = a.sin_cos();
        M4([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, c, -s, 0.0],
            [0.0, s, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }
    pub fn rot_y(a: f64) -> M4 {
        let (s, c) = a.sin_cos();
        M4([
            [c, 0.0, s, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [-s, 0.0, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }
    pub fn rot_z(a: f64) -> M4 {
        let (s, c) = a.sin_cos();
        M4([
            [c, -s, 0.0, 0.0],
            [s, c, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }
    pub fn apply(&self, p: V3) -> V3 {
        let m = &self.0;
        [
            m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
            m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
            m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
        ]
    }
}

/// Wraps degrees into -180..180 (`Mth.wrapDegrees`).
pub fn wrap_degrees(d: f64) -> f64 {
    let mut d = d % 360.0;
    if d >= 180.0 {
        d -= 360.0;
    }
    if d < -180.0 {
        d += 360.0;
    }
    d
}

/// `LivingEntity.elytraAnimationState`, as Horizon's `ElytraAnimation` eases it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElytraAnimation {
    pub old: [f64; 3],
    pub angles: [f64; 3],
}

impl Default for ElytraAnimation {
    fn default() -> Self {
        Self { old: [0.0; 3], angles: [0.0; 3] }
    }
}

impl ElytraAnimation {
    pub fn tick(&mut self, flying: bool, crouching: bool, velocity: V3) {
        self.old = self.angles;
        let target = if flying {
            let len = length(velocity);
            let ratio = if velocity[1] < 0.0 && len > 0.0 {
                1.0 - (-velocity[1] / len).powf(1.5)
            } else {
                1.0
            };
            [
                PI / 12.0 + (PI / 9.0 - PI / 12.0) * ratio,
                0.0,
                -PI / 12.0 + (-PI / 2.0 + PI / 12.0) * ratio,
            ]
        } else if crouching {
            [PI * 2.0 / 9.0, 0.087_266_46, -PI / 4.0]
        } else {
            [PI / 12.0, 0.0, -PI / 12.0]
        };
        for (a, t) in self.angles.iter_mut().zip(target) {
            *a += (t - *a) * 0.3;
        }
    }
    pub fn at(&self, partial: f64) -> [f64; 3] {
        std::array::from_fn(|i| self.old[i] + (self.angles[i] - self.old[i]) * partial)
    }
}

/// `LivingEntity.tick`'s body target and `tickHeadTurn` for a player, as Horizon turns another
/// player's body: toward where it moves (backwards when moving back), within 50 degrees of the
/// look. Returns the new body yaw.
pub fn body_turn(body: f64, yaw: f64, moved: V3) -> f64 {
    let (dx, dz) = (moved[0], moved[2]);
    let mut target = body;
    if dx * dx + dz * dz > 0.002_500_000_2 {
        let walk = dz.atan2(dx).to_degrees() - 90.0;
        let facing = (wrap_degrees(yaw) - walk).abs();
        target = if 95.0 < facing && facing < 265.0 { walk - 180.0 } else { walk };
    }
    let mut body = body + wrap_degrees(target - body) * 0.3;
    let head = wrap_degrees(yaw - body);
    if head.abs() > 50.0 {
        body += head - head.signum() * 50.0;
    }
    body
}

/// What a frame knows of one gliding player.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    /// The feet, interpolated to the frame.
    pub at: V3,
    /// The body's yaw, degrees.
    pub body_yaw: f64,
    /// The look's yaw and pitch, degrees, interpolated.
    pub yaw: f64,
    pub pitch: f64,
    /// The velocity, interpolated between the last two ticks (`getDeltaMovementLerped`).
    pub velocity: V3,
    /// `fallFlyingTicks` plus the partial tick.
    pub glide_ticks: f64,
    /// The wings' angles at the frame.
    pub wings: [f64; 3],
    pub crouching: bool,
    /// `minecraft:scale`.
    pub scale: f64,
    /// The twirl's extra roll in radians and its axis (0 x, 1 y, 2 z).
    pub twirl: f64,
    pub twirl_axis: u8,
}

/// `LivingEntityRenderState.fallFlyingScale`.
pub fn fall_flying_scale(glide_ticks: f64) -> f64 {
    (glide_ticks * glide_ticks / 100.0).clamp(0.0, 1.0)
}

/// The transform from the player model's space (in blocks, before the model's flip) to the
/// world: Horizon's `base_transform` for a gliding avatar, with the twirl
/// (`AvatarRendererMixin`) at the end of `setupRotations`.
pub fn model_transform(p: &Pose) -> M4 {
    let mut m = M4::translation(p.at)
        .mul(&M4::scaling([p.scale; 3]))
        .mul(&M4::rot_y((180.0 - p.body_yaw).to_radians()));
    let scale = (p.glide_ticks * p.glide_ticks / 100.0).min(1.0);
    m = m.mul(&M4::rot_x((scale * (-90.0 - p.pitch)).to_radians()));
    let yaw = p.yaw.to_radians();
    let view_scale = p.pitch.to_radians().cos();
    let (look_x, look_z) = (-yaw.sin() * view_scale, yaw.cos() * view_scale);
    let view_length = look_x * look_x + look_z * look_z;
    let v = p.velocity;
    let speed = v[0] * v[0] + v[2] * v[2];
    if speed > 1.0e-5 && view_length > 1.0e-5 {
        let d = (v[0] * look_x + v[2] * look_z) / (speed * view_length).sqrt();
        let sign = (v[0] * look_z - v[2] * look_x).signum();
        m = m.mul(&M4::rot_y(sign * d.abs().min(1.0).acos()));
    }
    if p.twirl != 0.0 {
        m = m.mul(&match p.twirl_axis {
            0 => M4::rot_x(p.twirl),
            2 => M4::rot_z(p.twirl),
            _ => M4::rot_y(p.twirl),
        });
    }
    m.mul(&M4::scaling([-1.0, -1.0, 1.0]))
        .mul(&M4::translation([0.0, -1.501, 0.0]))
}

/// `ModelPart.translateAndRotate` of one elytra wing: its pivot in pixels, then
/// `rotationZYX(z, y, x)`.
fn wing_part(left: bool, wings: [f64; 3], crouching: bool) -> M4 {
    let side = if left { 1.0 } else { -1.0 };
    let pivot = [5.0 * side / 16.0, if crouching { 3.0 / 16.0 } else { 0.0 }, 0.0];
    M4::translation(pivot)
        .mul(&M4::rot_z(side * wings[2]))
        .mul(&M4::rot_y(side * wings[1]))
        .mul(&M4::rot_x(wings[0]))
}

/// `ModelTransformationUtil.computeWingOpenness`: how far the wing is spread, 0 to 1.
pub fn wing_openness(z_rot: f64) -> f64 {
    let closed = 0.287_662_77;
    let open = 1.54;
    crate::twirl::Ease::Sine.ease_in((z_rot.abs() - closed) / (open - closed))
}

/// `ModelTransformationUtil.getSignedElytraAoACalculation`.
pub fn signed_aoa_factor(velocity: V3, pitch: f64) -> f64 {
    let speed_sqr = length_sqr(velocity);
    if speed_sqr < 1.0e-12 {
        return 1.0;
    }
    let inv = 1.0 / speed_sqr.sqrt();
    let horiz = (velocity[0] * velocity[0] + velocity[2] * velocity[2]).sqrt() * inv;
    let vert = velocity[1] * inv;
    let p = -pitch.to_radians();
    let (look_horiz, look_vert) = (p.cos(), p.sin());
    let cos_aoa = look_horiz * horiz + look_vert * vert;
    let sin_aoa = look_vert * horiz - look_horiz * vert;
    (if sin_aoa < 0.0 { cos_aoa } else { 1.0 }).abs()
}

/// The look vector of yaw and pitch (`Entity.calculateViewVector`).
pub fn look(yaw: f64, pitch: f64) -> V3 {
    let (p, y) = (pitch.to_radians(), -yaw.to_radians());
    let (cy, sy, cp, sp) = (y.cos(), y.sin(), p.cos(), p.sin());
    [sy * cp, -sp, cy * cp]
}

/// `getUnsignedAOARaw`: the angle between the look and the motion, radians.
pub fn unsigned_aoa(yaw: f64, pitch: f64, velocity: V3) -> f64 {
    let l = look(yaw, pitch);
    let d = length(l) * length(velocity);
    if d <= 0.0 {
        return 0.0;
    }
    let a = (dot(l, velocity) / d).clamp(-1.0, 1.0).acos();
    if a.is_finite() { a } else { 0.0 }
}

/// How a wingtip is placed (the original's per-player wingtip settings).
#[derive(Clone, Copy, Debug)]
pub struct TipSettings {
    pub moves_with_elytra_angle: bool,
    pub moves_with_aoa: bool,
    pub vertical: f64,
    pub horizontal: f64,
    pub depth: f64,
}

/// `WingTipSampler.computeTransformedWingTip` for both wings: the left tip, then the right, in
/// the world. `aoa_factor` is [`signed_aoa_factor`] of the player's own velocity and pitch.
pub fn wingtips(p: &Pose, tip: TipSettings, aoa_factor: f64) -> [V3; 2] {
    let model = model_transform(p).mul(&M4::translation([0.0, 0.0, 0.125]));
    [true, false].map(|left| {
        let side = if left { -1.0 } else { 1.0 };
        let local = [side * 11.0 / 16.0, 21.0 / 16.0, 3.0 / 16.0];
        let z_rot = if left { p.wings[2] } else { -p.wings[2] };
        let spread = wing_openness(z_rot);
        let mut x_scale = tip.depth;
        let mut z_scale = (1.0 + tip.vertical * 2.0) / 3.0;
        let y_scale = tip.horizontal;
        if tip.moves_with_elytra_angle {
            x_scale = 1.0 / 3.0 + (1.0 - 1.0 / 3.0) * spread;
        }
        if tip.moves_with_aoa {
            z_scale = 1.0 / 3.0 + (1.0 - 1.0 / 3.0) * aoa_factor;
        }
        let scaled = [local[0] * x_scale, local[1] * y_scale, local[2] * z_scale];
        model.mul(&wing_part(left, p.wings, p.crouching)).apply(scaled)
    })
}

/// `SplineInterpolation.catmullRom`.
pub fn catmull_rom(p0: V3, p1: V3, p2: V3, p3: V3, t: f64) -> V3 {
    let (t2, t3) = (t * t, t * t * t);
    std::array::from_fn(|i| {
        0.5 * (2.0 * p1[i]
            + (p2[i] - p0[i]) * t
            + (2.0 * p0[i] - 5.0 * p1[i] + 4.0 * p2[i] - p3[i]) * t2
            + (3.0 * p1[i] - p0[i] - 3.0 * p2[i] + p3[i]) * t3)
    })
}

/// `SplineInterpolation.catmullRomTangent`.
pub fn catmull_rom_tangent(p0: V3, p1: V3, p2: V3, p3: V3, t: f64) -> V3 {
    let t2 = t * t;
    std::array::from_fn(|i| {
        0.5 * ((p2[i] - p0[i])
            + (2.0 * p0[i] - 5.0 * p1[i] + 4.0 * p2[i] - p3[i]) * 2.0 * t
            + (3.0 * p1[i] - p0[i] - 3.0 * p2[i] + p3[i]) * 3.0 * t2)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gliding(yaw: f64, pitch: f64, velocity: V3) -> Pose {
        let mut wings = ElytraAnimation::default();
        for _ in 0..40 {
            wings.tick(true, false, velocity);
        }
        Pose {
            at: [0.0, 64.0, 0.0],
            body_yaw: yaw,
            yaw,
            pitch,
            velocity,
            glide_ticks: 40.0,
            wings: wings.at(1.0),
            crouching: false,
            scale: 1.0,
            twirl: 0.0,
            twirl_axis: 1,
        }
    }

    const TIP: TipSettings = TipSettings {
        moves_with_elytra_angle: true,
        moves_with_aoa: true,
        vertical: 0.5,
        horizontal: 1.0,
        depth: 1.0,
    };

    #[test]
    fn wings_ease_toward_the_glide_angles() {
        let mut w = ElytraAnimation::default();
        for _ in 0..60 {
            w.tick(true, false, [0.0, 0.0, 1.0]);
        }
        assert!((w.angles[0] - PI / 9.0).abs() < 1e-6);
        assert!((w.angles[2] + PI / 2.0).abs() < 1e-6);
    }

    #[test]
    fn tips_trail_behind_and_to_each_side_when_flying_level_south() {
        // Facing south (+z), level, moving south.
        let p = gliding(0.0, 0.0, [0.0, 0.0, 1.5]);
        let [left, right] = wingtips(&p, TIP, signed_aoa_factor(p.velocity, p.pitch));
        // Lying along the flight, feet at z 0 and head at z 1.5: the tips are between them, on
        // the back, which faces up.
        assert!(left[2] > 0.0 && left[2] < 1.5, "{left:?} {right:?}");
        assert!(left[1] > 64.0, "{left:?}");
        // The player's left, facing south, is +x (east).
        assert!(left[0] > 0.3 && right[0] < -0.3, "{left:?} {right:?}");
        assert!((left[1] - right[1]).abs() < 1e-9);
        assert!((left[0] + right[0]).abs() < 1e-9);
    }

    #[test]
    fn a_roll_twirl_lifts_one_tip_and_drops_the_other() {
        let mut p = gliding(0.0, 0.0, [0.0, 0.0, 1.5]);
        p.twirl = PI / 2.0;
        let [left, right] = wingtips(&p, TIP, 1.0);
        assert!((left[1] - right[1]).abs() > 0.5, "{left:?} {right:?}");
    }

    #[test]
    fn body_turns_toward_its_motion_within_fifty_degrees() {
        let body = body_turn(0.0, 90.0, [0.0, 0.0, 0.0]);
        assert!((wrap_degrees(90.0 - body)).abs() <= 50.0 + 1e-9);
    }

    #[test]
    fn openness_is_zero_closed_and_one_open() {
        assert_eq!(wing_openness(0.2), 0.0);
        assert_eq!(wing_openness(1.6), 1.0);
    }

    #[test]
    fn spline_passes_through_its_middle_points() {
        let (a, b, c, d) = ([0.0; 3], [1.0, 0.0, 0.0], [2.0, 1.0, 0.0], [3.0, 1.0, 0.0]);
        assert_eq!(catmull_rom(a, b, c, d, 0.0), b);
        let e = catmull_rom(a, b, c, d, 1.0);
        assert!(distance(e, c) < 1e-12);
    }

    #[test]
    fn aoa_is_zero_along_the_look() {
        let v = scale(look(30.0, 20.0), 2.0);
        assert!(unsigned_aoa(30.0, 20.0, v) < 1e-6);
        assert_eq!(signed_aoa_factor([0.0; 3], 0.0), 1.0);
    }
}
