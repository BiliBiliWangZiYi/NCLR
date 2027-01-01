// 参数校验刻意用"取反比较"：NaN 让比较为 false，取反后即判非法；
// 构造参数个数与 Java 构造器一一对应，不做参数打包。
#![allow(clippy::neg_cmp_op_on_partial_ord)]
#![allow(clippy::too_many_arguments)]

use crate::physics::core::{PhysicsError, RigidBody};
use crate::physics::math::{Mat3, Quat, Vec3};

/// 球窝关节：锚点用三维位置约束锁定（球窝），方向用 swing 锥 + twist 区间限制。
///
/// 三条不可违反的纪律：
/// 1. 位置误差只以"速度目标"的形式进入求解（Baumgarte），不直接改位置或四元数；
/// 2. 姿态修正一律走角冲量 ⇒ Δω = I⁻¹L，姿态由角速度积分得到；
/// 3. 有效质量用真实惯性张量，关节两侧质量不等时不会互相甩飞。
///
/// 对应 Java `dev.galaxyproline.physics.joint.BallSocketJoint`。
/// Java 里 parent / child 是刚体引用；Rust 里改成身体索引（`usize`），
/// 求解时通过 `split_at_mut` 同时拿到两个刚体的可变借用。
pub struct BallSocketJoint {
    id: String,
    /// 父刚体在 `PhysicsWorld.bodies` 中的索引。
    parent: usize,
    /// 子刚体在 `PhysicsWorld.bodies` 中的索引。
    child: usize,
    /// 父刚体的节点名（Java 里通过 `parent().id()` 拿到）。
    parent_id: String,
    /// 子刚体的节点名。
    child_id: String,
    parent_anchor: Vec3,
    child_anchor: Vec3,
    twist_axis: Vec3,
    rest_relative: Quat,
    swing_limit: f64,
    twist_min: f64,
    twist_max: f64,
    beta: f64,
    max_bias_velocity: f64,

    anchor_bias: Vec3,
    angular_damping: f64,
}

impl BallSocketJoint {
    /// Java 构造器里 `IllegalArgumentException` 的地方在这里返回 `Err`。
    ///
    /// `bodies` 是关节创建时所属世界的刚体切片（用于计算两个锚点与静止相对姿态）。
    #[allow(clippy::too_many_arguments)]
    pub fn try_new(
        id: &str,
        parent: usize,
        child: usize,
        world_anchor: Vec3,
        twist_axis: Vec3,
        swing_limit: f64,
        twist_min: f64,
        twist_max: f64,
        beta: f64,
        max_bias_velocity: f64,
        bodies: &[RigidBody],
    ) -> Result<BallSocketJoint, PhysicsError> {
        if id.trim().is_empty() {
            return Err(PhysicsError::invalid_argument("joint id is required"));
        }
        if parent == child {
            return Err(PhysicsError::invalid_argument(
                "joint needs two distinct bodies",
            ));
        }
        let parent_body = bodies
            .get(parent)
            .ok_or_else(|| PhysicsError::index_out_of_bounds("bodies", parent))?;
        let child_body = bodies
            .get(child)
            .ok_or_else(|| PhysicsError::index_out_of_bounds("bodies", child))?;
        if !(swing_limit >= 0.0) || twist_min > twist_max {
            return Err(PhysicsError::invalid_argument("invalid joint limits"));
        }
        if !(beta >= 0.0) || !(max_bias_velocity > 0.0) {
            return Err(PhysicsError::invalid_argument("invalid joint stiffness"));
        }
        let axis = twist_axis.normalized();
        if axis.length_squared() < 0.5 {
            return Err(PhysicsError::invalid_argument("twist axis must be non-zero"));
        }
        Ok(BallSocketJoint {
            id: id.to_string(),
            parent,
            child,
            parent_id: parent_body.id().to_string(),
            child_id: child_body.id().to_string(),
            parent_anchor: parent_body
                .orientation()
                .inverse_rotate(world_anchor.sub(parent_body.position())),
            child_anchor: child_body
                .orientation()
                .inverse_rotate(world_anchor.sub(child_body.position())),
            twist_axis: axis,
            rest_relative: parent_body
                .orientation()
                .conjugate()
                .multiply(child_body.orientation())
                .normalized(),
            swing_limit,
            twist_min,
            twist_max,
            beta,
            max_bias_velocity,
            anchor_bias: Vec3::ZERO,
            angular_damping: 0.96,
        })
    }

    /// 把关节指向另一组身体索引（布娃娃挂进世界时：局部索引 → 世界索引）。
    pub fn with_body_indices(&self, parent: usize, child: usize) -> BallSocketJoint {
        BallSocketJoint {
            id: self.id.clone(),
            parent,
            child,
            parent_id: self.parent_id.clone(),
            child_id: self.child_id.clone(),
            parent_anchor: self.parent_anchor,
            child_anchor: self.child_anchor,
            twist_axis: self.twist_axis,
            rest_relative: self.rest_relative,
            swing_limit: self.swing_limit,
            twist_min: self.twist_min,
            twist_max: self.twist_max,
            beta: self.beta,
            max_bias_velocity: self.max_bias_velocity,
            anchor_bias: self.anchor_bias,
            angular_damping: self.angular_damping,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// 父刚体索引。
    pub fn parent(&self) -> usize {
        self.parent
    }

    /// 子刚体索引。
    pub fn child(&self) -> usize {
        self.child
    }

    /// 父刚体的节点名。
    pub fn parent_id(&self) -> &str {
        &self.parent_id
    }

    /// 子刚体的节点名。
    pub fn child_id(&self) -> &str {
        &self.child_id
    }

    pub fn swing_limit(&self) -> f64 {
        self.swing_limit
    }

    pub fn twist_min(&self) -> f64 {
        self.twist_min
    }

    pub fn twist_max(&self) -> f64 {
        self.twist_max
    }

    /// 关节内的相对角速度阻尼（每子步系数）。缺了这个，肢体会像无摩擦摆一样永久自转。
    pub fn set_angular_damping(&mut self, per_substep_factor: f64) -> Result<(), PhysicsError> {
        if !(per_substep_factor > 0.0 && per_substep_factor <= 1.0) {
            return Err(PhysicsError::invalid_argument(
                "damping factor must be in (0, 1]",
            ));
        }
        self.angular_damping = per_substep_factor;
        Ok(())
    }

    pub fn angular_damping(&self) -> f64 {
        self.angular_damping
    }

    /// 两个锚点的世界距离，供判据使用。
    pub fn anchor_error(&self, bodies: &[RigidBody]) -> f64 {
        let parent = &bodies[self.parent];
        let child = &bodies[self.child];
        child
            .world_point(self.child_anchor)
            .sub(parent.world_point(self.parent_anchor))
            .length()
    }

    /// 相对静止姿态的 swing 偏离角（弧度），超过 `swing_limit` 即为越界。
    pub fn swing_angle(&self, bodies: &[RigidBody]) -> f64 {
        self.deviation(bodies).swing_angle
    }

    /// 相对静止姿态的 twist 角（弧度，符号约定见 `twist_min` / `twist_max`）。
    pub fn twist_angle(&self, bodies: &[RigidBody]) -> f64 {
        self.deviation(bodies).twist_angle
    }

    /// 每子步准备：相对角阻尼 + 锚点位置误差的速度目标（Baumgarte）。
    pub fn pre_step(&mut self, bodies: &mut [RigidBody], dt: f64) {
        self.damp_relative_rotation(bodies);

        let inv_dt = 1.0 / dt.max(1.0e-9);
        let parent = &bodies[self.parent];
        let child = &bodies[self.child];
        let error = child
            .world_point(self.child_anchor)
            .sub(parent.world_point(self.parent_anchor));
        let length = error.length();
        if length < 1.0e-12 {
            self.anchor_bias = Vec3::ZERO;
            return;
        }
        let clamped_distance = length.min(self.max_bias_velocity / inv_dt);
        self.anchor_bias = error.scale(clamped_distance / length * self.beta * inv_dt);
    }

    /// 一次迭代：球窝位置约束 + swing 锥 + twist 区间。
    pub fn solve_velocity(&mut self, bodies: &mut [RigidBody], dt: f64) {
        self.solve_anchor(bodies);
        self.solve_swing(bodies, dt);
        self.solve_twist(bodies, dt);
    }

    fn damp_relative_rotation(&mut self, bodies: &mut [RigidBody]) {
        if self.angular_damping >= 1.0 {
            return;
        }
        let (parent, child) = split_two_mut(bodies, self.parent, self.child);
        let relative = child.angular_velocity().sub(parent.angular_velocity());
        if relative.length_squared() < 1.0e-12 {
            return;
        }
        child.set_angular_velocity(parent.angular_velocity().add(relative.scale(self.angular_damping)));
    }

    fn solve_anchor(&mut self, bodies: &mut [RigidBody]) {
        let (parent, child) = split_two_mut(bodies, self.parent, self.child);
        let world_parent = parent.world_point(self.parent_anchor);
        let world_child = child.world_point(self.child_anchor);
        let r_parent = world_parent.sub(parent.position());
        let r_child = world_child.sub(child.position());
        let relative = child
            .linear_velocity()
            .add(child.angular_velocity().cross(r_child))
            .sub(
                parent
                    .linear_velocity()
                    .add(parent.angular_velocity().cross(r_parent)),
            );
        let effective = anchor_effective_mass(parent, child, r_parent, r_child);
        let impulse = effective.solve(relative.add(self.anchor_bias)).negate();
        child.apply_impulse(impulse, r_child);
        parent.apply_impulse(impulse.negate(), r_parent);
    }

    fn solve_swing(&mut self, bodies: &mut [RigidBody], dt: f64) {
        let deviation = self.deviation(bodies);
        let excess = deviation.swing_angle - self.swing_limit - LIMIT_TOLERANCE;
        if excess <= 0.0 {
            return;
        }
        let target = (-MAX_ANGULAR_BIAS).max(-self.beta * excess / dt.max(1.0e-9));
        self.apply_angular_limit(bodies, deviation.frame.rotate(deviation.swing_axis), target);
    }

    fn solve_twist(&mut self, bodies: &mut [RigidBody], dt: f64) {
        let deviation = self.deviation(bodies);
        let world_axis = deviation.frame.rotate(self.twist_axis);
        let over_upper = deviation.twist_angle - self.twist_max - LIMIT_TOLERANCE;
        let over_lower = self.twist_min - deviation.twist_angle - LIMIT_TOLERANCE;
        if over_upper > 0.0 {
            let target = (-MAX_ANGULAR_BIAS).max(-self.beta * over_upper / dt.max(1.0e-9));
            self.apply_angular_limit(bodies, world_axis, target);
        } else if over_lower > 0.0 {
            let target = (-MAX_ANGULAR_BIAS).max(-self.beta * over_lower / dt.max(1.0e-9));
            self.apply_angular_limit(bodies, world_axis.negate(), target);
        }
    }

    /// 把"相对角速度沿 axis 的分量"投影到 target 以下（target 恒为负 ⇒ 只减不增）。
    /// 施加 +L 于 child、−L 于 parent，ΔωRel = (Ic⁻¹ + Ip⁻¹)L。
    fn apply_angular_limit(&mut self, bodies: &mut [RigidBody], axis: Vec3, target: f64) {
        let (parent, child) = split_two_mut(bodies, self.parent, self.child);
        let relative = child.angular_velocity().sub(parent.angular_velocity());
        let current = relative.dot(axis);
        let k = parent
            .inverse_inertia_matrix_world()
            .add(child.inverse_inertia_matrix_world());
        let effective = axis.dot(k.multiply_vec(axis));
        if effective < 1.0e-12 {
            return;
        }
        let impulse = axis.scale((target - current) / effective);
        child.apply_angular_impulse(impulse);
        parent.apply_angular_impulse(impulse.negate());
    }

    /// dq = qExpected⁻¹ · qNow（qExpected = qParent · restRelative），再分解为 swing + twist。
    fn deviation(&self, bodies: &[RigidBody]) -> Deviation {
        let parent = &bodies[self.parent];
        let child = &bodies[self.child];
        let frame = parent.orientation().multiply(self.rest_relative).normalized();
        let mut dq = frame.conjugate().multiply(child.orientation()).normalized();
        if dq.w < 0.0 {
            dq = Quat::new(-dq.x, -dq.y, -dq.z, -dq.w);
        }

        let projected = dq.x * self.twist_axis.x
            + dq.y * self.twist_axis.y
            + dq.z * self.twist_axis.z;
        let twist_angle = 2.0 * projected.atan2(dq.w);
        let twist = Quat::new(
            self.twist_axis.x * projected,
            self.twist_axis.y * projected,
            self.twist_axis.z * projected,
            dq.w,
        )
        .normalized();
        let mut swing = dq.multiply(twist.conjugate()).normalized();
        if swing.w < 0.0 {
            swing = Quat::new(-swing.x, -swing.y, -swing.z, -swing.w);
        }
        let swing_vector = Vec3::new(swing.x, swing.y, swing.z);
        let swing_angle = 2.0 * swing_vector.length().atan2(swing.w.max(0.0));
        let swing_axis = if swing_vector.length_squared() < 1.0e-18 {
            Vec3::UNIT_Z
        } else {
            swing_vector.normalized()
        };
        Deviation {
            frame,
            swing_angle,
            swing_axis,
            twist_angle,
        }
    }
}

/// 限位死区（rad）。避免边界抖动和能量注入。
const LIMIT_TOLERANCE: f64 = 0.03;
/// 恢复速度上限（rad/s）。
const MAX_ANGULAR_BIAS: f64 = 1.0;

struct Deviation {
    frame: Quat,
    swing_angle: f64,
    swing_axis: Vec3,
    twist_angle: f64,
}

fn anchor_effective_mass(
    parent: &RigidBody,
    child: &RigidBody,
    r_parent: Vec3,
    r_child: Vec3,
) -> Mat3 {
    let inv_mass_sum = parent.inverse_mass() + child.inverse_mass();
    Mat3::diagonal(inv_mass_sum, inv_mass_sum, inv_mass_sum)
        .add(Mat3::rotational_term(
            parent.inverse_inertia_matrix_world(),
            r_parent,
        ))
        .add(Mat3::rotational_term(
            child.inverse_inertia_matrix_world(),
            r_child,
        ))
}

/// 同时拿到两个不同下标刚体的可变借用（Rust 借用规则下的 `split_at_mut` 方案）。
fn split_two_mut<T>(slice: &mut [T], first: usize, second: usize) -> (&mut T, &mut T) {
    debug_assert_ne!(first, second);
    if first < second {
        let (left, right) = slice.split_at_mut(second);
        (&mut left[first], &mut right[0])
    } else {
        let (left, right) = slice.split_at_mut(first);
        (&mut right[0], &mut left[second])
    }
}
