//! Pure-Rust 3D multiblock structure definitions and rotation-aware pattern validation.
//!
//! Zero Horizon types — unit-tested directly in `tests/logic`.

/// Facing orientation (0 = North, 1 = East, 2 = South, 3 = West).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    pub const HORIZONTAL: [Facing; 4] = [Facing::North, Facing::East, Facing::South, Facing::West];

    /// Rotate a local `(x, y, z)` offset (authored facing North) to world offset.
    pub const fn rotate(self, local: [i32; 3]) -> [i32; 3] {
        match self {
            Facing::North => local,
            Facing::East => [-local[2], local[1], local[0]],
            Facing::South => [-local[0], local[1], -local[2]],
            Facing::West => [local[2], local[1], -local[0]],
        }
    }
}

/// IE multiblock identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MultiblockKind {
    CokeOven,
    BlastFurnace,
    AdvancedBlastFurnace,
    AlloySmelter,
    MetalPress,
    Crusher,
    DieselGenerator,
    Excavator,
    ArcFurnace,
    Refinery,
    Squeezer,
    Fermenter,
    Mixer,
    BottlingMachine,
    Sawmill,
    Silo,
    Tank,
}

impl MultiblockKind {
    pub const ALL: [Self; 17] = [
        Self::CokeOven,
        Self::BlastFurnace,
        Self::AdvancedBlastFurnace,
        Self::AlloySmelter,
        Self::MetalPress,
        Self::Crusher,
        Self::DieselGenerator,
        Self::Excavator,
        Self::ArcFurnace,
        Self::Refinery,
        Self::Squeezer,
        Self::Fermenter,
        Self::Mixer,
        Self::BottlingMachine,
        Self::Sawmill,
        Self::Silo,
        Self::Tank,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::CokeOven => "immersiveengineering:coke_oven",
            Self::BlastFurnace => "immersiveengineering:blast_furnace",
            Self::AdvancedBlastFurnace => "immersiveengineering:advanced_blast_furnace",
            Self::AlloySmelter => "immersiveengineering:alloy_smelter",
            Self::MetalPress => "immersiveengineering:metal_press",
            Self::Crusher => "immersiveengineering:crusher",
            Self::DieselGenerator => "immersiveengineering:diesel_generator",
            Self::Excavator => "immersiveengineering:excavator",
            Self::ArcFurnace => "immersiveengineering:arc_furnace",
            Self::Refinery => "immersiveengineering:refinery",
            Self::Squeezer => "immersiveengineering:squeezer",
            Self::Fermenter => "immersiveengineering:fermenter",
            Self::Mixer => "immersiveengineering:mixer",
            Self::BottlingMachine => "immersiveengineering:bottling_machine",
            Self::Sawmill => "immersiveengineering:sawmill",
            Self::Silo => "immersiveengineering:silo",
            Self::Tank => "immersiveengineering:tank",
        }
    }

    /// Bounding box dimensions `[width, height, depth]`.
    pub const fn size(self) -> [i32; 3] {
        match self {
            Self::CokeOven => [3, 3, 3],
            Self::BlastFurnace => [3, 3, 3],
            Self::AdvancedBlastFurnace => [3, 4, 3],
            Self::AlloySmelter => [2, 2, 2],
            Self::MetalPress => [3, 3, 1],
            Self::Crusher => [3, 3, 5],
            Self::DieselGenerator => [3, 3, 5],
            Self::Excavator => [3, 3, 6],
            Self::ArcFurnace => [5, 5, 5],
            Self::Refinery => [3, 3, 5],
            Self::Squeezer => [3, 3, 3],
            Self::Fermenter => [3, 3, 3],
            Self::Mixer => [3, 3, 3],
            Self::BottlingMachine => [3, 2, 2],
            Self::Sawmill => [3, 3, 5],
            Self::Silo => [3, 7, 3],
            Self::Tank => [3, 5, 3],
        }
    }

    /// Trigger block expected when struck with an Engineer's Hammer.
    pub const fn trigger_block(self) -> &'static str {
        match self {
            Self::CokeOven => "immersiveengineering:cokebrick",
            Self::BlastFurnace => "immersiveengineering:blastbrick",
            Self::AdvancedBlastFurnace => "immersiveengineering:blastbrick_reinforced",
            Self::AlloySmelter => "immersiveengineering:alloybrick",
            Self::MetalPress => "minecraft:piston",
            Self::Crusher => "immersiveengineering:light_engineering",
            Self::DieselGenerator => "immersiveengineering:heavy_engineering",
            Self::Excavator => "immersiveengineering:heavy_engineering",
            Self::ArcFurnace => "minecraft:cauldron",
            Self::Refinery => "immersiveengineering:heavy_engineering",
            Self::Squeezer => "minecraft:piston",
            Self::Fermenter => "minecraft:cauldron",
            Self::Mixer => "immersiveengineering:sheetmetal_iron",
            Self::BottlingMachine => "immersiveengineering:conveyor_basic",
            Self::Sawmill => "immersiveengineering:light_engineering",
            Self::Silo | Self::Tank => "immersiveengineering:sheetmetal_iron",
        }
    }

    /// Display label for chat feedback.
    pub const fn label(self) -> &'static str {
        match self {
            Self::CokeOven => "Coke Oven",
            Self::BlastFurnace => "Crude Blast Furnace",
            Self::AdvancedBlastFurnace => "Improved Blast Furnace",
            Self::AlloySmelter => "Alloy Kiln",
            Self::MetalPress => "Metal Press",
            Self::Crusher => "Crusher",
            Self::DieselGenerator => "Diesel Generator",
            Self::Excavator => "Excavator",
            Self::ArcFurnace => "Arc Furnace",
            Self::Refinery => "Refinery",
            Self::Squeezer => "Industrial Squeezer",
            Self::Fermenter => "Industrial Fermenter",
            Self::Mixer => "Mixer",
            Self::BottlingMachine => "Bottling Machine",
            Self::Sawmill => "Sawmill",
            Self::Silo => "Item Silo",
            Self::Tank => "Fluid Tank",
        }
    }
}

/// A matched multiblock formation result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormedMultiblock {
    pub kind: MultiblockKind,
    /// Center/controller block position.
    pub origin: [i32; 3],
    pub facing: Facing,
    /// Every world coordinate that belongs to the structure.
    pub blocks: Vec<[i32; 3]>,
}

/// Check a solid cube of `block_id` centered on `origin` (for 3x3x3 Coke Oven / Blast Furnace).
fn check_solid_3x3x3<F>(origin: [i32; 3], expected: &str, mut get_block: F) -> Option<Vec<[i32; 3]>>
where
    F: FnMut([i32; 3]) -> String,
{
    let mut blocks = Vec::with_capacity(27);
    for dy in -1..=1 {
        for dx in -1..=1 {
            for dz in -1..=1 {
                let p = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                if get_block(p) != expected {
                    return None;
                }
                blocks.push(p);
            }
        }
    }
    Some(blocks)
}

/// Check a 2x2x2 cube of `alloybrick` containing `clicked` as any corner.
fn check_alloy_kiln<F>(clicked: [i32; 3], mut get_block: F) -> Option<FormedMultiblock>
where
    F: FnMut([i32; 3]) -> String,
{
    for ox in -1..=0 {
        for oy in -1..=0 {
            for oz in -1..=0 {
                let base = [clicked[0] + ox, clicked[1] + oy, clicked[2] + oz];
                let mut ok = true;
                let mut blocks = Vec::with_capacity(8);
                'outer: for dy in 0..=1 {
                    for dx in 0..=1 {
                        for dz in 0..=1 {
                            let p = [base[0] + dx, base[1] + dy, base[2] + dz];
                            if get_block(p) != "immersiveengineering:alloybrick" {
                                ok = false;
                                break 'outer;
                            }
                            blocks.push(p);
                        }
                    }
                }
                if ok {
                    return Some(FormedMultiblock {
                        kind: MultiblockKind::AlloySmelter,
                        origin: base,
                        facing: Facing::North,
                        blocks,
                    });
                }
            }
        }
    }
    None
}

/// Attempt to form an IE multiblock when the player hits `clicked` with an Engineer's Hammer.
///
/// Supports clicking the center face of any 3x3x3 Coke Oven, Crude Blast Furnace,
/// Improved Blast Furnace (with `minecraft:hopper` on top center), or any corner of an Alloy Kiln.
pub fn try_form_multiblock<F>(clicked: [i32; 3], mut get_block: F) -> Option<FormedMultiblock>
where
    F: FnMut([i32; 3]) -> String,
{
    let hit = get_block(clicked);
    match hit.as_str() {
        "immersiveengineering:cokebrick" => {
            for facing in Facing::HORIZONTAL {
                let inward = facing.rotate([0, 0, 1]);
                let origin = [
                    clicked[0] + inward[0],
                    clicked[1] + inward[1],
                    clicked[2] + inward[2],
                ];
                if let Some(blocks) = check_solid_3x3x3(origin, "immersiveengineering:cokebrick", &mut get_block) {
                    return Some(FormedMultiblock {
                        kind: MultiblockKind::CokeOven,
                        origin,
                        facing,
                        blocks,
                    });
                }
            }
            None
        }
        "immersiveengineering:blastbrick" => {
            for facing in Facing::HORIZONTAL {
                let inward = facing.rotate([0, 0, 1]);
                let origin = [
                    clicked[0] + inward[0],
                    clicked[1] + inward[1],
                    clicked[2] + inward[2],
                ];
                if let Some(blocks) = check_solid_3x3x3(origin, "immersiveengineering:blastbrick", &mut get_block) {
                    return Some(FormedMultiblock {
                        kind: MultiblockKind::BlastFurnace,
                        origin,
                        facing,
                        blocks,
                    });
                }
            }
            None
        }
        "immersiveengineering:blastbrick_reinforced" => {
            for facing in Facing::HORIZONTAL {
                let inward = facing.rotate([0, 0, 1]);
                let origin = [
                    clicked[0] + inward[0],
                    clicked[1] + inward[1],
                    clicked[2] + inward[2],
                ];
                if let Some(mut blocks) =
                    check_solid_3x3x3(origin, "immersiveengineering:blastbrick_reinforced", &mut get_block)
                {
                    let hopper_pos = [origin[0], origin[1] + 2, origin[2]];
                    if get_block(hopper_pos) == "minecraft:hopper" {
                        blocks.push(hopper_pos);
                        return Some(FormedMultiblock {
                            kind: MultiblockKind::AdvancedBlastFurnace,
                            origin,
                            facing,
                            blocks,
                        });
                    }
                }
            }
            None
        }
        "immersiveengineering:alloybrick" => check_alloy_kiln(clicked, get_block),
        _ => None,
    }
}
