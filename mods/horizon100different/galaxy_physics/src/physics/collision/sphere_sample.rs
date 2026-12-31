use crate::physics::core::PhysicsError;
use crate::physics::math::Vec3;

/// 碰撞形状的一个球体采样点（刚体局部坐标）。多采样是"接触不能只有单点"的硬性前提。
///
/// 对应 Java `dev.galaxyproline.physics.collision.SphereSample`（record）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SphereSample {
    pub local_center: Vec3,
    pub radius: f64,
}

impl SphereSample {
    /// Java record 的紧凑构造器里 `radius <= 0` 会抛 `IllegalArgumentException`。
    pub fn try_new(local_center: Vec3, radius: f64) -> Result<SphereSample, PhysicsError> {
        if radius <= 0.0 {
            return Err(PhysicsError::invalid_argument(
                "sample radius must be positive",
            ));
        }
        Ok(SphereSample {
            local_center,
            radius,
        })
    }
}
