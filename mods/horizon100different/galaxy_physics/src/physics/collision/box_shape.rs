// 参数校验刻意写成 `!(x >= 0.0)` 这类"取反比较"：NaN 让比较为 false，取反后即被判非法，
// 这样 NaN 不会悄悄混进求解器。clippy 建议的改写会放过 NaN，故在此显式豁免。
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::physics::core::PhysicsError;
use crate::physics::math::Vec3;

use super::collision_shape::CollisionShape;
use super::sphere_sample::SphereSample;

/// 长方体：8 个角 + 6 个面心 + 体心，全部用半径 `skin` 的球采样。
/// 角球心向内缩 skin，使球面外沿恰好落在真实角点上（误差 < 0.01 格）。
///
/// 对应 Java `dev.galaxyproline.physics.collision.BoxShape`。
pub struct BoxShape {
    half_extents: Vec3,
    samples: Vec<SphereSample>,
    bounds: Vec3,
}

/// 皮肤球半径。Java 版是 `private static final double SKIN = 0.01;`。
const SKIN: f64 = 0.01;

impl BoxShape {
    pub fn try_new(half_extents: Vec3) -> Result<BoxShape, PhysicsError> {
        if !(half_extents.x > SKIN) || !(half_extents.y > SKIN) || !(half_extents.z > SKIN) {
            return Err(PhysicsError::invalid_argument(
                "box half extents must exceed the skin radius",
            ));
        }
        Ok(BoxShape {
            half_extents,
            samples: BoxShape::build(half_extents),
            bounds: half_extents,
        })
    }

    fn build(h: Vec3) -> Vec<SphereSample> {
        let mut points = Vec::with_capacity(15);
        let ix = h.x - SKIN;
        let iy = h.y - SKIN;
        let iz = h.z - SKIN;
        let mut sx = -1;
        while sx <= 1 {
            let mut sy = -1;
            while sy <= 1 {
                let mut sz = -1;
                while sz <= 1 {
                    points.push(SphereSample {
                        local_center: Vec3::new(sx as f64 * ix, sy as f64 * iy, sz as f64 * iz),
                        radius: SKIN,
                    });
                    sz += 2;
                }
                sy += 2;
            }
            sx += 2;
        }
        points.push(SphereSample {
            local_center: Vec3::new(ix, 0.0, 0.0),
            radius: SKIN,
        });
        points.push(SphereSample {
            local_center: Vec3::new(-ix, 0.0, 0.0),
            radius: SKIN,
        });
        points.push(SphereSample {
            local_center: Vec3::new(0.0, iy, 0.0),
            radius: SKIN,
        });
        points.push(SphereSample {
            local_center: Vec3::new(0.0, -iy, 0.0),
            radius: SKIN,
        });
        points.push(SphereSample {
            local_center: Vec3::new(0.0, 0.0, iz),
            radius: SKIN,
        });
        points.push(SphereSample {
            local_center: Vec3::new(0.0, 0.0, -iz),
            radius: SKIN,
        });
        points.push(SphereSample {
            local_center: Vec3::ZERO,
            radius: SKIN,
        });
        points
    }

    /// 实心长方体惯性张量。
    pub fn inertia_diagonal(&self, mass: f64) -> Vec3 {
        let x = self.half_extents.x * 2.0;
        let y = self.half_extents.y * 2.0;
        let z = self.half_extents.z * 2.0;
        Vec3::new(
            mass * (y * y + z * z) / 12.0,
            mass * (x * x + z * z) / 12.0,
            mass * (x * x + y * y) / 12.0,
        )
    }

    pub fn half_extents(&self) -> Vec3 {
        self.half_extents
    }

    /// 实体体积：浮力要用它算排开液体量。
    pub fn volume(&self) -> f64 {
        8.0 * self.half_extents.x * self.half_extents.y * self.half_extents.z
    }
}

impl CollisionShape for BoxShape {
    fn samples(&self) -> &[SphereSample] {
        &self.samples
    }

    fn local_bounds(&self) -> Vec3 {
        self.bounds
    }

    fn bounding_radius(&self) -> f64 {
        self.half_extents.length()
    }

    fn volume(&self) -> f64 {
        BoxShape::volume(self)
    }
}
