//! World generation: the End's new biomes, the Dawn, and everything built in them.
use mod_api::{BiomeMapper, BiomeMapperType, BlockKey, Registrar};
use std::collections::HashMap;
use std::sync::Arc;

pub mod biomes;
mod cities;
mod dungeons;
mod features;
mod lairs;
mod layouts;
mod relics;
pub mod sculptor;
mod structures;
mod theme;
mod towns;
mod villages;

pub fn register(registrar: &mut dyn Registrar) {
    features::register(registrar);
    structures::register(registrar);
    // Only native mods have biome mappers; the SDK also compiles this one as WebAssembly to check it.
    #[cfg(not(target_family = "wasm"))]
    registrar.register_biome_mapper_type("outer_islands", OuterIslands);
}

/// Every block world generation places, by its short name.
type Palette = Arc<HashMap<&'static str, BlockKey>>;
fn palette(registrar: &mut dyn Registrar) -> Palette {
    let id = |name: &str| if name.contains(':') { name.to_owned() } else { format!("papillon_end:{name}") };
    Arc::new(BLOCKS.iter().map(|&name| (name, registrar.block_key(&id(name)))).collect())
}
/// A layout's block; `every_block_is_known_to_the_palette` checks that they are all listed.
fn key(palette: &Palette, name: &str) -> BlockKey {
    palette.get(name).copied().unwrap_or(palette["minecraft:end_stone"])
}
/// `name[a=b,c=d]` as its name and properties.
fn parse(block: &str) -> (&str, Vec<(&str, &str)>) {
    let Some((name, properties)) = block.split_once('[') else {
        return (block, vec![]);
    };
    (name, properties.trim_end_matches(']').split(',').filter_map(|p| p.split_once('=')).collect())
}

/// Puts our biomes on the End's outer islands, over the game's own placement. The world type
/// `data/papillon_end/worldgen/world_preset/papillon_end.json` names it.
struct OuterIslands;
impl BiomeMapperType for OuterIslands {
    fn decode(&self, _: &str) -> Result<Arc<dyn BiomeMapper>, String> {
        Ok(Arc::new(OuterIslands))
    }
}
impl BiomeMapper for OuterIslands {
    fn additional_biomes(&self) -> Vec<String> {
        biomes::END_BIOMES.map(str::to_owned).to_vec()
    }
    fn map(&self, base: &str, [x, _, z]: [i32; 3], seed: i64) -> Result<Option<u16>, String> {
        Ok(biomes::replaceable(base).then(|| biomes::end_biome(x, z, seed)).flatten().map(|i| i as u16))
    }
}

#[rustfmt::skip]
pub const BLOCKS: [&str; 127] = [
    "amber_block", "amber_bloom", "amber_leaves", "amber_log", "amber_moss",
    "amber_planks", "amber_stone", "aurorite_block", "aurorite_brick_wall", "aurorite_bricks",
    "aurorite_cluster", "aurorite_glass", "aurorite_lamp", "azure_chorus_bloom", "builder_altar",
    "builder_brick_slab", "builder_brick_stairs", "builder_brick_wall", "builder_bricks", "charred_log",
    "chiseled_builder_bricks", "chiseled_end_stone_bricks", "chiseled_purpur", "chorus_bloom", "chorus_fence",
    "chorus_grass", "chorus_log", "chorus_planks", "cracked_builder_bricks", "cracked_purpur_block",
    "crimson_chorus_bloom", "dawn_grass", "dawn_portal", "dawn_soil", "dawnstone",
    "dawnstone_brick_slab", "dawnstone_brick_stairs", "dawnstone_bricks", "ember_ash", "ember_bricks",
    "ember_stone", "end_moss", "end_sand", "end_sandstone", "frosted_end_stone",
    "frozen_star", "golden_chorus_bloom", "large_aurorite_bud", "medium_aurorite_bud", "moonstone",
    "moonstone_bricks", "opal_leaves", "opal_log", "opal_planks", "plum_stone",
    "polished_end_stone", "polished_end_stone_slab", "polished_veiled_obsidian", "polished_violet_basalt", "purpur_lantern", "small_aurorite_bud",
    "smoldering_stone", "smooth_violet_basalt", "solarite_block", "star_ice", "star_snow",
    "stripped_chorus_log", "sunstone", "veiled_obsidian", "violet_basalt", "void_goo",
    "void_mushroom_block", "void_mushroom_stem", "void_slate", "void_soil", "voidite_block",
    "voidite_ore", "weathered_end_stone", "white_chorus_bloom", "minecraft:air", "minecraft:anvil",
    "minecraft:barrel", "minecraft:beehive", "minecraft:blast_furnace", "minecraft:bone_block",
    "minecraft:bookshelf", "minecraft:campfire", "minecraft:cartography_table", "minecraft:chest", "minecraft:chorus_flower",
    "minecraft:composter", "minecraft:cyan_wool", "minecraft:dragon_head", "minecraft:end_rod", "minecraft:end_stone",
    "minecraft:end_stone_brick_wall", "minecraft:end_stone_bricks", "minecraft:grindstone", "minecraft:gravel", "minecraft:sand", "minecraft:clay", "minecraft:honey_block", "minecraft:honeycomb_block",
    "minecraft:ladder", "minecraft:lava", "minecraft:lava_cauldron", "minecraft:lectern", "minecraft:light_blue_wool",
    "minecraft:lodestone", "minecraft:magenta_stained_glass", "minecraft:magenta_wool", "minecraft:obsidian", "minecraft:packed_ice",
    "minecraft:pink_wool", "minecraft:purple_bed", "minecraft:purple_carpet", "minecraft:purple_wool", "minecraft:purpur_block",
    "minecraft:purpur_pillar", "minecraft:purpur_slab", "minecraft:smithing_table", "minecraft:soul_campfire", "minecraft:soul_lantern",
    "minecraft:bedrock", "minecraft:water", "minecraft:water_cauldron", "minecraft:yellow_wool",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_text_splits_into_name_and_properties() {
        assert_eq!(parse("bed[facing=east,part=head]"), ("bed", vec![("facing", "east"), ("part", "head")]));
        assert_eq!(parse("stone"), ("stone", vec![]));
    }
}
