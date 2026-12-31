// 参数校验刻意写成 `!(x >= 0.0)` 这类"取反比较"：NaN 让比较为 false，取反后即被判非法，
// 这样 NaN 不会悄悄混进求解器。clippy 建议的改写会放过 NaN，故在此显式豁免。
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::physics::core::PhysicsError;
use crate::physics::math::Vec3;

use super::collision_shape::CollisionShape;
use super::sphere_sample::SphereSample;

/// 沿局部 Y 轴延伸的胶囊，用等距球采样近似。
///
/// 惯性张量按"圆柱 + 同心球"的经典近似计算（见 [`CapsuleShape::inertia_diagonal`]）。
///
/// 对应 Java `dev.galaxyproline.physics.collision.CapsuleShape`。
pub struct CapsuleShape {
    radius: f64,
    half_length: f64,
    samples: Vec<SphereSample>,
    bounds: Vec3,
}

impl CapsuleShape {
    pub fn try_new(radius: f64, half_length: f64) -> Result<CapsuleShape, PhysicsError> {
        if !(radius > 0.0) || !(half_length >= 0.0) {
            return Err(PhysicsError::invalid_argument(
                "invalid capsule dimensions",
            ));
        }
        Ok(CapsuleShape {
            radius,
            half_length,
            samples: CapsuleShape::build(radius, half_length),
            bounds: Vec3::new(radius, half_length + radius, radius),
        })
    }

    fn build(radius: f64, half_length: f64) -> Vec<SphereSample> {
        if half_length <= 1.0e-9 {
            // 单点球：退化胶囊。半径必然 > 0，故不可能构造失败。
            return vec![SphereSample {
                local_center: Vec3::ZERO,
                radius,
            }];
        }
        let segments = (2.0 * half_length / radius).ceil().max(2.0) as i64;
        let mut points = Vec::with_capacity(segments as usize + 1);
        for i in 0..=segments {
            let t = -half_length + (2.0 * half_length) * i as f64 / segments as f64;
            points.push(SphereSample {
                local_center: Vec3::new(0.0, t, 0.0),
                radius,
            });
        }
        points
    }

    /// 圆柱质量 m_c 与同心球质量 m_s 的组合：
    /// Iy = ½m_c r² + (2/5)m_s r²，Ix = Iz = m_c(h²/3 + r²/4) + (2/5)m_s r²。
    pub fn inertia_diagonal(&self, mass: f64) -> Result<Vec3, PhysicsError> {
        if !(mass > 0.0) {
            return Err(PhysicsError::invalid_argument("mass must be positive"));
        }
        let cylinder_volume = std::f64::consts::PI * self.radius * self.radius * 2.0 * self.half_length;
        let sphere_volume = 4.0 / 3.0 * std::f64::consts::PI * self.radius * self.radius * self.radius;
        let total = cylinder_volume + sphere_volume;
        let cylinder_mass = mass * cylinder_volume / total;
        let sphere_mass = mass * sphere_volume / total;
        let iy = 0.5 * cylinder_mass * self.radius * self.radius
            + 0.4 * sphere_mass * self.radius * self.radius;
        let ix = cylinder_mass * (self.half_length * self.half_length / 3.0 + self.radius * self.radius / 4.0)
            + 0.4 * sphere_mass * self.radius * self.radius;
        Ok(Vec3::new(ix, iy, ix))
    }

    pub fn radius(&self) -> f64 {
        self.radius
    }

    pub fn half_length(&self) -> f64 {
        self.half_length
    }

    /// 近似的实体体积（圆柱 + 两颗半球）：浮力要用它算排开液体量。
    pub fn volume(&self) -> f64 {
        std::f64::consts::PI * self.radius * self.radius * (2.0 * self.half_length)
            + 4.0 / 3.0 * std::f64::consts::PI * self.radius * self.radius * self.radius
    }
}

impl CollisionShape for CapsuleShape {
    fn samples(&self) -> &[SphereSample] {
        &self.samples
    }

    fn local_bounds(&self) -> Vec3 {
        self.bounds
    }

    fn bounding_radius(&self) -> f64 {
        self.half_length + self.radius
    }

    fn volume(&self) -> f64 {
        CapsuleShape::volume(self)
    }
}
