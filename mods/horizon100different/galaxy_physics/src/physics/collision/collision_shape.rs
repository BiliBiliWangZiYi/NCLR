use crate::physics::math::Vec3;

use super::sphere_sample::SphereSample;

/// 刚体碰撞形状统一表示为"一组带半径的球采样点"。
///
/// 好处：胶囊与方块、方块与方块、刚体与地形全部走同一套窄相逻辑，
/// 且多点采样天然给出支撑面和接触力矩（历史缺陷 ③：单点接触会绕一角悬空）。
///
/// 对应 Java `dev.galaxyproline.physics.collision.CollisionShape`。
pub trait CollisionShape {
    /// 采样点顺序必须稳定：预热冲量缓存依赖样本索引。
    fn samples(&self) -> &[SphereSample];

    /// 局部包围盒半尺寸，用于粗筛。
    fn local_bounds(&self) -> Vec3;

    fn bounding_radius(&self) -> f64;

    /// 近似实体体积，浮力要用它算排开液体量。
    ///
    /// 默认实现用包围球体积作为保守近似（对应 Java 里"自定义形状没有体积接口"的分支），
    /// `CapsuleShape` / `BoxShape` 覆写为解析体积。
    fn volume(&self) -> f64 {
        let radius = self.bounding_radius();
        4.0 / 3.0 * std::f64::consts::PI * radius * radius * radius
    }
}
