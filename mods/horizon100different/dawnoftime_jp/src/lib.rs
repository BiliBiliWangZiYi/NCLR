//! Dawn of Time: Japanese Blocks — TRUE smart placement (pure `api = "0.2"`, 0 mixins).
//! - Clicking a vertical wall face (N/S/E/W) snaps flush onto THAT exact clicked wall face.
//! - Clicking a floor or ceiling snaps to the edge closest to your crosshair (hit point within the block):
//!   front/back/left/right edge of the block!
//! - Clicking the center of a floor / open window falls back to your look direction (yaw).
//! - Zero trapdoor click sounds, zero ladder climbability, zero solid-backing requirement.
use mod_api::{
    self, BlockPart, BlockState, Direction, Hooks, LevelHost, Registrar, RegistrationContext,
    StateForPlacementEvent,
};

const SMART_WALL_BLOCKS: &[&str] = &[
    "dawnoftime_jp:acacia_lattice",
    "dawnoftime_jp:acacia_leaves_plate",
    "dawnoftime_jp:acacia_planks_plate",
    "dawnoftime_jp:bamboo_lattice",
    "dawnoftime_jp:bamboo_planks_plate",
    "dawnoftime_jp:birch_couch",
    "dawnoftime_jp:birch_fancy_fence",
    "dawnoftime_jp:birch_footstool",
    "dawnoftime_jp:birch_lattice",
    "dawnoftime_jp:birch_leaves_plate",
    "dawnoftime_jp:birch_planks_plate",
    "dawnoftime_jp:birch_window",
    "dawnoftime_jp:black_wrought_iron_baluster",
    "dawnoftime_jp:black_wrought_iron_fence",
    "dawnoftime_jp:blue_painted_lattice",
    "dawnoftime_jp:blue_painted_stone_plate",
    "dawnoftime_jp:blue_plastered_stone_plate",
    "dawnoftime_jp:candlestick",
    "dawnoftime_jp:charred_spruce_boards_plate",
    "dawnoftime_jp:charred_spruce_lattice",
    "dawnoftime_jp:charred_spruce_planks_plate",
    "dawnoftime_jp:charred_spruce_roof_support",
    "dawnoftime_jp:charred_spruce_shutters",
    "dawnoftime_jp:charred_spruce_tall_shutters",
    "dawnoftime_jp:cherry_lattice",
    "dawnoftime_jp:cherry_leaves_plate",
    "dawnoftime_jp:cherry_planks_plate",
    "dawnoftime_jp:chinese_emblem",
    "dawnoftime_jp:chiseled_plastered_stone_frieze",
    "dawnoftime_jp:cobbled_limestone_plate",
    "dawnoftime_jp:cobblestone_plate",
    "dawnoftime_jp:copper_roof_tiles_plate",
    "dawnoftime_jp:crimson_lattice",
    "dawnoftime_jp:crimson_planks_plate",
    "dawnoftime_jp:curved_raked_gravel",
    "dawnoftime_jp:cut_sandstone_plate",
    "dawnoftime_jp:dark_oak_lattice",
    "dawnoftime_jp:dark_oak_leaves_plate",
    "dawnoftime_jp:dark_oak_planks_plate",
    "dawnoftime_jp:feathered_serpent_sculpture",
    "dawnoftime_jp:flat_roof_tiles_plate",
    "dawnoftime_jp:french_emblem",
    "dawnoftime_jp:german_emblem",
    "dawnoftime_jp:gold_plated_smooth_plate",
    "dawnoftime_jp:gray_roof_tiles_plate",
    "dawnoftime_jp:green_ornamented_plastered_stone_frieze",
    "dawnoftime_jp:green_painted_decorated_window",
    "dawnoftime_jp:green_painted_oak_shutters",
    "dawnoftime_jp:green_painted_stone_plate",
    "dawnoftime_jp:green_plastered_stone_frieze",
    "dawnoftime_jp:green_plastered_stone_plate",
    "dawnoftime_jp:green_roof_tiles_plate",
    "dawnoftime_jp:green_sculpted_plastered_stone_frieze",
    "dawnoftime_jp:green_small_plastered_stone_frieze",
    "dawnoftime_jp:ikebana_flower_pot",
    "dawnoftime_jp:iron_fancy_lantern",
    "dawnoftime_jp:japanese_emblem",
    "dawnoftime_jp:jungle_lattice",
    "dawnoftime_jp:jungle_leaves_plate",
    "dawnoftime_jp:jungle_planks_plate",
    "dawnoftime_jp:lattice_stone_bricks_window",
    "dawnoftime_jp:lattice_waxed_oak_window",
    "dawnoftime_jp:lime_wattle_and_daub_plate",
    "dawnoftime_jp:limestone_baluster",
    "dawnoftime_jp:limestone_bricks_plate",
    "dawnoftime_jp:limestone_fireplace",
    "dawnoftime_jp:limestone_gargoyle",
    "dawnoftime_jp:limestone_sided_column",
    "dawnoftime_jp:mangrove_lattice",
    "dawnoftime_jp:mangrove_leaves_plate",
    "dawnoftime_jp:mangrove_planks_plate",
    "dawnoftime_jp:marble_fancy_fence",
    "dawnoftime_jp:marble_plate",
    "dawnoftime_jp:marble_sided_column",
    "dawnoftime_jp:marble_statue_mars",
    "dawnoftime_jp:moraq_mosaic_recess",
    "dawnoftime_jp:oak_lattice",
    "dawnoftime_jp:oak_leaves_plate",
    "dawnoftime_jp:oak_planks_plate",
    "dawnoftime_jp:ochre_roof_tiles_plate",
    "dawnoftime_jp:orange_terracotta_plate",
    "dawnoftime_jp:painted_acacia_planks_plate",
    "dawnoftime_jp:paper_decorated_window",
    "dawnoftime_jp:paper_folding_screen",
    "dawnoftime_jp:persian_emblem",
    "dawnoftime_jp:plastered_stone_plate",
    "dawnoftime_jp:precolumbian_emblem",
    "dawnoftime_jp:puuc_cobbled_limestone_plate",
    "dawnoftime_jp:puuc_limestone_plate",
    "dawnoftime_jp:puuc_limestone_tight_lattice",
    "dawnoftime_jp:rammed_dirt_plate",
    "dawnoftime_jp:red_ornamented_plastered_stone_frieze",
    "dawnoftime_jp:red_painted_crenelation",
    "dawnoftime_jp:red_painted_lattice",
    "dawnoftime_jp:red_painted_oak_planks_plate",
    "dawnoftime_jp:red_painted_oak_shutters",
    "dawnoftime_jp:red_painted_puuc_limestone_plate",
    "dawnoftime_jp:red_painted_roof_support",
    "dawnoftime_jp:red_painted_shutters",
    "dawnoftime_jp:red_painted_small_shutters",
    "dawnoftime_jp:red_painted_stone_plate",
    "dawnoftime_jp:red_plastered_stone_frieze",
    "dawnoftime_jp:red_plastered_stone_plate",
    "dawnoftime_jp:red_sculpted_plastered_stone_frieze",
    "dawnoftime_jp:red_small_plastered_stone_frieze",
    "dawnoftime_jp:red_terracotta_plate",
    "dawnoftime_jp:reinforced_black_wrought_iron_fence",
    "dawnoftime_jp:reinforced_golden_wrought_iron_fence",
    "dawnoftime_jp:roman_emblem",
    "dawnoftime_jp:roofing_slates_plate",
    "dawnoftime_jp:sandstone_bricks_plate",
    "dawnoftime_jp:sandstone_bricks_turquoise_pattern_plate",
    "dawnoftime_jp:sandstone_crenelation",
    "dawnoftime_jp:sandstone_plate",
    "dawnoftime_jp:sandstone_sided_column",
    "dawnoftime_jp:sculpted_waxed_oak_plate",
    "dawnoftime_jp:serpent_sculpted_column",
    "dawnoftime_jp:slate_bricks_plate",
    "dawnoftime_jp:smooth_black_terracotta_plate",
    "dawnoftime_jp:smooth_sandstone_plate",
    "dawnoftime_jp:smooth_white_terracotta_plate",
    "dawnoftime_jp:spruce_boards_plate",
    "dawnoftime_jp:spruce_lattice",
    "dawnoftime_jp:spruce_leaves_plate",
    "dawnoftime_jp:spruce_legless_chair",
    "dawnoftime_jp:spruce_planks_plate",
    "dawnoftime_jp:spruce_roof_support",
    "dawnoftime_jp:stone_bricks_arrowslit",
    "dawnoftime_jp:stone_bricks_fireplace",
    "dawnoftime_jp:stone_bricks_machicolation",
    "dawnoftime_jp:stone_bricks_masonry_plate",
    "dawnoftime_jp:stone_bricks_plate",
    "dawnoftime_jp:stone_lantern",
    "dawnoftime_jp:stone_oven",
    "dawnoftime_jp:stone_plate",
    "dawnoftime_jp:tatami_mat",
    "dawnoftime_jp:terracotta_plate",
    "dawnoftime_jp:thatch_bamboo_plate",
    "dawnoftime_jp:thatch_wheat_plate",
    "dawnoftime_jp:warped_lattice",
    "dawnoftime_jp:warped_planks_plate",
    "dawnoftime_jp:wattle_and_daub_plate",
    "dawnoftime_jp:waxed_acacia_plate",
    "dawnoftime_jp:waxed_acacia_roof_support",
    "dawnoftime_jp:waxed_acacia_shutters",
    "dawnoftime_jp:waxed_acacia_small_shutters",
    "dawnoftime_jp:waxed_oak_baluster",
    "dawnoftime_jp:waxed_oak_chair",
    "dawnoftime_jp:waxed_oak_fence_gate",
    "dawnoftime_jp:waxed_oak_lattice",
    "dawnoftime_jp:waxed_oak_planks_plate",
    "dawnoftime_jp:waxed_oak_shutters",
    "dawnoftime_jp:waxed_oak_small_shutters",
    "dawnoftime_jp:waxed_oak_trapdoor",
    "dawnoftime_jp:weathered_oak_planks_plate",
    "dawnoftime_jp:weathered_oak_trapdoor",
    "dawnoftime_jp:white_cushion",
    "dawnoftime_jp:white_painted_lattice",
    "dawnoftime_jp:white_painted_oak_window",
    "dawnoftime_jp:white_painted_puuc_limestone_plate",
    "dawnoftime_jp:white_painted_stone_plate",
    "dawnoftime_jp:white_wattle_and_daub_plate",
    "dawnoftime_jp:wrought_iron_fence",
    "dawnoftime_jp:yellow_painted_stone_plate",
    "dawnoftime_jp:yellow_plastered_stone_plate",
    "dawnoftime_jp:yellow_wattle_and_daub_plate",
];

fn facing_from_yaw(yaw_deg: f32) -> &'static str {
    let yaw = yaw_deg.rem_euclid(360.0);
    if (45.0..135.0).contains(&yaw) {
        "east"
    } else if (135.0..225.0).contains(&yaw) {
        "south"
    } else if (225.0..315.0).contains(&yaw) {
        "west"
    } else {
        "north"
    }
}

fn facing_from_hit(dx: f64, dz: f64, yaw_deg: f32) -> &'static str {
    // Remember v0.2.14 orientation:
    //   facing=south sits at z=0 (NORTH edge)
    //   facing=north sits at z=1 (SOUTH edge)
    //   facing=east  sits at x=0 (WEST edge)
    //   facing=west  sits at x=1 (EAST edge)
    let cx = dx - 0.5;
    let cz = dz - 0.5;
    if cx.abs() < 0.15 && cz.abs() < 0.15 {
        return facing_from_yaw(yaw_deg);
    }
    if cx.abs() > cz.abs() {
        if cx < 0.0 { "east" } else { "west" }
    } else if cz < 0.0 {
        "south"
    } else {
        "north"
    }
}

struct SmartWallPlacement;

#[mod_api::horizon_part]
impl BlockPart for SmartWallPlacement {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = match event.context.face {
            Direction::North => "north",
            Direction::South => "south",
            Direction::East => "east",
            Direction::West => "west",
            Direction::Up | Direction::Down => {
                let dx = (event.context.hit[0] - f64::from(event.context.pos.x)).clamp(0.0, 1.0);
                let dz = (event.context.hit[2] - f64::from(event.context.pos.z)).clamp(0.0, 1.0);
                facing_from_hit(dx, dz, event.context.yaw)
            }
        };
        let next = level.state_with_property(event.state, "facing", facing)?;
        Some(Some(next))
    }
}

#[derive(Default)]
struct DawnOfTimeJpMod;

#[mod_api::horizon_mod]
impl Hooks for DawnOfTimeJpMod {
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        for &block_id in SMART_WALL_BLOCKS {
            let key = registrar.block_key(block_id);
            registrar.block_part(key, SmartWallPlacement);
        }
    }
}
