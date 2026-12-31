// 浸没比例用"取反比较"求：NaN 让比较为 false，取反后即被判为 0 浸没，
// 不会把 NaN 传播进速度。clippy 建议的改写会放过 NaN，故在此显式豁免。
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::physics::core::RigidBody;
use crate::physics::math::Vec3;

use super::aabb::Aabb;
use super::collision_world::CollisionWorld;

/// 流体力：浮力（按排开体积）+ 阻力（随浸没比例变化）。
///
/// 浮力按"刚体包围盒与流体盒的重叠体积占比"估算浸没比例——比逐样本球积分稳定得多，
/// 也不会因为胶囊采样球互相重叠而虚高。密度 1.0 表示完全浸没时恰好抵消重力。
///
/// 对应 Java `dev.galaxyproline.physics.collision.FluidSolver`。
pub struct FluidSolver;

impl FluidSolver {
    /// 对 `indices` 里的刚体施加浮力与阻力。
    pub fn apply(
        bodies: &mut [RigidBody],
        indices: &[usize],
        world: &dyn CollisionWorld,
        gravity: Vec3,
        dt: f64,
    ) {
        for &index in indices {
            let body = match bodies.get_mut(index) {
                Some(body) => body,
                None => continue,
            };
            let half = body.shape().local_bounds();
            let body_box = Aabb::around(body.position(), half);
            let fluids = world.fluids_near(body_box);
            if fluids.is_empty() {
                continue;
            }

            let box_volume = body_box.volume();
            if !(box_volume > 1.0e-12) {
                continue;
            }

            let mut displaced = 0.0;
            let mut density_volume = 0.0;
            let mut drag_volume = 0.0;
            for fluid in &fluids {
                let overlap = body_box
                    .intersection_volume(&fluid.bounds)
                    .min(box_volume - displaced);
                if overlap <= 0.0 {
                    continue;
                }
                displaced += overlap;
                density_volume += overlap * fluid.material.density;
                drag_volume += overlap * fluid.material.drag;
            }
            if displaced <= 0.0 {
                continue;
            }

            let fraction = (displaced / box_volume).min(1.0);
            let density = density_volume / displaced;
            let drag = drag_volume / displaced;

            // 浮力 = -gravity × 密度 × 浸没比例：完全浸没且密度 1 时净重力为 0。
            let buoyancy = gravity.negate().scale(density * fraction);
            body.set_linear_velocity(body.linear_velocity().add_scaled(buoyancy, dt));

            let linear_damp = (-drag * fraction * dt).exp();
            let angular_damp = (-drag * fraction * 0.25 * dt).exp();
            body.set_linear_velocity(body.linear_velocity().scale(linear_damp));
            body.set_angular_velocity(body.angular_velocity().scale(angular_damp));
        }
    }
}
