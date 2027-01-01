use super::aabb::Aabb;
use super::block_collider::BlockCollider;
use super::fluid_volume::FluidVolume;

/// 静态碰撞世界。物理库不假设方块网格，只要求"给定包围盒，返回与之重叠的实心几何与流体"。
/// Minecraft 侧用 voxel shape / fluid state 实现，测试侧用 [`super::static_world::StaticWorld`]。
///
/// 对应 Java `dev.galaxyproline.physics.collision.CollisionWorld`（interface）。
pub trait CollisionWorld {
    /// 可选的无限水平地面高度；`None` 表示没有地面。
    fn floor_y(&self) -> Option<f64>;

    /// 与查询盒重叠的实心几何（含材质）。实现必须只返回真正重叠的几何，不得返回空盒。
    fn colliders_near(&self, query: Aabb) -> Vec<BlockCollider>;

    /// 与查询盒重叠的流体体积。默认没有流体。
    fn fluids_near(&self, _query: Aabb) -> Vec<FluidVolume> {
        Vec::new()
    }
}
