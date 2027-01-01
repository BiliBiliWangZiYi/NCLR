// 参数校验刻意写成 `!(x >= 0.0)` 这类"取反比较"：NaN 让比较为 false，取反后即被判非法，
// 这样 NaN 不会悄悄混进求解器。clippy 建议的改写会放过 NaN，故在此显式豁免。
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::physics::core::PhysicsError;

/// 表面材质。物理库不认识"粘液块"或"蜂蜜块"，只认识这三个数。
///
/// * `friction`：库仑摩擦系数（0 = 冰，1 = 高摩擦）
/// * `restitution`：恢复系数（0 = 完全不弹，1 = 完全弹性）
/// * `adhesion`：粘附强度，接触时的法向吸引速度上限（m/s）。蜂蜜块靠这个把碎块"粘"在侧壁上
///
/// 对应 Java `dev.galaxyproline.physics.collision.SurfaceMaterial`（record）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceMaterial {
    pub friction: f64,
    pub restitution: f64,
    pub adhesion: f64,
}

impl SurfaceMaterial {
    pub const DEFAULT: SurfaceMaterial = SurfaceMaterial {
        friction: 0.6,
        restitution: 0.0,
        adhesion: 0.0,
    };
    /// 草/土/石：普通摩擦，不弹不粘。
    pub const GROUND: SurfaceMaterial = SurfaceMaterial {
        friction: 0.7,
        restitution: 0.0,
        adhesion: 0.0,
    };
    /// 冰：几乎无摩擦。
    pub const ICE: SurfaceMaterial = SurfaceMaterial {
        friction: 0.02,
        restitution: 0.0,
        adhesion: 0.0,
    };
    /// 粘液块：高摩擦 + 明显回弹。
    pub const SLIME: SurfaceMaterial = SurfaceMaterial {
        friction: 0.9,
        restitution: 0.75,
        adhesion: 0.0,
    };
    /// 蜂蜜块：极低摩擦 + 粘附（贴在侧壁不滑落、不弹开）。粘附强度保守，避免陷入方块过深。
    pub const HONEY: SurfaceMaterial = SurfaceMaterial {
        friction: 0.1,
        restitution: 0.0,
        adhesion: 0.35,
    };
    /// 床/干草：高阻尼，几乎吸收全部冲量。
    pub const SOFT: SurfaceMaterial = SurfaceMaterial {
        friction: 0.9,
        restitution: 0.0,
        adhesion: 0.0,
    };

    pub fn try_new(
        friction: f64,
        restitution: f64,
        adhesion: f64,
    ) -> Result<SurfaceMaterial, PhysicsError> {
        if !(friction >= 0.0) || !friction.is_finite() {
            return Err(PhysicsError::invalid_argument(
                "friction must be finite and >= 0",
            ));
        }
        if !(0.0..=1.0).contains(&restitution) {
            return Err(PhysicsError::invalid_argument("restitution must be in [0, 1]"));
        }
        if !(adhesion >= 0.0) || !adhesion.is_finite() {
            return Err(PhysicsError::invalid_argument(
                "adhesion must be finite and >= 0",
            ));
        }
        Ok(SurfaceMaterial {
            friction,
            restitution,
            adhesion,
        })
    }
}
