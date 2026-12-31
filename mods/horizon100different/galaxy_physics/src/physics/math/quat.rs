use super::mat3::Mat3;
use super::vec3::Vec3;
use std::fmt;

/// 单位四元数 (x, y, z, w)。所有对外方法假定实例已归一化。
///
/// 对应 Java `dev.galaxyproline.physics.math.Quat`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
}

impl Quat {
    pub const IDENTITY: Quat = Quat {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    pub const fn new(x: f64, y: f64, z: f64, w: f64) -> Self {
        Quat { x, y, z, w }
    }

    pub fn from_axis_angle(axis: Vec3, angle: f64) -> Quat {
        let n = axis.normalized();
        if n.length_squared() < 0.5 {
            return Quat::IDENTITY;
        }
        let half = angle * 0.5;
        let s = half.sin();
        Quat::new(n.x * s, n.y * s, n.z * s, half.cos())
    }

    pub fn multiply(self, o: Quat) -> Quat {
        Quat::new(
            self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
            self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
        )
    }

    pub fn conjugate(self) -> Quat {
        Quat::new(-self.x, -self.y, -self.z, self.w)
    }

    pub fn normalized(self) -> Quat {
        let len = (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt();
        if len < 1.0e-12 {
            return Quat::IDENTITY;
        }
        let inv = 1.0 / len;
        Quat::new(self.x * inv, self.y * inv, self.z * inv, self.w * inv)
    }

    /// w<0 时取反，得到与自身等价但符号统一的表示。
    /// 角速度绝不能再从四元数差回写（历史缺陷 ⑤），但做等价比较时需要它。
    pub fn with_positive_w(self) -> Quat {
        if self.w < 0.0 {
            Quat::new(-self.x, -self.y, -self.z, -self.w)
        } else {
            self
        }
    }

    pub fn dot(self, o: Quat) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z + self.w * o.w
    }

    /// 用世界坐标角速度对姿态做指数映射积分：q' = (1 + 0.5 * w * dt) * q，再归一化。
    /// 姿态变化永远由角速度驱动，不存在"直接写四元数"的路径。
    pub fn integrate(self, angular_velocity: Vec3, dt: f64) -> Quat {
        let spin = Quat::new(
            angular_velocity.x * dt * 0.5,
            angular_velocity.y * dt * 0.5,
            angular_velocity.z * dt * 0.5,
            1.0,
        );
        spin.multiply(self).normalized()
    }

    pub fn rotate(self, v: Vec3) -> Vec3 {
        let tx = 2.0 * (self.y * v.z - self.z * v.y);
        let ty = 2.0 * (self.z * v.x - self.x * v.z);
        let tz = 2.0 * (self.x * v.y - self.y * v.x);
        Vec3::new(
            v.x + self.w * tx + (self.y * tz - self.z * ty),
            v.y + self.w * ty + (self.z * tx - self.x * tz),
            v.z + self.w * tz + (self.x * ty - self.y * tx),
        )
    }

    pub fn inverse_rotate(self, v: Vec3) -> Vec3 {
        self.conjugate().rotate(v)
    }

    /// 旋转轴（单位向量）与旋转角，角度落在 [0, PI]。
    pub fn axis(self) -> Vec3 {
        let len = (self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if len < 1.0e-12 {
            return Vec3::ZERO;
        }
        Vec3::new(self.x / len, self.y / len, self.z / len)
    }

    pub fn angle(self) -> f64 {
        2.0 * self.w.abs().clamp(0.0, 1.0).acos()
    }

    pub fn nlerp(a: Quat, b: Quat, t: f64) -> Quat {
        let target = if a.dot(b) < 0.0 {
            Quat::new(-b.x, -b.y, -b.z, -b.w)
        } else {
            b
        };
        Quat::new(
            a.x + (target.x - a.x) * t,
            a.y + (target.y - a.y) * t,
            a.z + (target.z - a.z) * t,
            a.w + (target.w - a.w) * t,
        )
        .normalized()
    }

    pub fn to_mat3(self) -> Mat3 {
        let xx = self.x * self.x;
        let yy = self.y * self.y;
        let zz = self.z * self.z;
        let xy = self.x * self.y;
        let xz = self.x * self.z;
        let yz = self.y * self.z;
        let wx = self.w * self.x;
        let wy = self.w * self.y;
        let wz = self.w * self.z;
        Mat3::new(
            1.0 - 2.0 * (yy + zz),
            2.0 * (xy - wz),
            2.0 * (xz + wy),
            2.0 * (xy + wz),
            1.0 - 2.0 * (xx + zz),
            2.0 * (yz - wx),
            2.0 * (xz - wy),
            2.0 * (yz + wx),
            1.0 - 2.0 * (xx + yy),
        )
    }
}

impl fmt::Display for Quat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({:.4}, {:.4}, {:.4}, {:.4})", self.x, self.y, self.z, self.w)
    }
}
