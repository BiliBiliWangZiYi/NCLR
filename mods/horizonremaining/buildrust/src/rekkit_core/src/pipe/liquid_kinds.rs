//! What each liquid pipe kind does on its own: the rates the pipe classes set on `PipeTransportLiquids`, the
//! wooden and emerald pull from a tank (`PipeLiquidsWood`, `PipeLiquidsEmerald`), the void pipe and the sandstone pipe.

use super::connect::Material;
use super::mj::Power;

/// `PipeTransportLiquids.flowRate` (`flowRate = 10`, which no other constructor changes): mB a side or the centre moves per tick. Gold and emerald set 40
/// (`PipeLiquidsGold`, `PipeLiquidsEmerald`).
pub const fn flow_rate(material: Material) -> u32 {
    match material {
        Material::Gold | Material::Emerald => 40,
        _ => 10,
    }
}

/// `PipeTransportLiquids.travelDelay` (`travelDelay = 12`): slots in the delay line. Gold and emerald set 4.
pub const fn travel_delay(material: Material) -> u32 {
    match material {
        Material::Gold | Material::Emerald => 4,
        _ => 12,
    }
}

/// `PipeLiquidsWood.doWork` and `updateEntity`; `PipeLiquidsEmerald` extends it, so it pulls the same way.
pub const fn pulls(material: Material) -> bool {
    matches!(material, Material::Wood | Material::Emerald)
}

/// `PipeLiquidsVoid.fill` returns the whole amount, so the fluid is destroyed.
pub const fn voids(material: Material) -> bool {
    matches!(material, Material::Void)
}

/// `PipeLiquidsSandstone.fill` takes only from a pipe beside it. The glue keeps that: its only fill into a sandstone
/// pipe is a push from a liquid pipe.
pub const fn pipes_only(material: Material) -> bool {
    matches!(material, Material::Sandstone)
}

/// mB per MJ of the pull (`useEnergy(1.0F, 1.0F, true) * 1000.0F`).
pub const MB_PER_MJ: u32 = 1000;

/// The pull buffer takes more power only while it holds at most this (`liquidToExtract <= 1000`), so it can reach 2000.
pub const PULL_BELOW: u32 = 1000;

/// `PipeLiquidsWood.doWork`: with a tank in front, the buffer takes 1 MJ as 1000 mB while it holds at most 1000 mB.
pub fn charge(material: Material, buffer_mb: u32, power: &mut Power, tank_in_front: bool) -> u32 {
    if !pulls(material) || !tank_in_front || buffer_mb > PULL_BELOW {
        return buffer_mb;
    }
    buffer_mb + (power.spend(1.0, 1.0) as u32) * MB_PER_MJ
}
