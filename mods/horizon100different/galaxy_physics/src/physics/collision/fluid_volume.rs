use super::aabb::Aabb;
use super::fluid_material::FluidMaterial;

/// 一块流体体积（水/岩浆/将来的其它液体）。
///
/// 对应 Java `dev.galaxyproline.physics.collision.FluidVolume`（record）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FluidVolume {
    pub bounds: Aabb,
    pub material: FluidMaterial,
}

impl FluidVolume {
    pub fn new(bounds: Aabb, material: FluidMaterial) -> FluidVolume {
        FluidVolume { bounds, material }
    }

    /// Java 里的 `box()` 访问器。
    pub fn bounds(&self) -> Aabb {
        self.bounds
    }

    pub fn material(&self) -> FluidMaterial {
        self.material
    }
}
