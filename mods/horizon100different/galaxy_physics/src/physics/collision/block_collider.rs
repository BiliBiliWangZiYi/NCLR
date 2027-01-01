use super::aabb::Aabb;
use super::surface_material::SurfaceMaterial;

/// 一个实心碰撞几何（方块形状摊平后的 AABB）及其表面材质。
///
/// 对应 Java `dev.galaxyproline.physics.collision.BlockCollider`（record）。
/// Java 的字段名是 `box`，Rust 里 `box` 是保留字，改用 `bounds`。
#[derive(Clone, Debug, PartialEq)]
pub struct BlockCollider {
    pub bounds: Aabb,
    pub material: SurfaceMaterial,
}

impl BlockCollider {
    pub fn new(bounds: Aabb) -> BlockCollider {
        BlockCollider {
            bounds,
            material: SurfaceMaterial::DEFAULT,
        }
    }

    pub fn with_material(bounds: Aabb, material: SurfaceMaterial) -> BlockCollider {
        BlockCollider { bounds, material }
    }

    /// Java 里的 `box()` 访问器。
    pub fn bounds(&self) -> Aabb {
        self.bounds
    }

    pub fn material(&self) -> SurfaceMaterial {
        self.material
    }
}
