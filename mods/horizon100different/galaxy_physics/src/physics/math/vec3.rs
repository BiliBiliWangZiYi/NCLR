// `add`/`sub` 刻意保持 Java `Vec3.add/sub` 的名字，方便与原库逐行对照，
// 不改成 `std::ops::Add`/`Sub`  trait 实现。
#![allow(clippy::should_implement_trait)]

use std::fmt;

/// 不可变三维向量。物理求解器内部用标量运算避免分配，公开 API 用本类型。
///
/// 对应 Java `dev.galaxyproline.physics.math.Vec3`。所有方法都是值语义
/// （Java 端是不可变对象，Rust 端 `Copy`），因此不会出现别名修改。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    pub const UNIT_X: Vec3 = Vec3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    };
    pub const UNIT_Y: Vec3 = Vec3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };
    pub const UNIT_Z: Vec3 = Vec3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };

    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Vec3 { x, y, z }
    }

    pub const fn of(x: f64, y: f64, z: f64) -> Self {
        Vec3 { x, y, z }
    }

    pub fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    pub fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    pub fn scale(self, s: f64) -> Vec3 {
        Vec3::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn negate(self) -> Vec3 {
        Vec3::new(-self.x, -self.y, -self.z)
    }

    pub fn add_scaled(self, o: Vec3, s: f64) -> Vec3 {
        Vec3::new(self.x + o.x * s, self.y + o.y * s, self.z + o.z * s)
    }

    pub fn dot(self, o: Vec3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Vec3) -> Vec3 {
        Vec3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    pub fn length_squared(self) -> f64 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    pub fn length(self) -> f64 {
        self.length_squared().sqrt()
    }

    /// 长度为零时返回零向量（而不是 NaN）。物理代码里零向量必须能安全传播。
    pub fn normalized(self) -> Vec3 {
        let len = (self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if len < 1.0e-12 {
            return Vec3::ZERO;
        }
        let inv = 1.0 / len;
        Vec3::new(self.x * inv, self.y * inv, self.z * inv)
    }

    pub fn distance_to(self, o: Vec3) -> f64 {
        self.sub(o).length()
    }

    pub fn min(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }

    pub fn max(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

impl fmt::Display for Vec3 {
    /// 与 Java `Vec3.toString()` 的 `String.format("(%.4f, %.4f, %.4f)")` 保持同一形状，
    /// 这样 Java/Rust 两边的演示输出可以直接对照。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({:.4}, {:.4}, {:.4})", self.x, self.y, self.z)
    }
}
