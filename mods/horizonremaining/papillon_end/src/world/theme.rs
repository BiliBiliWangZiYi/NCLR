//! A structure's palette comes from the biome it stands in.
use super::sculptor::B;

#[derive(Debug, PartialEq)]
pub struct Theme {
    pub wall: B,
    pub pillar: B,
    pub roof: B,
    pub trim: B,
    pub floor: B,
    pub ground: B,
    pub light: B,
    pub accent: B,
    /// Solid rock under a structure, so its edges never hang in the air.
    pub rock: B,
}
pub const GLASS: B = "aurorite_glass";

const fn theme([wall, pillar, roof, trim, floor, ground, light, accent, rock]: [B; 9]) -> Theme {
    Theme { wall, pillar, roof, trim, floor, ground, light, accent, rock }
}
/// The themes of the seven End biomes in `biomes::END_BIOMES` order, then the Dawn's, then any other's.
pub static THEMES: [Theme; 9] = [
    theme([
        "chorus_planks",
        "stripped_chorus_log",
        "minecraft:purpur_block",
        "chiseled_purpur",
        "polished_end_stone",
        "end_moss",
        "purpur_lantern",
        "chorus_bloom",
        "plum_stone",
    ]),
    theme([
        "moonstone_bricks",
        "aurorite_bricks",
        "aurorite_bricks",
        "moonstone",
        "polished_end_stone",
        "frosted_end_stone",
        "aurorite_lamp",
        "aurorite_block",
        "moonstone",
    ]),
    theme([
        "builder_bricks",
        "void_mushroom_stem",
        "void_slate",
        "polished_veiled_obsidian",
        "polished_veiled_obsidian",
        "void_soil",
        "void_mushroom_block",
        "void_mushroom_block",
        "void_slate",
    ]),
    theme([
        "end_sandstone",
        "violet_basalt",
        "smooth_violet_basalt",
        "chiseled_builder_bricks",
        "polished_veiled_obsidian",
        "end_sand",
        "purpur_lantern",
        "veiled_obsidian",
        "end_sandstone",
    ]),
    theme(["moonstone_bricks", "star_ice", "star_snow", "star_ice", "moonstone", "star_snow", "frozen_star", "frozen_star", "star_ice"]),
    theme([
        "amber_planks",
        "amber_log",
        "amber_stone",
        "amber_block",
        "amber_stone",
        "amber_moss",
        "amber_block",
        "amber_block",
        "amber_stone",
    ]),
    theme([
        "ember_bricks",
        "charred_log",
        "ember_stone",
        "smoldering_stone",
        "ember_stone",
        "ember_ash",
        "smoldering_stone",
        "smoldering_stone",
        "ember_stone",
    ]),
    theme([
        "dawnstone_bricks",
        "opal_log",
        "sunstone",
        "opal_planks",
        "dawnstone_bricks",
        "dawn_grass",
        "solarite_block",
        "opal_leaves[persistent=true]",
        "dawnstone",
    ]),
    theme([
        "polished_end_stone",
        "minecraft:purpur_pillar",
        "minecraft:purpur_block",
        "chiseled_end_stone_bricks",
        "minecraft:end_stone_bricks",
        "weathered_end_stone",
        "purpur_lantern",
        "chorus_bloom",
        "weathered_end_stone",
    ]),
];
