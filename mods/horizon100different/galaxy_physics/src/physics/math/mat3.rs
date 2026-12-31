// `add` 刻意保持 Java `Mat3.add` 的名字，方便与原库逐行对照，
// 不改成 `std::ops::Add` trait 实现。
#![allow(clippy::should_implement_trait)]

use super::vec3::Vec3;
use std::fmt;

/// 3x3 矩阵。世界空间惯性张量与关节有效质量都以它表示。
///
/// 对应 Java `dev.galaxyproline.physics.math.Mat3`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat3 {
    pub m00: f64,
    pub m01: f64,
    pub m02: f64,
    pub m10: f64,
    pub m11: f64,
    pub m12: f64,
    pub m20: f64,
    pub m21: f64,
    pub m22: f64,
}

impl Mat3 {
    pub const IDENTITY: Mat3 = Mat3 {
        m00: 1.0,
        m01: 0.0,
        m02: 0.0,
        m10: 0.0,
        m11: 1.0,
        m12: 0.0,
        m20: 0.0,
        m21: 0.0,
        m22: 1.0,
    };

    pub const ZERO: Mat3 = Mat3 {
        m00: 0.0,
        m01: 0.0,
        m02: 0.0,
        m10: 0.0,
        m11: 0.0,
        m12: 0.0,
        m20: 0.0,
        m21: 0.0,
        m22: 0.0,
    };

    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        m00: f64,
        m01: f64,
        m02: f64,
        m10: f64,
        m11: f64,
        m12: f64,
        m20: f64,
        m21: f64,
        m22: f64,
    ) -> Self {
        Mat3 {
            m00,
            m01,
            m02,
            m10,
            m11,
            m12,
            m20,
            m21,
            m22,
        }
    }

    pub const fn diagonal(x: f64, y: f64, z: f64) -> Self {
        Mat3::new(x, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, z)
    }

    pub fn scale(m: Mat3, s: f64) -> Mat3 {
        Mat3::new(
            m.m00 * s,
            m.m01 * s,
            m.m02 * s,
            m.m10 * s,
            m.m11 * s,
            m.m12 * s,
            m.m20 * s,
            m.m21 * s,
            m.m22 * s,
        )
    }

    /// 返回满足 skew(v) * w == v × w 的反对称矩阵。
    pub fn skew(v: Vec3) -> Mat3 {
        Mat3::new(
            0.0,
            -v.z,
            v.y,
            v.z,
            0.0,
            -v.x,
            -v.y,
            v.x,
            0.0,
        )
    }

    /// 关节有效质量的旋转项：skew(r)ᵀ · I⁻¹ · skew(r)。
    /// 冲量在附着点 r 产生的角速度变化正是经由这一项回传。
    pub fn rotational_term(inverse_inertia_world: Mat3, r: Vec3) -> Mat3 {
        let s = Mat3::skew(r);
        s.transpose().multiply(inverse_inertia_world).multiply(s)
    }

    pub fn multiply_vec(self, v: Vec3) -> Vec3 {
        Vec3::new(
            self.m00 * v.x + self.m01 * v.y + self.m02 * v.z,
            self.m10 * v.x + self.m11 * v.y + self.m12 * v.z,
            self.m20 * v.x + self.m21 * v.y + self.m22 * v.z,
        )
    }

    pub fn multiply(self, o: Mat3) -> Mat3 {
        Mat3::new(
            self.m00 * o.m00 + self.m01 * o.m10 + self.m02 * o.m20,
            self.m00 * o.m01 + self.m01 * o.m11 + self.m02 * o.m21,
            self.m00 * o.m02 + self.m01 * o.m12 + self.m02 * o.m22,
            self.m10 * o.m00 + self.m11 * o.m10 + self.m12 * o.m20,
            self.m10 * o.m01 + self.m11 * o.m11 + self.m12 * o.m21,
            self.m10 * o.m02 + self.m11 * o.m12 + self.m12 * o.m22,
            self.m20 * o.m00 + self.m21 * o.m10 + self.m22 * o.m20,
            self.m20 * o.m01 + self.m21 * o.m11 + self.m22 * o.m21,
            self.m20 * o.m02 + self.m21 * o.m12 + self.m22 * o.m22,
        )
    }

    pub fn add(self, o: Mat3) -> Mat3 {
        Mat3::new(
            self.m00 + o.m00,
            self.m01 + o.m01,
            self.m02 + o.m02,
            self.m10 + o.m10,
            self.m11 + o.m11,
            self.m12 + o.m12,
            self.m20 + o.m20,
            self.m21 + o.m21,
            self.m22 + o.m22,
        )
    }

    pub fn transpose(self) -> Mat3 {
        Mat3::new(
            self.m00,
            self.m10,
            self.m20,
            self.m01,
            self.m11,
            self.m21,
            self.m02,
            self.m12,
            self.m22,
        )
    }

    pub fn determinant(self) -> f64 {
        self.m00 * (self.m11 * self.m22 - self.m12 * self.m21)
            - self.m01 * (self.m10 * self.m22 - self.m12 * self.m20)
            + self.m02 * (self.m10 * self.m21 - self.m11 * self.m20)
    }

    pub fn inverse(self) -> Mat3 {
        let det = self.determinant();
        if det.abs() < 1.0e-12 {
            return Mat3::ZERO;
        }
        let inv = 1.0 / det;
        Mat3::new(
            (self.m11 * self.m22 - self.m12 * self.m21) * inv,
            (self.m02 * self.m21 - self.m01 * self.m22) * inv,
            (self.m01 * self.m12 - self.m02 * self.m11) * inv,
            (self.m12 * self.m20 - self.m10 * self.m22) * inv,
            (self.m00 * self.m22 - self.m02 * self.m20) * inv,
            (self.m02 * self.m10 - self.m00 * self.m12) * inv,
            (self.m10 * self.m21 - self.m11 * self.m20) * inv,
            (self.m01 * self.m20 - self.m00 * self.m21) * inv,
            (self.m00 * self.m11 - self.m01 * self.m10) * inv,
        )
    }

    pub fn solve(self, b: Vec3) -> Vec3 {
        self.inverse().multiply_vec(b)
    }
}

impl fmt::Display for Mat3 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{:.4} {:.4} {:.4}; {:.4} {:.4} {:.4}; {:.4} {:.4} {:.4}]",
            self.m00,
            self.m01,
            self.m02,
            self.m10,
            self.m11,
            self.m12,
            self.m20,
            self.m21,
            self.m22
        )
    }
}
