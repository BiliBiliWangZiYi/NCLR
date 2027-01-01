// 参数校验刻意写成 `!(x >= 0.0)` 这类"取反比较"：NaN 让比较为 false，取反后即被判非法，
// 这样 NaN 不会悄悄混进求解器。clippy 建议的改写会放过 NaN，故在此显式豁免。
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::physics::core::PhysicsError;

/// 流体材质。
///
/// * `density`：相对刚体的密度倍率：**1.0 = 完全浸没时恰好抵消重力**，>1 会上浮，<1 会继续下沉
/// * `drag`：每秒的线性阻尼系数（指数衰减），越大越"稠"
///
/// 对应 Java `dev.galaxyproline.physics.collision.FluidMaterial`（record）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FluidMaterial {
    pub density: f64,
    pub drag: f64,
}

impl FluidMaterial {
    /// 水：略大于 1 ⇒ 碎块会缓慢浮上来（和 Minecraft 里物品上浮的观感一致）。
    pub const WATER: FluidMaterial = FluidMaterial {
        density: 1.15,
        drag: 3.5,
    };
    /// 岩浆：更稠、更"重"，上浮更明显但移动更迟钝。
    pub const LAVA: FluidMaterial = FluidMaterial {
        density: 1.8,
        drag: 7.0,
    };

    pub fn try_new(density: f64, drag: f64) -> Result<FluidMaterial, PhysicsError> {
        if !(density >= 0.0) || !density.is_finite() {
            return Err(PhysicsError::invalid_argument(
                "density must be finite and >= 0",
            ));
        }
        if !(drag >= 0.0) || !drag.is_finite() {
            return Err(PhysicsError::invalid_argument("drag must be finite and >= 0"));
        }
        Ok(FluidMaterial { density, drag })
    }
}
