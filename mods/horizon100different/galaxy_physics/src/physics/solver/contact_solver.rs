// 摩擦锥截断等判定刻意用"取反比较"：NaN 让比较为 false，取反后即判为越界，
// 不会把 NaN 传播进冲量。clippy 建议的改写会放过 NaN，故在此显式豁免。
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::collections::HashMap;

use crate::physics::collision::ContactPoint;
use crate::physics::core::RigidBody;
use crate::physics::math::Vec3;

use super::solver_config::SolverConfig;
use super::warm_start::WarmStart;

/// 速度域顺序冲量求解器（sequential impulse）。
///
/// 关键约束：
/// 1. 法向冲量只把接触点的相对法向速度推到目标值 ⇒ 穿透由"速度目标"消除，不做位置硬掰；
/// 2. 摩擦在速度域按库仑圆锥截断（|λt| ≤ μλn），不会在撞击瞬间放大成爆炸；
/// 3. 冲量施加在接触点 ⇒ 角速度变化 Δω = I⁻¹(r×J)，滚动/翻倒自然出现。
///
/// 对应 Java `dev.galaxyproline.physics.solver.ContactSolver`。
pub struct ContactSolver {
    config: SolverConfig,
}

impl ContactSolver {
    pub fn new(config: SolverConfig) -> ContactSolver {
        ContactSolver { config }
    }

    pub fn config(&self) -> &SolverConfig {
        &self.config
    }

    /// 每个子步开始时准备接触：有效质量、切向基、目标法向速度。
    pub fn prepare(&self, contacts: &mut [ContactPoint], bodies: &[RigidBody], h: f64) {
        let inv_h = 1.0 / h.max(1.0e-9);
        for c in contacts.iter_mut() {
            c.normal_mass = 1.0
                / effective_mass(c.a, c.ra, c.b, c.rb, c.normal, bodies).max(1.0e-12);

            let reference = if c.normal.y.abs() < 0.9 {
                Vec3::UNIT_Y
            } else {
                Vec3::UNIT_X
            };
            c.tangent_u = c.normal.cross(reference).normalized();
            c.tangent_v = c.normal.cross(c.tangent_u).normalized();
            c.tangent_mass_u = 1.0
                / effective_mass(c.a, c.ra, c.b, c.rb, c.tangent_u, bodies).max(1.0e-12);
            c.tangent_mass_v = 1.0
                / effective_mass(c.a, c.ra, c.b, c.rb, c.tangent_v, bodies).max(1.0e-12);

            let gap = c.separation;
            let mut target = if gap > 0.0 {
                // 分离时不提供任何吸引力；自然的重力负责让刚体落向接触面。
                // 不要用 -gap/h：那会把刚体从查询容差范围外强行拉回接触点。
                0.0
            } else if -gap > self.config.slop {
                self.config.baumgarte * (-gap - self.config.slop) * inv_h
            } else {
                0.0
            };
            target = target.max(-self.config.max_bias_velocity);

            let approach = c.velocity_at_contact(bodies).dot(c.normal);
            if approach < -self.config.restitution_threshold {
                target = target.max(-c.restitution * approach);
            }
            c.target_normal_velocity = target;
            c.normal_impulse = 0.0;
            c.tangent_impulse_u = 0.0;
            c.tangent_impulse_v = 0.0;
        }
    }

    /// 跨 tick 复用上一 tick 的法向冲量；法向改变超过 45°（`dot < 0.707`）时丢弃。
    pub fn warm_start(
        &self,
        contacts: &mut [ContactPoint],
        bodies: &mut [RigidBody],
        cache: &HashMap<u64, WarmStart>,
    ) {
        for c in contacts.iter_mut() {
            let previous = match cache.get(&c.key) {
                Some(previous) => *previous,
                None => continue,
            };
            let dot = previous.normal.dot(c.normal);
            if dot < 0.707 {
                continue;
            }
            let lambda = previous
                .normal_impulse
                .min(self.config.max_warm_start_normal_impulse);
            if !(lambda > 0.0) {
                continue;
            }
            c.normal_impulse = lambda;
            apply(c, c.normal.scale(lambda), bodies);
        }
    }

    /// 把本子步结束时的法向冲量写回缓存，供下一 tick 预热。
    pub fn store(&self, contacts: &[ContactPoint], cache: &mut HashMap<u64, WarmStart>) {
        for c in contacts {
            cache.insert(
                c.key,
                WarmStart {
                    normal_impulse: c.normal_impulse,
                    normal: c.normal,
                },
            );
        }
    }

    pub fn solve_normal(&self, c: &mut ContactPoint, bodies: &mut [RigidBody]) {
        let velocity = c.velocity_at_contact(bodies).dot(c.normal);
        let mut delta = (c.target_normal_velocity - velocity) * c.normal_mass;
        // 粘附（蜂蜜块）：把法向冲量允许为负——接触从"只能推"变成"也能拉"，
        // 从而抵抗分离、把碎块黏在侧壁上。拉力上限 = 粘附速度 adhesion。
        let lower_bound = if c.adhesion > 0.0 {
            -c.adhesion / c.normal_mass
        } else {
            0.0
        };
        let updated = lower_bound.max(c.normal_impulse + delta);
        delta = updated - c.normal_impulse;
        if delta == 0.0 {
            return;
        }
        c.normal_impulse = updated;
        apply(c, c.normal.scale(delta), bodies);
    }

    pub fn solve_friction(&self, c: &mut ContactPoint, bodies: &mut [RigidBody]) {
        let velocity = c.velocity_at_contact(bodies);
        let mut delta_u = -velocity.dot(c.tangent_u) * c.tangent_mass_u;
        let mut delta_v = -velocity.dot(c.tangent_v) * c.tangent_mass_v;
        let mut updated_u = c.tangent_impulse_u + delta_u;
        let mut updated_v = c.tangent_impulse_v + delta_v;

        let max_friction = c.friction * c.normal_impulse.abs();
        let magnitude = updated_u.hypot(updated_v);
        if magnitude > max_friction && magnitude > 1.0e-12 {
            let scale = max_friction / magnitude;
            updated_u *= scale;
            updated_v *= scale;
        }
        delta_u = updated_u - c.tangent_impulse_u;
        delta_v = updated_v - c.tangent_impulse_v;
        c.tangent_impulse_u = updated_u;
        c.tangent_impulse_v = updated_v;
        if delta_u == 0.0 && delta_v == 0.0 {
            return;
        }
        apply(
            c,
            c.tangent_u.scale(delta_u).add(c.tangent_v.scale(delta_v)),
            bodies,
        );
    }
}

fn apply(c: &ContactPoint, impulse: Vec3, bodies: &mut [RigidBody]) {
    bodies[c.a].apply_impulse(impulse, c.ra);
    if let Some(b) = c.b {
        bodies[b].apply_impulse(impulse.negate(), c.rb);
    }
}

fn effective_mass(
    a: usize,
    ra: Vec3,
    b: Option<usize>,
    rb: Vec3,
    axis: Vec3,
    bodies: &[RigidBody],
) -> f64 {
    let body_a = &bodies[a];
    let mut k = body_a.inverse_mass();
    let angular_a = body_a.inverse_inertia_world(ra.cross(axis));
    k += angular_a.cross(ra).dot(axis);
    if let Some(index) = b {
        let body_b = &bodies[index];
        k += body_b.inverse_mass();
        let angular_b = body_b.inverse_inertia_world(rb.cross(axis));
        k += angular_b.cross(rb).dot(axis);
    }
    k
}
