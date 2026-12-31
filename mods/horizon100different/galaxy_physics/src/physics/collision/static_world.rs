use crate::physics::math::Vec3;

use super::aabb::Aabb;
use super::block_collider::BlockCollider;
use super::collision_world::CollisionWorld;
use super::fluid_material::FluidMaterial;
use super::fluid_volume::FluidVolume;
use super::surface_material::SurfaceMaterial;

/// 世界静态几何：可选的水平地面 + 单位方块 + 可选流体。
/// 接入 Minecraft 时由 voxel shape 适配器实现同一查询。
///
/// 对应 Java `dev.galaxyproline.physics.collision.StaticWorld`。
pub struct StaticWorld {
    /// 保持插入顺序；查询时再按 Java `HashMap` 的遍历顺序输出（见下方说明）。
    blocks: Vec<(u64, BlockCollider)>,
    fluids: Vec<FluidVolume>,
    floor_y: Option<f64>,
}

impl StaticWorld {
    pub fn new() -> StaticWorld {
        StaticWorld {
            blocks: Vec::new(),
            fluids: Vec::new(),
            floor_y: None,
        }
    }

    pub fn with_floor(mut self, y: f64) -> StaticWorld {
        self.floor_y = Some(y);
        self
    }

    pub fn without_floor(mut self) -> StaticWorld {
        self.floor_y = None;
        self
    }

    pub fn add_block(&mut self, x: i32, y: i32, z: i32, material: SurfaceMaterial) -> &mut Self {
        let box_ = Aabb::new(
            Vec3::new(x as f64, y as f64, z as f64),
            Vec3::new(x as f64 + 1.0, y as f64 + 1.0, z as f64 + 1.0),
        );
        let key = StaticWorld::key(x, y, z);
        let collider = BlockCollider::with_material(box_, material);
        match self.blocks.iter_mut().find(|(k, _)| *k == key) {
            // Java `HashMap.put` 覆盖已有 key 时保留原来的节点位置。
            Some(slot) => slot.1 = collider,
            None => self.blocks.push((key, collider)),
        }
        self
    }

    pub fn add_block_default(&mut self, x: i32, y: i32, z: i32) -> &mut Self {
        self.add_block(x, y, z, SurfaceMaterial::DEFAULT)
    }

    /// 加一块流体（以方块为单位，可只占下半格）。
    pub fn add_fluid(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        height: f64,
        material: FluidMaterial,
    ) -> &mut Self {
        self.fluids.push(FluidVolume::new(
            Aabb::new(
                Vec3::new(x as f64, y as f64, z as f64),
                Vec3::new(x as f64 + 1.0, y as f64 + height, z as f64 + 1.0),
            ),
            material,
        ));
        self
    }

    pub fn floor_y(&self) -> Option<f64> {
        self.floor_y
    }

    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    fn key(x: i32, y: i32, z: i32) -> u64 {
        let x = (x & 0x1FFFFF) as u64;
        let y = (y & 0x1FFFFF) as u64;
        let z = (z & 0x1FFFFF) as u64;
        (x << 42) | (y << 21) | z
    }
}

impl Default for StaticWorld {
    fn default() -> Self {
        StaticWorld::new()
    }
}

impl CollisionWorld for StaticWorld {
    fn floor_y(&self) -> Option<f64> {
        self.floor_y
    }

    /// 返回顺序与 Java 版一致。
    ///
    /// Java 用 `HashMap<Long, BlockCollider>` 保存方块，遍历顺序取决于桶下标；
    /// 而顺序冲量求解器对**接触顺序敏感**（先施加的接触会改变后施加接触看到的速度），
    /// 所以这里显式复刻 Java `HashMap` 的桶顺序，避免移植后数值漂移。
    fn colliders_near(&self, query: Aabb) -> Vec<BlockCollider> {
        let capacity = java_hash_map_capacity(self.blocks.len());
        let mut ordered: Vec<(usize, usize, BlockCollider)> = Vec::new();
        for (order, (key, block)) in self.blocks.iter().enumerate() {
            if block.bounds.overlaps(&query) {
                ordered.push((java_hash_bucket(*key, capacity), order, block.clone()));
            }
        }
        ordered.sort_by_key(|(bucket, order, _)| (*bucket, *order));
        ordered.into_iter().map(|(_, _, block)| block).collect()
    }

    fn fluids_near(&self, query: Aabb) -> Vec<FluidVolume> {
        self.fluids
            .iter()
            .filter(|fluid| fluid.bounds.overlaps(&query))
            .copied()
            .collect()
    }
}

/// Java `HashMap` 在放入 `size` 个元素后的表容量（默认 16，负载因子 0.75）。
fn java_hash_map_capacity(size: usize) -> usize {
    let mut capacity = 16usize;
    while size > capacity * 3 / 4 {
        capacity *= 2;
    }
    capacity
}

/// Java `HashMap.hash(Long)` → `h ^ (h >>> 16)` 后的桶下标。
fn java_hash_bucket(key: u64, capacity: usize) -> usize {
    let h = (key ^ (key >> 32)) as u32;
    let spread = h ^ (h >> 16);
    (spread as usize) & (capacity - 1)
}
