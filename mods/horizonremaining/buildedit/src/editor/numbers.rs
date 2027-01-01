//! Block numbers from before Minecraft 1.13, for the block search: a line for each number, its
//! variants in order; `*wool` stands for all sixteen colours.
const COLORS: &str = "white orange magenta light_blue yellow lime pink gray light_gray cyan purple blue brown green red black";
const OLD: &str = "\
air\n\
stone granite polished_granite diorite polished_diorite andesite polished_andesite\n\
grass_block\n\
dirt coarse_dirt podzol\n\
cobblestone\n\
oak_planks spruce_planks birch_planks jungle_planks acacia_planks dark_oak_planks\n\
oak_sapling spruce_sapling birch_sapling jungle_sapling acacia_sapling dark_oak_sapling\n\
bedrock\n\
water\n\
water\n\
lava\n\
lava\n\
sand red_sand\n\
gravel\n\
gold_ore\n\
iron_ore\n\
coal_ore\n\
oak_log spruce_log birch_log jungle_log\n\
oak_leaves spruce_leaves birch_leaves jungle_leaves\n\
sponge wet_sponge\n\
glass\n\
lapis_ore\n\
lapis_block\n\
dispenser\n\
sandstone chiseled_sandstone cut_sandstone\n\
note_block\n\
red_bed\n\
powered_rail\n\
detector_rail\n\
sticky_piston\n\
cobweb\n\
dead_bush short_grass fern\n\
dead_bush\n\
piston\n\
piston_head\n\
*wool\n\
\n\
dandelion\n\
poppy blue_orchid allium azure_bluet red_tulip orange_tulip white_tulip pink_tulip oxeye_daisy\n\
brown_mushroom\n\
red_mushroom\n\
gold_block\n\
iron_block\n\
smooth_stone\n\
smooth_stone_slab sandstone_slab petrified_oak_slab cobblestone_slab brick_slab stone_brick_slab nether_brick_slab quartz_slab\n\
bricks\n\
tnt\n\
bookshelf\n\
mossy_cobblestone\n\
obsidian\n\
torch\n\
fire\n\
spawner\n\
oak_stairs\n\
chest\n\
redstone_wire\n\
diamond_ore\n\
diamond_block\n\
crafting_table\n\
wheat\n\
farmland\n\
furnace\n\
furnace\n\
oak_sign\n\
oak_door\n\
ladder\n\
rail\n\
cobblestone_stairs\n\
oak_wall_sign\n\
lever\n\
stone_pressure_plate\n\
iron_door\n\
oak_pressure_plate\n\
redstone_ore\n\
redstone_ore\n\
redstone_torch\n\
redstone_torch\n\
stone_button\n\
snow\n\
ice\n\
snow_block\n\
cactus\n\
clay\n\
sugar_cane\n\
jukebox\n\
oak_fence\n\
carved_pumpkin\n\
netherrack\n\
soul_sand\n\
glowstone\n\
nether_portal\n\
jack_o_lantern\n\
cake\n\
repeater\n\
repeater\n\
*stained_glass\n\
oak_trapdoor\n\
infested_stone infested_cobblestone infested_stone_bricks infested_mossy_stone_bricks infested_cracked_stone_bricks infested_chiseled_stone_bricks\n\
stone_bricks mossy_stone_bricks cracked_stone_bricks chiseled_stone_bricks\n\
brown_mushroom_block\n\
red_mushroom_block\n\
iron_bars\n\
glass_pane\n\
melon\n\
pumpkin_stem\n\
melon_stem\n\
vine\n\
oak_fence_gate\n\
brick_stairs\n\
stone_brick_stairs\n\
mycelium\n\
lily_pad\n\
nether_bricks\n\
nether_brick_fence\n\
nether_brick_stairs\n\
nether_wart\n\
enchanting_table\n\
brewing_stand\n\
cauldron\n\
end_portal\n\
end_portal_frame\n\
end_stone\n\
dragon_egg\n\
redstone_lamp\n\
redstone_lamp\n\
oak_planks spruce_planks birch_planks jungle_planks acacia_planks dark_oak_planks\n\
oak_slab spruce_slab birch_slab jungle_slab acacia_slab dark_oak_slab\n\
cocoa\n\
sandstone_stairs\n\
emerald_ore\n\
ender_chest\n\
tripwire_hook\n\
tripwire\n\
emerald_block\n\
spruce_stairs\n\
birch_stairs\n\
jungle_stairs\n\
command_block\n\
beacon\n\
cobblestone_wall mossy_cobblestone_wall\n\
flower_pot\n\
carrots\n\
potatoes\n\
oak_button\n\
skeleton_skull\n\
anvil chipped_anvil damaged_anvil\n\
trapped_chest\n\
light_weighted_pressure_plate\n\
heavy_weighted_pressure_plate\n\
comparator\n\
comparator\n\
daylight_detector\n\
redstone_block\n\
nether_quartz_ore\n\
hopper\n\
quartz_block chiseled_quartz_block quartz_pillar\n\
quartz_stairs\n\
activator_rail\n\
dropper\n\
*terracotta\n\
*stained_glass_pane\n\
acacia_leaves dark_oak_leaves\n\
acacia_log dark_oak_log\n\
acacia_stairs\n\
dark_oak_stairs\n\
slime_block\n\
barrier\n\
iron_trapdoor\n\
prismarine prismarine_bricks dark_prismarine\n\
sea_lantern\n\
hay_block\n\
*carpet\n\
terracotta\n\
coal_block\n\
packed_ice\n\
sunflower lilac tall_grass large_fern rose_bush peony\n\
white_banner\n\
white_wall_banner\n\
daylight_detector\n\
red_sandstone chiseled_red_sandstone cut_red_sandstone\n\
red_sandstone_stairs\n\
red_sandstone\n\
red_sandstone_slab\n\
spruce_fence_gate\n\
birch_fence_gate\n\
jungle_fence_gate\n\
dark_oak_fence_gate\n\
acacia_fence_gate\n\
spruce_fence\n\
birch_fence\n\
jungle_fence\n\
dark_oak_fence\n\
acacia_fence\n\
spruce_door\n\
birch_door\n\
jungle_door\n\
acacia_door\n\
dark_oak_door\n\
end_rod\n\
chorus_plant\n\
chorus_flower\n\
purpur_block\n\
purpur_pillar\n\
purpur_stairs\n\
purpur_slab\n\
purpur_slab\n\
end_stone_bricks\n\
beetroots\n\
dirt_path\n\
end_gateway\n\
repeating_command_block\n\
chain_command_block\n\
frosted_ice\n\
magma_block\n\
nether_wart_block\n\
red_nether_bricks\n\
bone_block\n\
structure_void\n\
observer\n\
white_shulker_box\n\
orange_shulker_box\n\
magenta_shulker_box\n\
light_blue_shulker_box\n\
yellow_shulker_box\n\
lime_shulker_box\n\
pink_shulker_box\n\
gray_shulker_box\n\
light_gray_shulker_box\n\
cyan_shulker_box\n\
purple_shulker_box\n\
blue_shulker_box\n\
brown_shulker_box\n\
green_shulker_box\n\
red_shulker_box\n\
black_shulker_box\n\
white_glazed_terracotta\n\
orange_glazed_terracotta\n\
magenta_glazed_terracotta\n\
light_blue_glazed_terracotta\n\
yellow_glazed_terracotta\n\
lime_glazed_terracotta\n\
pink_glazed_terracotta\n\
gray_glazed_terracotta\n\
light_gray_glazed_terracotta\n\
cyan_glazed_terracotta\n\
purple_glazed_terracotta\n\
blue_glazed_terracotta\n\
brown_glazed_terracotta\n\
green_glazed_terracotta\n\
red_glazed_terracotta\n\
black_glazed_terracotta\n\
*concrete\n\
*concrete_powder\n\
\n\
\n\
structure_block";

/// The block of `35` or `35:14`.
pub fn block(text: &str) -> Option<&'static str> {
    static WOOL: std::sync::OnceLock<Vec<Vec<String>>> = std::sync::OnceLock::new();
    let (id, n) = text.split_once(':').unwrap_or((text, "0"));
    let (id, n): (usize, usize) = (id.parse().ok()?, n.parse().ok()?);
    let all = WOOL.get_or_init(|| {
        OLD.split('\n').map(|l| match l.strip_prefix('*') {
            Some(what) => COLORS.split(' ').map(|c| format!("{c}_{what}")).collect(),
            None => l.split_whitespace().map(str::to_owned).collect(),
        }).collect()
    });
    let l = all.get(id)?;
    l.get(n).or(l.first()).map(String::as_str)
}

#[cfg(test)]
mod tests {
    #[test]
    fn old_numbers() {
        assert_eq!([super::block("1"), super::block("35:14"), super::block("218"), super::block("36")], [Some("stone"), Some("red_wool"), Some("observer"), None]);
        assert_eq!((super::block("255"), super::block("stone")), (Some("structure_block"), None));
    }
}
