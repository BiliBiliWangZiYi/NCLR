//! 把 Horizon 的世界方块盒与流体接进物理内核的碰撞接口。
//!
//! 物理内核的 `CollisionWorld` 接口是"给定包围盒，返回与之重叠的实心几何"，
//! 与 Minecraft 的方块网格无关；Horizon 侧用 `level_collision_boxes` 提供世界空间的
//! 方块碰撞盒，直接喂进去即可。
//!
//! 流体另算一份：物理内核用浸没比例算浮力（`FluidSolver`），所以每个流体方块
//! 要给出自己的**液面高度**，而不是整格。
//!
//! 物理内核的接口是 `&self`，没法在推进过程中现问世界；所以每 tick 先把这一 tick
//! 用到的方块盒与流体抓一次，放进一份共享快照，物理内核在子步里读它。
//! 这与 Java 侧 `MinecraftCollisionWorld.beginTick` 清缓存的做法等价。
//!
//! ## ⚠️ 哪些方块算"在查询范围内"——判定口径必须照搬 Fabric
//!
//! Fabric 主模组的 `MinecraftCollisionWorld.collidersNear` **不是**拿方块盒去和查询盒
//! 比重叠，而是先按**方块位置**枚举：
//!
//! ```text
//! minX = floor(query.min.x - 0.5) … maxX = floor(query.max.x + 0.5)（y、z 同理）
//! ```
//!
//! 也就是查询盒**向外扩 0.5 格**后的整格范围。这一步很关键：刚体贴着地面时，
//! 查询盒的下沿正好压在方块顶面上，只按"盒子是否重叠查询盒"来挑会漏掉一整圈
//! 贴着刚体的方块 ⇒ 接触凭空少一大截 ⇒ 布娃娃站不住塌下去 ⇒ 躯干半埋进地里 ⇒
//! 穿透修正把它弹起来 ⇒ 反复蹦跳。
//!
//! 所以这里给每个盒子**记住它所在方块的位置**，窄相按 Java 的口径挑方块。

use std::sync::{Arc, Mutex};

use crate::physics::collision::{
    Aabb, BlockCollider, CollisionWorld, FluidMaterial, FluidVolume, SurfaceMaterial,
};

/// 一个放在某个方块位置上的碰撞盒。
#[derive(Clone, Debug)]
pub struct PlacedCollider {
    /// 盒子所在方块的位置（整格坐标）。
    pub position: [i32; 3],
    /// 碰撞盒本体（世界坐标）。
    pub collider: BlockCollider,
}

/// 一个放在某个方块位置上的流体体积。
#[derive(Clone, Debug)]
pub struct PlacedFluid {
    /// 流体所在方块的位置（整格坐标）。
    pub position: [i32; 3],
    /// 流体体积本体（世界坐标）。
    pub volume: FluidVolume,
}

/// 每 tick 刷新一次的碰撞快照。
#[derive(Clone, Debug, Default)]
pub struct CollisionSnapshot {
    /// 本 tick 涉及的所有方块碰撞盒（世界坐标 + 所在方块位置）。
    pub colliders: Vec<PlacedCollider>,
    /// 本 tick 涉及的所有流体体积（世界坐标 + 所在方块位置）。
    pub fluids: Vec<PlacedFluid>,
}

/// 物理内核看到的"静态世界"。
pub struct HorizonCollisionWorld {
    snapshot: Arc<Mutex<CollisionSnapshot>>,
}

impl HorizonCollisionWorld {
    /// 用一份共享快照造出静态世界。
    pub fn new(snapshot: Arc<Mutex<CollisionSnapshot>>) -> HorizonCollisionWorld {
        HorizonCollisionWorld { snapshot }
    }
}

/// Java `MinecraftCollisionWorld.positionsIn` 的下限：`floor(query.min - 0.5)`。
fn floor_minus_half(value: f64) -> i32 {
    (value - 0.5).floor() as i32
}

/// Java `MinecraftCollisionWorld.positionsIn` 的上限：`floor(query.max + 0.5)`。
fn floor_plus_half(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}

/// 这个方块位置算不算在查询范围内（Java `positionsIn` 的口径）。
pub fn position_in_range(position: [i32; 3], query: &Aabb) -> bool {
    let min = [
        floor_minus_half(query.min.x),
        floor_minus_half(query.min.y),
        floor_minus_half(query.min.z),
    ];
    let max = [
        floor_plus_half(query.max.x),
        floor_plus_half(query.max.y),
        floor_plus_half(query.max.z),
    ];
    position[0] >= min[0]
        && position[0] <= max[0]
        && position[1] >= min[1]
        && position[1] <= max[1]
        && position[2] >= min[2]
        && position[2] <= max[2]
}

impl CollisionWorld for HorizonCollisionWorld {
    /// Horizon 的世界里没有"无限平面"：地面是实打实的方块，所以没有地板高度。
    fn floor_y(&self) -> Option<f64> {
        None
    }

    /// 与查询盒范围内的方块。
    ///
    /// 判定口径照搬 Java `MinecraftCollisionWorld.positionsIn`：按**方块位置**
    /// 在查询盒外扩 0.5 格后的整格范围里挑（见本文件开头的说明）。
    ///
    /// 实现必须只返回真正重叠的几何，不得返回空盒——快照里本来就没有空盒。
    fn colliders_near(&self, query: Aabb) -> Vec<BlockCollider> {
        let Ok(snapshot) = self.snapshot.lock() else {
            return Vec::new();
        };
        snapshot
            .colliders
            .iter()
            .filter(|placed| position_in_range(placed.position, &query))
            .map(|placed| placed.collider.clone())
            .collect()
    }

    /// 与查询盒范围内的流体（水/岩浆）。
    fn fluids_near(&self, query: Aabb) -> Vec<FluidVolume> {
        let Ok(snapshot) = self.snapshot.lock() else {
            return Vec::new();
        };
        snapshot
            .fluids
            .iter()
            .filter(|placed| position_in_range(placed.position, &query))
            .map(|placed| placed.volume)
            .collect()
    }
}

/// 按方块名挑表面材质。
///
/// 物理库不认识"冰"或"粘液块"，只认识三个数，所以这里把方块名翻译成
/// [`SurfaceMaterial`]。`name` 是 `block_state_string` 给的完整形式，
/// 例如 `minecraft:ice`、`minecraft:slime_block[facing=north]`。
pub fn material_of(name: &str) -> SurfaceMaterial {
    let block = name.split('[').next().unwrap_or(name);
    let block = block.strip_prefix("minecraft:").unwrap_or(block);
    match block {
        "ice" | "packed_ice" | "blue_ice" | "frosted_ice" => SurfaceMaterial::ICE,
        "slime_block" => SurfaceMaterial::SLIME,
        "honey_block" => SurfaceMaterial::HONEY,
        "soul_sand" | "soul_soil" | "hay_block" | "white_bed" | "red_bed" | "blue_bed"
        | "green_bed" | "black_bed" | "scaffolding" => SurfaceMaterial::SOFT,
        _ => SurfaceMaterial::DEFAULT,
    }
}

/// 按流体名挑流体材质。
///
/// 水略大于 1 ⇒ 浸没时净加速度向上（碎块会浮起来）；岩浆更稠、上浮更猛。
pub fn fluid_material_of(name: &str) -> FluidMaterial {
    let block = name.strip_prefix("minecraft:").unwrap_or(name);
    match block {
        "lava" | "flowing_lava" => FluidMaterial::LAVA,
        _ => FluidMaterial::WATER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::math::Vec3;

    /// 查询盒下沿正好压在方块顶面时，方块**必须**算在里面。
    ///
    /// 这正是"布娃娃正好贴地"那一档：只按盒子重叠挑就会漏掉它。
    #[test]
    fn a_block_touching_the_query_box_is_still_in_range() {
        // 方块在 y=-1（占 -1..0），查询盒是刚体贴地时的样子：下沿正好 0。
        let query = Aabb::new(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.75, 0.75, 0.75),
        );
        assert!(position_in_range([0, -1, 0], &query));
        // 再低一格就超出了。
        assert!(!position_in_range([0, -2, 0], &query));
    }

    /// 查询盒外面 0.4 格的方块也算（Java 的 ±0.5 扩展）。
    #[test]
    fn a_block_just_outside_the_query_box_is_still_in_range() {
        let query = Aabb::new(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.75, 0.75, 0.75),
        );
        // x=1 的方块占 1..2，离查询盒 0.25 —— 算在里面。
        assert!(position_in_range([1, -1, 0], &query));
        // x=2 的方块占 2..3，离查询盒 1.25 —— 不算。
        assert!(!position_in_range([2, -1, 0], &query));
    }

    /// 地面方块在刚体正下方时必须被选中（这就是"贴地"那一档）。
    #[test]
    fn the_ground_block_under_a_resting_body_is_selected() {
        let query = Aabb::new(
            Vec3::new(7.75, -60.0, 7.75),
            Vec3::new(8.5, -59.25, 8.5),
        );
        assert!(position_in_range([8, -61, 8], &query));
    }
}
