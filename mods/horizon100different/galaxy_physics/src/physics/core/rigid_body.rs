// 参数校验刻意用"取反比较"：NaN 让比较为 false，取反后即判非法，
// 不会把 NaN 混进求解器；构造参数个数与 Java 构造器一一对应。
#![allow(clippy::neg_cmp_op_on_partial_ord)]
#![allow(clippy::too_many_arguments)]

use crate::physics::collision::CollisionShape;
use crate::physics::math::{Mat3, Quat, Vec3};

use super::error::PhysicsError;

/// 一个可积分的刚体状态：位置 + 四元数 + 线速度 + 角速度 + 惯性张量 + 碰撞形状。
///
/// 姿态永远由角速度积分得到（[`RigidBody::integrate_transform`]），
/// 不存在"直接写四元数"或"从四元数差回写角速度"的路径（历史缺陷 ⑤）。
///
/// 对应 Java `dev.galaxyproline.physics.core.RigidBody`。
pub struct RigidBody {
    id: String,
    mass: f64,
    inverse_mass: f64,
    inverse_inertia_local: Mat3,
    shape: Box<dyn CollisionShape>,
    friction: f64,
    restitution: f64,

    position: Vec3,
    orientation: Quat,
    linear_velocity: Vec3,
    angular_velocity: Vec3,
    asleep: bool,
}

impl RigidBody {
    /// Java 构造器里 `IllegalArgumentException` 的地方在这里返回 `Err`。
    pub fn try_new(
        id: &str,
        mass: f64,
        inertia_diagonal: Vec3,
        friction: f64,
        restitution: f64,
        position: Vec3,
        orientation: Quat,
        shape: Box<dyn CollisionShape>,
    ) -> Result<RigidBody, PhysicsError> {
        if id.trim().is_empty() {
            return Err(PhysicsError::invalid_argument("id is required"));
        }
        if !(mass > 0.0) || !mass.is_finite() {
            return Err(PhysicsError::invalid_argument(
                "mass must be finite and positive",
            ));
        }
        if !(inertia_diagonal.x > 0.0 && inertia_diagonal.y > 0.0 && inertia_diagonal.z > 0.0) {
            return Err(PhysicsError::invalid_argument("inertia must be positive"));
        }
        if !(friction >= 0.0) || !(0.0..=1.0).contains(&restitution) {
            return Err(PhysicsError::invalid_argument("invalid material"));
        }
        Ok(RigidBody {
            id: id.to_string(),
            mass,
            inverse_mass: 1.0 / mass,
            inverse_inertia_local: Mat3::diagonal(
                1.0 / inertia_diagonal.x,
                1.0 / inertia_diagonal.y,
                1.0 / inertia_diagonal.z,
            ),
            shape,
            friction,
            restitution,
            position,
            orientation: orientation.normalized(),
            linear_velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            asleep: false,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn mass(&self) -> f64 {
        self.mass
    }

    pub fn inverse_mass(&self) -> f64 {
        self.inverse_mass
    }

    pub fn shape(&self) -> &dyn CollisionShape {
        self.shape.as_ref()
    }

    pub fn friction(&self) -> f64 {
        self.friction
    }

    pub fn restitution(&self) -> f64 {
        self.restitution
    }

    /// 用于浮力：碰撞形状的近似实体体积。
    ///
    /// Java 里靠 `instanceof CapsuleShape / BoxShape` 分派；Rust 里由
    /// `CollisionShape::volume` 的默认实现（包围球体积，保守近似）与两个具体形状的
    /// 覆写来表达，语义一致。
    pub fn volume(&self) -> f64 {
        self.shape.volume()
    }

    pub fn position(&self) -> Vec3 {
        self.position
    }

    pub fn orientation(&self) -> Quat {
        self.orientation
    }

    pub fn linear_velocity(&self) -> Vec3 {
        self.linear_velocity
    }

    pub fn angular_velocity(&self) -> Vec3 {
        self.angular_velocity
    }

    pub fn is_asleep(&self) -> bool {
        self.asleep
    }

    pub fn set_position(&mut self, value: Vec3) {
        self.position = value;
    }

    pub fn set_orientation(&mut self, value: Quat) {
        self.orientation = value.normalized();
    }

    pub fn set_linear_velocity(&mut self, value: Vec3) {
        self.linear_velocity = value;
        if value.length_squared() > 0.0 {
            self.asleep = false;
        }
    }

    pub fn set_angular_velocity(&mut self, value: Vec3) {
        self.angular_velocity = value;
        if value.length_squared() > 0.0 {
            self.asleep = false;
        }
    }

    pub fn wake(&mut self) {
        self.asleep = false;
    }

    pub fn sleep(&mut self) {
        self.asleep = true;
        self.linear_velocity = Vec3::ZERO;
        self.angular_velocity = Vec3::ZERO;
    }

    pub fn world_point(&self, local_point: Vec3) -> Vec3 {
        self.position.add(self.orientation.rotate(local_point))
    }

    pub fn world_vector(&self, local_vector: Vec3) -> Vec3 {
        self.orientation.rotate(local_vector)
    }

    pub fn inverse_inertia_matrix_world(&self) -> Mat3 {
        let rotation = self.orientation.to_mat3();
        rotation
            .multiply(self.inverse_inertia_local)
            .multiply(rotation.transpose())
    }

    pub fn inverse_inertia_world(&self, torque: Vec3) -> Vec3 {
        self.inverse_inertia_matrix_world().multiply_vec(torque)
    }

    /// 冲量施加在接触点 ⇒ Δω = I⁻¹(r×J)，滚动/翻倒自然出现（历史缺陷 ① 的修复）。
    pub fn apply_impulse(&mut self, impulse: Vec3, relative_point: Vec3) {
        self.linear_velocity = self.linear_velocity.add_scaled(impulse, self.inverse_mass);
        self.angular_velocity = self
            .angular_velocity
            .add(self.inverse_inertia_world(relative_point.cross(impulse)));
    }

    pub fn apply_angular_impulse(&mut self, impulse: Vec3) {
        self.angular_velocity = self.angular_velocity.add(self.inverse_inertia_world(impulse));
    }

    pub fn integrate_velocity(&mut self, acceleration: Vec3, dt: f64) {
        self.linear_velocity = self.linear_velocity.add_scaled(acceleration, dt);
    }

    pub fn integrate_transform(&mut self, dt: f64) {
        self.position = self.position.add_scaled(self.linear_velocity, dt);
        self.orientation = self.orientation.integrate(self.angular_velocity, dt);
    }

    pub fn integrate(&mut self, acceleration: Vec3, dt: f64) {
        self.integrate_velocity(acceleration, dt);
        self.integrate_transform(dt);
    }

    pub fn damp(&mut self, linear_factor: f64, angular_factor: f64) {
        self.linear_velocity = self.linear_velocity.scale(linear_factor);
        self.angular_velocity = self.angular_velocity.scale(angular_factor);
    }
}

impl std::fmt::Debug for RigidBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RigidBody")
            .field("id", &self.id)
            .field("pos", &self.position)
            .field("vel", &self.linear_velocity)
            .field("angVel", &self.angular_velocity)
            .finish()
    }
}

impl std::fmt::Display for RigidBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}{{pos={}, vel={}, angVel={}}}",
            self.id, self.position, self.linear_velocity, self.angular_velocity
        )
    }
}
