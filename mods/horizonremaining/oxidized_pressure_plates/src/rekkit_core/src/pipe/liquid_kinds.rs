use super::connect::Material;
use super::mj::Power;

pub const fn flow_rate(material: Material) -> u32 {
    match material {
        Material::Gold | Material::Emerald => 40,
        _ => 10,
    }
}

pub const fn travel_delay(material: Material) -> u32 {
    match material {
        Material::Gold | Material::Emerald => 4,
        _ => 12,
    }
}

pub const fn pulls(material: Material) -> bool {
    matches!(material, Material::Wood | Material::Emerald)
}

pub const fn voids(material: Material) -> bool {
    matches!(material, Material::Void)
}

pub const fn pipes_only(material: Material) -> bool {
    matches!(material, Material::Sandstone)
}

pub const MB_PER_MJ: u32 = 1000;

pub const PULL_BELOW: u32 = 1000;

pub fn charge(material: Material, buffer_mb: u32, power: &mut Power, tank_in_front: bool) -> u32 {
    if !pulls(material) || !tank_in_front || buffer_mb > PULL_BELOW {
        return buffer_mb;
    }
    buffer_mb + (power.spend(1.0, 1.0) as u32) * MB_PER_MJ
}
