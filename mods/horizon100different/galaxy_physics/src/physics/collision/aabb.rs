use crate::physics::core::PhysicsError;
use crate::physics::math::Vec3;

/// 世界空间轴对齐包围盒。
///
/// 对应 Java `dev.galaxyproline.physics.collision.Aabb`（record）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn try_new(min: Vec3, max: Vec3) -> Result<Aabb, PhysicsError> {
        if min.x > max.x || min.y > max.y || min.z > max.z {
            return Err(PhysicsError::invalid_argument("invalid aabb"));
        }
        Ok(Aabb { min, max })
    }

    /// 不做校验的构造（Java 版 record 的紧凑构造器会校验，需要校验时用 `try_new`）。
    pub fn new(min: Vec3, max: Vec3) -> Aabb {
        Aabb { min, max }
    }

    pub fn around(center: Vec3, half_extents: Vec3) -> Aabb {
        Aabb {
            min: center.sub(half_extents),
            max: center.add(half_extents),
        }
    }

    pub fn overlaps(&self, other: &Aabb) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
            && self.min.z <= other.max.z
            && self.max.z >= other.min.z
    }

    pub fn closest_point(&self, point: Vec3) -> Vec3 {
        Vec3::new(
            clamp(point.x, self.min.x, self.max.x),
            clamp(point.y, self.min.y, self.max.y),
            clamp(point.z, self.min.z, self.max.z),
        )
    }

    pub fn center(&self) -> Vec3 {
        self.min.add(self.max).scale(0.5)
    }

    /// 两个盒的重叠体积；不重叠返回 0。浮力用这个算排开液体量。
    pub fn intersection_volume(&self, other: &Aabb) -> f64 {
        let dx = self.max.x.min(other.max.x) - self.min.x.max(other.min.x);
        let dy = self.max.y.min(other.max.y) - self.min.y.max(other.min.y);
        let dz = self.max.z.min(other.max.z) - self.min.z.max(other.min.z);
        if dx <= 0.0 || dy <= 0.0 || dz <= 0.0 {
            return 0.0;
        }
        dx * dy * dz
    }

    pub fn volume(&self) -> f64 {
        (self.max.x - self.min.x) * (self.max.y - self.min.y) * (self.max.z - self.min.z)
    }
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}
