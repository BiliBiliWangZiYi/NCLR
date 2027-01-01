// 参数校验刻意用"取反比较"：NaN 让比较为 false，取反后即判非法，
// 不会把 NaN 混进求解器。clippy 建议的改写会放过 NaN，故在此显式豁免。
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::physics::core::PhysicsError;

/// 求解器参数。默认值即 TGS 风格：每 tick 8 子步、每子步 8 次迭代、Baumgarte 0.2。
///
/// 对应 Java `dev.galaxyproline.physics.solver.SolverConfig`（record）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolverConfig {
    pub substeps: i32,
    pub iterations: i32,
    pub baumgarte: f64,
    pub slop: f64,
    pub max_bias_velocity: f64,
    pub restitution_threshold: f64,
    pub linear_damping: f64,
    pub angular_damping: f64,
    pub max_warm_start_normal_impulse: f64,
    pub max_linear_velocity: f64,
    pub max_angular_velocity: f64,
}

impl SolverConfig {
    /// Java record 紧凑构造器里的 `IllegalArgumentException` 在这里返回 `Err`。
    #[allow(clippy::too_many_arguments)]
    pub fn try_new(
        substeps: i32,
        iterations: i32,
        baumgarte: f64,
        slop: f64,
        max_bias_velocity: f64,
        restitution_threshold: f64,
        linear_damping: f64,
        angular_damping: f64,
        max_warm_start_normal_impulse: f64,
        max_linear_velocity: f64,
        max_angular_velocity: f64,
    ) -> Result<SolverConfig, PhysicsError> {
        if substeps < 1 || iterations < 1 {
            return Err(PhysicsError::invalid_argument(
                "substeps and iterations must be positive",
            ));
        }
        if !(0.0..=1.0).contains(&baumgarte) {
            return Err(PhysicsError::invalid_argument("baumgarte must be in [0, 1]"));
        }
        if !(slop >= 0.0) || !(max_bias_velocity >= 0.0) {
            return Err(PhysicsError::invalid_argument("invalid slop settings"));
        }
        if !(max_linear_velocity > 0.0) || !(max_angular_velocity > 0.0) {
            return Err(PhysicsError::invalid_argument("invalid velocity limits"));
        }
        Ok(SolverConfig {
            substeps,
            iterations,
            baumgarte,
            slop,
            max_bias_velocity,
            restitution_threshold,
            linear_damping,
            angular_damping,
            max_warm_start_normal_impulse,
            max_linear_velocity,
            max_angular_velocity,
        })
    }

    pub fn defaults() -> SolverConfig {
        SolverConfig {
            substeps: 8,
            iterations: 8,
            baumgarte: 0.2,
            slop: 0.005,
            max_bias_velocity: 3.0,
            restitution_threshold: 1.0,
            linear_damping: 0.98,
            angular_damping: 0.95,
            max_warm_start_normal_impulse: 200.0,
            max_linear_velocity: 40.0,
            max_angular_velocity: 25.0,
        }
    }

    pub fn low_latency() -> SolverConfig {
        SolverConfig {
            substeps: 4,
            iterations: 4,
            ..SolverConfig::defaults()
        }
    }
}
