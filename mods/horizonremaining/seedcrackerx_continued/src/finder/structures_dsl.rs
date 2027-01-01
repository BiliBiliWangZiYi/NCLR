// What each structure is known by. A PieceFinder compares the world with the block of each state it was given, so a state is the
// name of its block.
//
// The temples and the witch hut are known by a few telling blocks, picked for this mod; they are not a copy of the building. The
// others are written out from SeedCrackerX's own finders.
use super::scx_finder_piece::PieceFinder;

/// A desert temple: the terracotta star in its floor. Blue in the middle, orange at the four tips and at the four corners between.
pub fn desert_pyramid(f: &mut PieceFinder) {
    let (x, z) = (f.width / 2, f.depth / 2);
    f.add_block("blue_terracotta", x, 0, z);
    for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        f.add_block("orange_terracotta", x + 3 * a, 0, z + 3 * b);
    }
    for (a, b) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
        f.add_block("orange_terracotta", x + a, 0, z + b);
    }
}

/// A jungle temple: the wide cobblestone step at the door, and the two stairways that climb side by side inside.
pub fn jungle_pyramid(f: &mut PieceFinder) {
    const STAIRS: &str = "cobblestone_stairs";
    for x in 4..8 {
        f.add_block(STAIRS, x, 0, 0);
    }
    for step in 1..4 {
        for x in [4, 7] {
            f.add_block(STAIRS, x, step, step + 7);
        }
    }
}

/// A witch hut: a crafting table next to a cauldron, with spruce planks under, over and behind both. A player could build that
/// much as a kitchen, so the potted red mushroom in the window and the oak posts at the two back corners must be there too.
pub fn swamp_hut(f: &mut PieceFinder) {
    for (x, block) in [(3, "crafting_table"), (4, "cauldron")] {
        f.add_block(block, x, 2, 6);
        for (y, z) in [(1, 6), (4, 6), (2, 7)] {
            f.add_block("spruce_planks", x, y, z);
        }
    }
    f.add_block("potted_red_mushroom", 1, 3, 5);
    for x in [1, 5] {
        f.add_block("oak_log", x, 2, 7);
    }
}

#[allow(clippy::all, non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens)]
pub fn igloo(f: &mut PieceFinder) {
    let snow = "snow_block";
    let ice = "ice";
    let workBench = "crafting_table";
    f.add_block(workBench, 1, 1, 5);
    let mut y: i32 = 0;
    while y < 3 {
        f.add_block(snow, 2, y, 0);
        f.add_block(snow, 2, y, 1);
        f.add_block(snow, 1, y, 2);
        f.add_block(snow, 0, y, 3);
        f.add_block(snow, 0, y, 4);
        f.add_block(ice, 0, 1, 4);
        f.add_block(snow, 0, y, 5);
        f.add_block(snow, 1, y, 6);
        f.add_block(snow, 2, y, 7);
        f.add_block(snow, 3, y, 7);
        f.add_block(snow, 4, y, 0);
        f.add_block(snow, 4, y, 1);
        f.add_block(snow, 5, y, 2);
        f.add_block(snow, 6, y, 3);
        f.add_block(snow, 6, y, 4);
        f.add_block(ice, 6, 1, 4);
        f.add_block(snow, 6, y, 5);
        f.add_block(snow, 5, y, 6);
        f.add_block(snow, 4, y, 7);
        y += 1;
    }
}

#[allow(clippy::all, non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens)]
pub fn monument(f: &mut PieceFinder) {
    let prismarine = "prismarine";
    let prismarineBricks = "prismarine_bricks";
    let darkPrismarine = "dark_prismarine";
    let seaLantern = "sea_lantern";
    let water = "water";
    let mut i: i32 = 0;
    while i < 4 {
        let x: i32 = if i >= 2 { 7 } else { 0 };
        let z: i32 = if i % 2 == 0 { 0 } else { 7 };
        let mut y: i32 = 0;
        while y < 3 {
            f.add_block(prismarineBricks, x, y, z);
            y += 1;
        }
        i += 1;
    }
    let mut i: i32 = 0;
    while i < 4 {
        let x: i32 = if i >= 2 { 6 } else { 1 };
        let z: i32 = if i % 2 == 0 { 1 } else { 6 };
        f.add_block(prismarineBricks, x, 3, z);
        i += 1;
    }
    let mut x: i32 = 2;
    while x <= 5 {
        let mut z: i32 = 2;
        while z <= 5 {
            if x == 2 || x == 5 || z == 2 || z == 5 {
                f.add_block(prismarine, x, 4, z);
            }
            z += 1;
        }
        x += 1;
    }
    let mut i: i32 = 0;
    while i < 4 {
        let x: i32 = if i >= 2 { 5 } else { 2 };
        let z: i32 = if i % 2 == 0 { 2 } else { 5 };
        f.add_block(prismarineBricks, x, 4, z);
        f.add_block(seaLantern, x, 3, z);
        i += 1;
    }
}

#[allow(clippy::all, non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens)]
pub fn end_city(f: &mut PieceFinder) {
    let air = "air";
    let endstoneBricks = "end_stone_bricks";
    let purpur = "purpur_block";
    let purpurPillar = "purpur_pillar";
    let purpleGlass = "magenta_stained_glass";
    f.fill_with_outline_opt(0, 0, 0, 7, 4, 7, Some(endstoneBricks), None, false);
    f.fill_with_outline(0, 0, 0, 0, 3, 0, purpurPillar, purpurPillar, false);
    f.fill_with_outline(7, 0, 0, 7, 3, 0, purpurPillar, purpurPillar, false);
    f.fill_with_outline(0, 0, 7, 0, 3, 7, purpurPillar, purpurPillar, false);
    f.fill_with_outline(7, 0, 7, 7, 3, 7, purpurPillar, purpurPillar, false);
    f.fill_with_outline(0, 0, 0, 7, 0, 7, purpur, purpur, false);
    f.fill_with_outline(3, 1, 0, 4, 3, 0, air, air, false);
    f.fill_with_outline(0, 2, 2, 0, 3, 2, purpleGlass, purpleGlass, false);
    f.fill_with_outline(0, 2, 5, 0, 3, 5, purpleGlass, purpleGlass, false);
    f.fill_with_outline(7, 2, 2, 7, 3, 2, purpleGlass, purpleGlass, false);
    f.fill_with_outline(7, 2, 5, 7, 3, 5, purpleGlass, purpleGlass, false);
}

#[allow(clippy::all, non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens)]
pub fn outpost(f: &mut PieceFinder) {
    let chest = "chest";
    let birchwood = "birch_planks";
    f.add_block(chest, 9, 14, 10);
    f.fill_with_outline(4, 0, 4, 10, 0, 10, birchwood, birchwood, false);
}

#[allow(clippy::all, non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens)]
pub fn trial_chambers_ominous_vault(f: &mut PieceFinder, x: i32, y: i32, z: i32) {
    let air = "air";
    let polishedTuff = "polished_tuff";
    let polishedTuffSlabTop = "polished_tuff_slab";
    let ominousVault = "vault";
    let tuffBricks = "tuff_bricks";
    let chiseledTuff = "chiseled_tuff";
    let redGlazedTerracotta = "red_glazed_terracotta";
    let waxedCopperBulbOn = "waxed_copper_bulb";
    let redCandle3 = "red_candle";
    let redCandle4 = "red_candle";
    let waxedOxidizedCopperGrate = "waxed_oxidized_copper_grate";
    f.fill_with_outline(x, y, z, x + 2, y, z + 1, waxedOxidizedCopperGrate, waxedOxidizedCopperGrate, false);
    f.add_block(redCandle3, x, y + 1, z);
    f.add_block(redCandle4, x + 2, y + 1, z);
    f.fill_with_outline(x, y + 1, z + 1, x + 2, y + 3, z + 1, polishedTuff, polishedTuff, false);
    f.fill_with_outline(x, y + 2, z + 1, x + 2, y + 2, z + 1, polishedTuffSlabTop, polishedTuffSlabTop, false);
    f.add_block(ominousVault, x + 1, y + 1, z + 1);
    f.add_block(air, x + 1, y + 2, z + 1);
    f.add_block(waxedCopperBulbOn, x + 1, y + 3, z + 1);
    f.fill_with_outline(x, y, z + 2, x + 2, y, z + 2, polishedTuff, polishedTuff, false);
    f.fill_with_outline(x, y + 1, z + 2, x + 2, y + 3, z + 2, tuffBricks, tuffBricks, false);
    f.add_block(waxedCopperBulbOn, x + 1, y + 1, z + 2);
    f.fill_with_outline(x, y + 2, z + 2, x + 2, y + 2, z + 2, redGlazedTerracotta, redGlazedTerracotta, false);
    f.add_block(chiseledTuff, x + 1, y + 2, z + 2);
}

#[allow(clippy::all, non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens)]
pub fn trial_chambers_end1(f: &mut PieceFinder) {
    let air = "air";
    let tuffBricks = "tuff_bricks";
    let waxedOxidizedCutCopper = "waxed_oxidized_cut_copper";
    let waxedCopperBulbOn = "waxed_copper_bulb";
    let waxedCopperBlock = "waxed_copper_block";
    let chiseledTuff = "chiseled_tuff";
    let chiseledTuffBricks = "chiseled_tuff_bricks";
    let polishedTuff = "polished_tuff";
    f.fill_with_outline(0, 0, 0, 0, 18, 18, tuffBricks, tuffBricks, false);
    f.fill_with_outline(18, 0, 0, 18, 18, 18, tuffBricks, tuffBricks, false);
    f.fill_with_outline(0, 19, 0, 18, 19, 18, tuffBricks, tuffBricks, false);
    f.fill_with_outline(0, 0, 0, 18, 1, 18, tuffBricks, tuffBricks, false);
    f.fill_with_outline(6, 6, 11, 12, 18, 12, tuffBricks, tuffBricks, false);
    f.fill_with_outline(6, 3, 11, 12, 3, 12, waxedOxidizedCutCopper, waxedOxidizedCutCopper, false);
    f.fill_with_outline(6, 10, 11, 12, 10, 12, waxedCopperBlock, waxedCopperBlock, false);
    f.fill_with_outline(6, 15, 11, 12, 15, 12, waxedCopperBlock, waxedCopperBlock, false);
    f.fill_with_outline(6, 5, 12, 12, 5, 12, chiseledTuff, chiseledTuff, false);
    f.fill_with_outline(6, 5, 11, 7, 5, 12, waxedCopperBlock, waxedCopperBlock, false);
    f.fill_with_outline(11, 5, 11, 12, 5, 11, waxedCopperBlock, waxedCopperBlock, false);
    f.fill_with_outline(7, 5, 12, 12, 5, 12, chiseledTuffBricks, chiseledTuffBricks, false);
    f.add_block(chiseledTuff, 8, 5, 12);
    f.add_block(chiseledTuff, 10, 5, 12);
    f.fill_with_outline(6, 7, 11, 12, 7, 12, chiseledTuffBricks, chiseledTuffBricks, false);
    f.fill_with_outline(6, 12, 11, 12, 12, 12, chiseledTuffBricks, chiseledTuffBricks, false);
    f.fill_with_outline(6, 17, 11, 12, 17, 12, chiseledTuffBricks, chiseledTuffBricks, false);
    f.fill_with_outline(8, 3, 11, 10, 17, 11, air, air, false);
    f.fill_with_outline(8, 18, 11, 10, 18, 12, polishedTuff, polishedTuff, false);
    trial_chambers_ominous_vault(f, 8, 13, 10);
}

#[allow(clippy::all, non_snake_case, unused_mut, unused_variables, unused_assignments, unused_parens)]
pub fn trial_chambers_end2(f: &mut PieceFinder) {
    let water = "water";
    let tuffBricks = "tuff_bricks";
    let waxedOxidizedCopper = "waxed_oxidized_copper";
    let waxedCopperGrate = "waxed_copper_grate";
    let diamondChest = "chest";
    f.fill_with_outline(0, 0, 0, 0, 18, 18, tuffBricks, tuffBricks, false);
    f.fill_with_outline(18, 0, 0, 18, 18, 18, tuffBricks, tuffBricks, false);
    f.fill_with_outline(0, 19, 0, 18, 19, 18, tuffBricks, tuffBricks, false);
    f.fill_with_outline(0, 0, 0, 18, 0, 18, tuffBricks, tuffBricks, false);
    f.fill_with_outline(8, 0, 13, 10, 0, 17, waxedOxidizedCopper, waxedOxidizedCopper, false);
    f.fill_with_outline(4, 2, 8, 14, 2, 9, water, water, false);
    f.fill_with_outline(3, 2, 11, 4, 2, 15, water, water, false);
    f.fill_with_outline(14, 2, 11, 15, 2, 15, water, water, false);
    f.fill_with_outline(8, 3, 11, 10, 5, 11, waxedCopperGrate, waxedCopperGrate, false);
    f.fill_with_outline(7, 3, 13, 7, 5, 16, waxedCopperGrate, waxedCopperGrate, false);
    f.fill_with_outline(11, 3, 13, 11, 5, 16, waxedCopperGrate, waxedCopperGrate, false);
    f.add_block(diamondChest, 9, 3, 6);
    trial_chambers_ominous_vault(f, 8, 1, 15);
}
