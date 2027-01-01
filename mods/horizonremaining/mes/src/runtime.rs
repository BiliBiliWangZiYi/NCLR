//! Pure design table for the regenerated `mes` subset.
//!
//! Asset licence (gate, 2026-12-16): upstream `COPYING.md` (tag
//! `2.1.1-1.21`) LGPL-3.0-licences everything except `.nbt` structure
//! files, which are All Rights Reserved. This port therefore ships **no
//! jar-derived bytes**: the structures below are original procedural
//! designs (see `tools/gen_assets.py`), and this module pins their exact
//! block censuses so any drift fails a unit test.

/// The regenerated subset: five structure ids.
pub const STRUCTURES: &[&str] = &[
    "astral_meteorite",
    "enderpin_spikes",
    "ender_spire",
    "ruined_pillar",
    "enderskog",
];
/// Template size `[x, y, z]` of [`design_blocks`].
pub const TEMPLATE_SIZE: [i32; 3] = [9, 6, 9];
/// Exact design census.
pub const DESIGN_GILDED_BLACKSTONE: usize = 116;
pub const DESIGN_CRYING_OBSIDIAN: usize = 9;
pub const DESIGN_CHESTS: usize = 1;
/// Loot table the chest names.
pub const LOOT_TABLE: &str = "mes:astral_meteorite_treasure";
/// Template size `[x, y, z]` of [`enderskog_blocks`].
pub const ENDERSKOG_TEMPLATE_SIZE: [i32; 3] = [10, 8, 10];
/// Exact enderskog design census.
pub const DESIGN_SKOG_END_STONE_BRICKS: usize = 49;
pub const DESIGN_SKOG_PURPUR_BLOCK: usize = 24;
pub const DESIGN_SKOG_PURPUR_PILLAR: usize = 8;
pub const DESIGN_BUDDING_AMETHYST: usize = 2;
pub const DESIGN_AMETHYST_BLOCK: usize = 4;
pub const DESIGN_MAGENTA_CANDLE: usize = 4;
pub const DESIGN_ENDERSKOG_CHESTS: usize = 1;
/// Loot table the enderskog chest names.
pub const ENDERSKOG_LOOT_TABLE: &str = "mes:enderskog_treasure";
/// Pool location of the generated enderskog template.
pub const ENDERSKOG_TEMPLATE_LOC: &str = "mes:enderskog";
/// Start pool of the generated enderskog structure definition.
pub const ENDERSKOG_START_POOL: &str = "mes:enderskog_start_pool";
/// Pool location of the generated template.
pub const TEMPLATE_LOC: &str = "mes:astral_meteorite";
/// Start pool of the generated structure definition.
pub const START_POOL: &str = "mes:astral_meteorite_start_pool";
/// Template size `[x, y, z]` of [`spikes_blocks`].
pub const SPIKES_TEMPLATE_SIZE: [i32; 3] = [13, 10, 13];
/// Exact spikes design census.
pub const DESIGN_PURPUR_BLOCK: usize = 192;
pub const DESIGN_PURPUR_PILLAR: usize = 6;
pub const DESIGN_SPIKES_CHESTS: usize = 1;
/// Loot table the spikes chest names.
pub const SPIKES_LOOT_TABLE: &str = "mes:enderpin_spikes_treasure";
/// Pool location of the generated spikes template.
pub const SPIKES_TEMPLATE_LOC: &str = "mes:enderpin_spikes";
/// Start pool of the generated spikes structure definition.
pub const SPIKES_START_POOL: &str = "mes:enderpin_spikes_start_pool";
/// Template size `[x, y, z]` of [`spire_blocks`].
pub const SPIRE_TEMPLATE_SIZE: [i32; 3] = [7, 18, 7];
/// Exact spire design census.
pub const DESIGN_END_STONE_BRICKS: usize = 221;
pub const DESIGN_END_RODS: usize = 4;
pub const DESIGN_SPIRE_CHESTS: usize = 1;
/// Loot table the spire chest names.
pub const SPIRE_LOOT_TABLE: &str = "mes:ender_spire_treasure";
/// Pool location of the generated spire template.
pub const SPIRE_TEMPLATE_LOC: &str = "mes:ender_spire";
/// Start pool of the generated spire structure definition.
pub const SPIRE_START_POOL: &str = "mes:ender_spire_start_pool";
/// Template size `[x, y, z]` of [`ruined_pillar_blocks`].
pub const RUINED_PILLAR_TEMPLATE_SIZE: [i32; 3] = [5, 4, 7];
/// Exact ruined pillar design census.
pub const DESIGN_SMOOTH_SANDSTONE: usize = 9;
pub const DESIGN_RUINED_PURPUR_PILLAR: usize = 5;
pub const DESIGN_PURPUR_SLAB: usize = 3;
pub const DESIGN_PURPUR_STAIRS: usize = 2;
pub const DESIGN_SUSPICIOUS_SAND: usize = 3;
/// Archaeology loot table the ruined pillar brushable blocks name.
pub const RUINED_PILLAR_ARCHAEOLOGY: &str = "mes:ruined_pillar_archaeology";
/// Pool location of the generated ruined pillar template.
pub const RUINED_PILLAR_TEMPLATE_LOC: &str = "mes:ruined_pillar";
/// Start pool of the generated ruined pillar structure definition.
pub const RUINED_PILLAR_START_POOL: &str = "mes:ruined_pillar_start_pool";

/// One block of the design.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignBlock {
    GildedBlackstone,
    CryingObsidian,
    Chest,
    PurpurBlock,
    PurpurPillar,
    EndStoneBrick,
    EndRod,
    SmoothSandstone,
    PurpurSlab,
    PurpurStairs,
    SuspiciousSand,
    AmethystBlock,
    BuddingAmethyst,
    MagentaCandle,
}

impl DesignBlock {
    /// Vanilla id of this design block.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::GildedBlackstone => "minecraft:gilded_blackstone",
            Self::CryingObsidian => "minecraft:crying_obsidian",
            Self::Chest => "minecraft:chest",
            Self::PurpurBlock => "minecraft:purpur_block",
            Self::PurpurPillar => "minecraft:purpur_pillar",
            Self::EndStoneBrick => "minecraft:end_stone_bricks",
            Self::EndRod => "minecraft:end_rod",
            Self::SmoothSandstone => "minecraft:smooth_sandstone",
            Self::PurpurSlab => "minecraft:purpur_slab",
            Self::PurpurStairs => "minecraft:purpur_stairs",
            Self::SuspiciousSand => "minecraft:suspicious_sand",
            Self::AmethystBlock => "minecraft:amethyst_block",
            Self::BuddingAmethyst => "minecraft:budding_amethyst",
            Self::MagentaCandle => "minecraft:magenta_candle",
        }
    }
}

/// The enderskog design blocks as `((x, y, z), block)` in template coordinates.
#[must_use]
pub fn enderskog_blocks() -> Vec<((i32, i32, i32), DesignBlock)> {
    // Original Enderskog design (not derived from any jar template): a 7x7
    // end-stone-brick grove floor with a tall central purpur "spore tree"
    // (pillar trunk, wide canopy, one crown block) and two smaller trees at
    // opposite corners, amethyst crystals between them, four candles and one
    // loot chest.
    let mut blocks = Vec::new();
    for x in 2..=8 {
        for z in 2..=8 {
            blocks.push(((x, 0, z), DesignBlock::EndStoneBrick));
        }
    }
    for y in 1..=4 {
        blocks.push(((5, y, 5), DesignBlock::PurpurPillar));
    }
    for (x, z) in [(4, 5), (6, 5), (5, 4), (5, 6)] {
        blocks.push(((x, 4, z), DesignBlock::PurpurBlock));
    }
    for x in 4..=6 {
        for z in 4..=6 {
            blocks.push(((x, 5, z), DesignBlock::PurpurBlock));
        }
    }
    blocks.push(((5, 6, 5), DesignBlock::PurpurBlock));
    for (cx, cz) in [(2, 2), (8, 8)] {
        for y in 1..=2 {
            blocks.push(((cx, y, cz), DesignBlock::PurpurPillar));
        }
        blocks.push(((cx, 3, cz), DesignBlock::PurpurBlock));
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            blocks.push(((cx + dx, 3, cz + dz), DesignBlock::PurpurBlock));
        }
    }
    for (x, z) in [(3, 5), (7, 5)] {
        blocks.push(((x, 1, z), DesignBlock::BuddingAmethyst));
    }
    for (x, z) in [(4, 4), (6, 4), (4, 6), (6, 6)] {
        blocks.push(((x, 1, z), DesignBlock::AmethystBlock));
    }
    for (x, z) in [(2, 8), (8, 2), (4, 2), (6, 8)] {
        blocks.push(((x, 1, z), DesignBlock::MagentaCandle));
    }
    blocks.push(((5, 1, 2), DesignBlock::Chest));
    blocks
}

/// The ruined pillar design blocks as `((x, y, z), block)` in template coordinates.
#[must_use]
pub fn ruined_pillar_blocks() -> Vec<((i32, i32, i32), DesignBlock)> {
    // Original ruined-pillar design (not derived from any jar template): a
    // 3x3 smooth sandstone plinth, a broken purpur pillar standing on it, a
    // fallen pillar segment, the collapsed cap's slabs and stairs, and three
    // brushable suspicious sand blocks around the base.
    let mut blocks = Vec::new();
    for x in 1..=3 {
        for z in 2..=4 {
            blocks.push(((x, 0, z), DesignBlock::SmoothSandstone));
        }
    }
    for y in 1..=3 {
        blocks.push(((2, y, 3), DesignBlock::PurpurPillar));
    }
    blocks.push(((2, 1, 5), DesignBlock::PurpurPillar));
    blocks.push(((2, 2, 5), DesignBlock::PurpurPillar));
    for (x, z) in [(1, 2), (3, 2), (1, 4)] {
        blocks.push(((x, 1, z), DesignBlock::PurpurSlab));
    }
    blocks.push(((3, 1, 4), DesignBlock::PurpurStairs));
    blocks.push(((3, 2, 4), DesignBlock::PurpurStairs));
    for (x, z) in [(1, 5), (3, 5), (2, 6)] {
        blocks.push(((x, 1, z), DesignBlock::SuspiciousSand));
    }
    blocks
}

/// The spire design blocks as `((x, y, z), block)` in template coordinates.
#[must_use]
pub fn spire_blocks() -> Vec<((i32, i32, i32), DesignBlock)> {
    // Original spire design (not derived from any jar template): a square
    // tower over a solid 7x7 floor whose shell tapers one half-width every
    // four layers from 7x7 to a 1x1 tip, four end rods ringing the top and
    // one loot chest on the tip.
    let mut blocks = Vec::new();
    for x in 0..7 {
        for z in 0..7 {
            blocks.push(((x, 0, z), DesignBlock::EndStoneBrick));
        }
    }
    for y in 1..16 {
        let half = (3 - y / 4).max(0);
        for x in 3 - half..=3 + half {
            for z in 3 - half..=3 + half {
                let edge =
                    half == 0 || x == 3 - half || x == 3 + half || z == 3 - half || z == 3 + half;
                if edge {
                    blocks.push(((x, y, z), DesignBlock::EndStoneBrick));
                }
            }
        }
    }
    for (x, z) in [(1, 1), (1, 5), (5, 1), (5, 5)] {
        blocks.push(((x, 16, z), DesignBlock::EndRod));
    }
    blocks.push(((3, 16, 3), DesignBlock::Chest));
    blocks
}

/// The spikes design blocks as `((x, y, z), block)` in template coordinates.
#[must_use]
pub fn spikes_blocks() -> Vec<((i32, i32, i32), DesignBlock)> {
    // Original spikes design (not derived from any jar template): three
    // square-layer purpur spikes. Each spike is a stack of square layers
    // whose half-width tapers with height; a half-width of 0 is the single
    // purpur pillar column at the tip. One loot chest sits on the central
    // spike's tip.
    fn spike(
        blocks: &mut Vec<((i32, i32, i32), DesignBlock)>,
        cx: i32,
        cz: i32,
        half_widths: &[i32],
    ) {
        for (y, half) in half_widths.iter().enumerate() {
            let block = if *half == 0 {
                DesignBlock::PurpurPillar
            } else {
                DesignBlock::PurpurBlock
            };
            for x in cx - half..=cx + half {
                for z in cz - half..=cz + half {
                    let yy = i32::try_from(y).expect("spike layer index fits i32");
                    blocks.push(((x, yy, z), block));
                }
            }
        }
    }
    let mut blocks = Vec::new();
    spike(&mut blocks, 6, 6, &[2, 2, 2, 1, 1, 1, 1, 0, 0]);
    spike(&mut blocks, 2, 10, &[1, 1, 1, 1, 0, 0]);
    spike(&mut blocks, 10, 2, &[1, 1, 1, 1, 1, 0, 0]);
    blocks.push(((6, 9, 6), DesignBlock::Chest));
    blocks
}

/// Whether `id` is in the regenerated subset. Unknown ids are refused.
#[must_use]
pub fn carried_structure(id: &str) -> bool {
    STRUCTURES.contains(&id)
}

/// The design blocks as `((x, y, z), block)` in template coordinates.
#[must_use]
pub fn design_blocks() -> Vec<((i32, i32, i32), DesignBlock)> {
    // Original meteorite design (not derived from any jar template): an
    // ellipsoid shell centred at (4, 2, 4) with radii (4, 2, 4); the inner
    // core (normalised distance <= 0.4) is crying obsidian, the rest of the
    // shell is gilded blackstone, and one loot chest sits on top centre.
    let mut blocks = Vec::new();
    for x in 0..TEMPLATE_SIZE[0] {
        for y in 0..TEMPLATE_SIZE[1] {
            for z in 0..TEMPLATE_SIZE[2] {
                let dx = f64::from(x - 4) / 4.0;
                let dy = f64::from(y - 2) / 2.0;
                let dz = f64::from(z - 4) / 4.0;
                let d = dx * dx + dy * dy + dz * dz;
                if d <= 1.0 {
                    let block = if d <= 0.16 {
                        DesignBlock::CryingObsidian
                    } else {
                        DesignBlock::GildedBlackstone
                    };
                    blocks.push(((x, y, z), block));
                }
            }
        }
    }
    blocks.push(((4, 5, 4), DesignBlock::Chest));
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruined_pillar_census_is_exact() {
        let blocks = ruined_pillar_blocks();
        let count = |want: DesignBlock| blocks.iter().filter(|(_, b)| *b == want).count();
        assert_eq!(count(DesignBlock::SmoothSandstone), DESIGN_SMOOTH_SANDSTONE);
        assert_eq!(
            count(DesignBlock::PurpurPillar),
            DESIGN_RUINED_PURPUR_PILLAR
        );
        assert_eq!(count(DesignBlock::PurpurSlab), DESIGN_PURPUR_SLAB);
        assert_eq!(count(DesignBlock::PurpurStairs), DESIGN_PURPUR_STAIRS);
        assert_eq!(count(DesignBlock::SuspiciousSand), DESIGN_SUSPICIOUS_SAND);
        assert_eq!(blocks.len(), 22, "9 + 5 + 3 + 2 + 3");
    }

    #[test]
    fn ruined_pillar_fits_template_and_cells_are_unique() {
        let blocks = ruined_pillar_blocks();
        for ((x, y, z), _) in &blocks {
            assert!((0..RUINED_PILLAR_TEMPLATE_SIZE[0]).contains(x), "x={x}");
            assert!((0..RUINED_PILLAR_TEMPLATE_SIZE[1]).contains(y), "y={y}");
            assert!((0..RUINED_PILLAR_TEMPLATE_SIZE[2]).contains(z), "z={z}");
        }
        let mut cells: Vec<(i32, i32, i32)> = blocks.iter().map(|(p, _)| *p).collect();
        cells.sort_unstable();
        cells.dedup();
        assert_eq!(cells.len(), blocks.len(), "duplicate ruined pillar cell");
    }

    #[test]
    fn enderskog_census_is_exact() {
        let blocks = enderskog_blocks();
        let count = |want: DesignBlock| blocks.iter().filter(|(_, b)| *b == want).count();
        assert_eq!(
            count(DesignBlock::EndStoneBrick),
            DESIGN_SKOG_END_STONE_BRICKS
        );
        assert_eq!(count(DesignBlock::PurpurBlock), DESIGN_SKOG_PURPUR_BLOCK);
        assert_eq!(count(DesignBlock::PurpurPillar), DESIGN_SKOG_PURPUR_PILLAR);
        assert_eq!(count(DesignBlock::BuddingAmethyst), DESIGN_BUDDING_AMETHYST);
        assert_eq!(count(DesignBlock::AmethystBlock), DESIGN_AMETHYST_BLOCK);
        assert_eq!(count(DesignBlock::MagentaCandle), DESIGN_MAGENTA_CANDLE);
        assert_eq!(count(DesignBlock::Chest), DESIGN_ENDERSKOG_CHESTS);
        assert_eq!(blocks.len(), 92, "49 + 24 + 8 + 2 + 4 + 4 + 1");
    }

    #[test]
    fn subset_is_exactly_five_structures() {
        assert_eq!(
            STRUCTURES,
            &[
                "astral_meteorite",
                "enderpin_spikes",
                "ender_spire",
                "ruined_pillar",
                "enderskog"
            ]
        );
        assert!(carried_structure("astral_meteorite"));
        assert!(carried_structure("enderpin_spikes"));
        assert!(carried_structure("ender_spire"));
        assert!(carried_structure("ruined_pillar"));
        assert!(carried_structure("enderskog"));
        assert!(!carried_structure("mega_ship"), "not in regenerated subset");
        assert!(
            !carried_structure("mes:astral_meteorite"),
            "ids are bare paths here"
        );
        assert!(!carried_structure("not_a_structure"));
    }

    #[test]
    fn enderskog_fits_template_and_cells_are_unique() {
        let blocks = enderskog_blocks();
        for ((x, y, z), _) in &blocks {
            assert!((0..ENDERSKOG_TEMPLATE_SIZE[0]).contains(x), "x={x}");
            assert!((0..ENDERSKOG_TEMPLATE_SIZE[1]).contains(y), "y={y}");
            assert!((0..ENDERSKOG_TEMPLATE_SIZE[2]).contains(z), "z={z}");
        }
        assert!(
            blocks.contains(&((5, 1, 2), DesignBlock::Chest)),
            "chest on the grove floor"
        );
        let mut cells: Vec<(i32, i32, i32)> = blocks.iter().map(|(p, _)| *p).collect();
        cells.sort_unstable();
        cells.dedup();
        assert_eq!(cells.len(), blocks.len(), "duplicate enderskog design cell");
    }

    #[test]
    fn spire_census_is_exact() {
        let blocks = spire_blocks();
        let count = |want: DesignBlock| blocks.iter().filter(|(_, b)| *b == want).count();
        assert_eq!(count(DesignBlock::EndStoneBrick), DESIGN_END_STONE_BRICKS);
        assert_eq!(count(DesignBlock::EndRod), DESIGN_END_RODS);
        assert_eq!(count(DesignBlock::Chest), DESIGN_SPIRE_CHESTS);
        assert_eq!(blocks.len(), 226, "221 + 4 + 1");
    }

    #[test]
    fn spire_fits_template_and_chest_sits_on_tip() {
        let blocks = spire_blocks();
        for ((x, y, z), _) in &blocks {
            assert!((0..SPIRE_TEMPLATE_SIZE[0]).contains(x), "x={x}");
            assert!((0..SPIRE_TEMPLATE_SIZE[1]).contains(y), "y={y}");
            assert!((0..SPIRE_TEMPLATE_SIZE[2]).contains(z), "z={z}");
        }
        assert!(
            blocks.contains(&((3, 16, 3), DesignBlock::Chest)),
            "chest on the spire tip"
        );
        assert!(
            blocks.contains(&((3, 15, 3), DesignBlock::EndStoneBrick)),
            "chest sits on the tapering tip"
        );
        let mut cells: Vec<(i32, i32, i32)> = blocks.iter().map(|(p, _)| *p).collect();
        cells.sort_unstable();
        cells.dedup();
        assert_eq!(cells.len(), blocks.len(), "duplicate spire design cell");
    }

    #[test]
    fn spire_ids_are_the_generated_names() {
        assert_eq!(SPIRE_LOOT_TABLE, "mes:ender_spire_treasure");
        assert_eq!(SPIRE_TEMPLATE_LOC, "mes:ender_spire");
        assert_eq!(SPIRE_START_POOL, "mes:ender_spire_start_pool");
        assert_eq!(
            DesignBlock::EndStoneBrick.id(),
            "minecraft:end_stone_bricks"
        );
        assert_eq!(DesignBlock::EndRod.id(), "minecraft:end_rod");
    }

    #[test]
    fn spikes_census_is_exact() {
        let blocks = spikes_blocks();
        let count = |want: DesignBlock| blocks.iter().filter(|(_, b)| *b == want).count();
        assert_eq!(count(DesignBlock::PurpurBlock), DESIGN_PURPUR_BLOCK);
        assert_eq!(count(DesignBlock::PurpurPillar), DESIGN_PURPUR_PILLAR);
        assert_eq!(count(DesignBlock::Chest), DESIGN_SPIKES_CHESTS);
        assert_eq!(blocks.len(), 199, "192 + 6 + 1");
    }

    #[test]
    fn spikes_fits_template_and_chest_sits_on_central_tip() {
        let blocks = spikes_blocks();
        for ((x, y, z), _) in &blocks {
            assert!((0..SPIKES_TEMPLATE_SIZE[0]).contains(x), "x={x}");
            assert!((0..SPIKES_TEMPLATE_SIZE[1]).contains(y), "y={y}");
            assert!((0..SPIKES_TEMPLATE_SIZE[2]).contains(z), "z={z}");
        }
        assert!(
            blocks.contains(&((6, 9, 6), DesignBlock::Chest)),
            "chest on the central spike tip"
        );
        assert!(
            blocks.contains(&((6, 8, 6), DesignBlock::PurpurPillar)),
            "chest sits on the central pillar tip"
        );
        let mut cells: Vec<(i32, i32, i32)> = blocks.iter().map(|(p, _)| *p).collect();
        cells.sort_unstable();
        cells.dedup();
        assert_eq!(cells.len(), blocks.len(), "duplicate spikes design cell");
    }

    #[test]
    fn spikes_ids_are_the_generated_names() {
        assert_eq!(SPIKES_LOOT_TABLE, "mes:enderpin_spikes_treasure");
        assert_eq!(SPIKES_TEMPLATE_LOC, "mes:enderpin_spikes");
        assert_eq!(SPIKES_START_POOL, "mes:enderpin_spikes_start_pool");
        assert_eq!(DesignBlock::PurpurBlock.id(), "minecraft:purpur_block");
        assert_eq!(DesignBlock::PurpurPillar.id(), "minecraft:purpur_pillar");
    }

    #[test]
    fn design_census_is_exact() {
        let blocks = design_blocks();
        let count = |want: DesignBlock| blocks.iter().filter(|(_, b)| *b == want).count();
        assert_eq!(
            count(DesignBlock::GildedBlackstone),
            DESIGN_GILDED_BLACKSTONE
        );
        assert_eq!(count(DesignBlock::CryingObsidian), DESIGN_CRYING_OBSIDIAN);
        assert_eq!(count(DesignBlock::Chest), DESIGN_CHESTS);
        assert_eq!(blocks.len(), 126, "116 + 9 + 1");
    }

    #[test]
    fn design_fits_template_and_chest_sits_on_top() {
        let blocks = design_blocks();
        for ((x, y, z), _) in &blocks {
            assert!((0..TEMPLATE_SIZE[0]).contains(x), "x={x}");
            assert!((0..TEMPLATE_SIZE[1]).contains(y), "y={y}");
            assert!((0..TEMPLATE_SIZE[2]).contains(z), "z={z}");
        }
        assert!(
            blocks.contains(&((4, 5, 4), DesignBlock::Chest)),
            "chest at top centre"
        );
        assert!(
            blocks.contains(&((4, 4, 4), DesignBlock::GildedBlackstone)),
            "chest sits on the meteorite top"
        );
        // No two blocks share a cell.
        let mut cells: Vec<(i32, i32, i32)> = blocks.iter().map(|(p, _)| *p).collect();
        cells.sort_unstable();
        cells.dedup();
        assert_eq!(cells.len(), blocks.len(), "duplicate design cell");
    }

    #[test]
    fn ids_are_the_generated_names() {
        assert_eq!(LOOT_TABLE, "mes:astral_meteorite_treasure");
        assert_eq!(TEMPLATE_LOC, "mes:astral_meteorite");
        assert_eq!(START_POOL, "mes:astral_meteorite_start_pool");
        assert_eq!(DesignBlock::Chest.id(), "minecraft:chest");
    }
}
