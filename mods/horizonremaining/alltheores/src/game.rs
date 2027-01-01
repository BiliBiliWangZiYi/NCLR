//! Thin helpers bridging AllTheOres pure rules and Horizon 26.4.1 host traits.

use crate::rules;
use mod_api::*;

/// Tooltip colors packed as `0xAARRGGBB`.
pub const TOOLTIP_GRAY: u32 = 0xFFAA_AAAA;
pub const TOOLTIP_GOLD: u32 = 0xFFFF_AA00;

/// Fluid sprite paths supplied via the external jar layer (`assets/alltheores`).
pub const MOLTEN_STILL_SPRITE: &str = "alltheores:block/fluid/molten_metal";
pub const MOLTEN_FLOWING_SPRITE: &str = "alltheores:block/fluid/molten_metal_flow";

/// Directions checked for adjacent water/lava next to a molten metal block.
pub const FLUID_NEIGHBOR_OFFSETS: [[i32; 3]; 5] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 0, 1],
    [0, 0, -1],
    [0, 1, 0],
];

/// Convert a `rules::BlockDeclSpec` into a Horizon load-time `Block` declaration.
pub fn build_block_decl(spec: &rules::BlockDeclSpec) -> Block {
    let mut b = Block::new(&spec.id, spec.template);
    b.properties.hardness = Some(spec.hardness);
    b.properties.explosion_resistance = Some(spec.resistance);
    b.properties.requires_tool = Some(spec.requires_tool);
    b.properties.sounds = Some(spec.sound_block.to_string());
    b
}

/// Convert a `rules::OreHammerSpec` into a Horizon load-time `Item` declaration.
///
/// Mirrors `OreHammer(Item.Properties.durability(max_damage).setNoRepair())`.
pub fn build_hammer_decl(spec: &rules::OreHammerSpec) -> Item {
    let mut item = Item::new(spec.id, "minecraft:stick");
    item.max_stack_size = Some(1);
    item.components = vec![
        (
            "minecraft:max_damage".to_string(),
            Some(Tag::Int(spec.max_damage as i32)),
        ),
        ("minecraft:repairable".to_string(), None),
    ];
    item
}

/// Convert a material item ID into a Horizon load-time `Item` declaration.
pub fn build_material_item_decl(id: &str) -> Item {
    Item::new(id, "minecraft:iron_ingot")
}

/// Build all 121 solid block declarations (85 ores + 36 storage/raw blocks).
pub fn collect_blocks() -> Vec<Block> {
    rules::all_solid_blocks()
        .iter()
        .map(build_block_decl)
        .collect()
}

/// Build all 214 non-block item declarations (5 ore hammers + 209 material items).
pub fn collect_items() -> Vec<Item> {
    let mut out = Vec::with_capacity(rules::ORE_HAMMERS.len() + 209);
    for hammer in &rules::ORE_HAMMERS {
        out.push(build_hammer_decl(hammer));
    }
    for id in rules::all_material_item_ids() {
        out.push(build_material_item_decl(&id));
    }
    out
}

/// Build all 23 molten fluid client model declarations.
pub fn collect_fluid_models() -> Vec<FluidModel> {
    rules::all_molten_fluids()
        .into_iter()
        .map(|fluid| {
            let mut model = FluidModel::default();
            model.fluid = fluid.block_id;
            model.still = Some(MOLTEN_STILL_SPRITE.to_string());
            model.flowing = Some(MOLTEN_FLOWING_SPRITE.to_string());
            model.overlay = Some(MOLTEN_FLOWING_SPRITE.to_string());
            model
        })
        .collect()
}

/// Check whether `pos` in `level` has an adjacent water or lava fluid state.
pub fn find_adjacent_liquid(
    level: &dyn LevelHost,
    pos: [i32; 3],
    water_keys: &[FluidKey],
    lava_keys: &[FluidKey],
) -> Option<rules::AdjacentLiquid> {
    for [dx, dy, dz] in FLUID_NEIGHBOR_OFFSETS {
        let neighbor = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        let Some(fs) = level.fluid_state(neighbor) else {
            continue;
        };
        if fs.is_empty() {
            continue;
        }
        if water_keys.contains(&fs.fluid) {
            return Some(rules::AdjacentLiquid::Water);
        }
        if lava_keys.contains(&fs.fluid) {
            return Some(rules::AdjacentLiquid::Lava);
        }
    }
    None
}
