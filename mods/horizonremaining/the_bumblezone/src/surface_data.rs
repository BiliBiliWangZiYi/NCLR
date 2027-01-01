//! The jar's surface rule, compiled to a flat node list by
//! `tools/gen_surface_data.py` from `tools/surface_contract.json` (values only;
//! no jar byte). Test-only: the game applies the authored 26.3 material rule;
//! this mirror pins its semantics in the unit tests.
//! Do not edit by hand: `python3 tools/gen_surface_data.py --check` is the gate.

/// One material condition, in the 26.3 shape.
#[rustfmt::skip]
pub enum Condition {
    /// `minecraft:biome`: the position is one of these biomes.
    Biome(&'static [&'static str]),
    /// `minecraft:y_above`.
    YAbove {
        /// The anchor resolved against the level's min_y 0 (the jar uses
        /// `above_bottom` only).
        anchor: i32,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    /// `minecraft:stone_depth`.
    StoneDepth {
        offset: i32,
        add_surface_depth: bool,
        secondary_depth_range: i32,
        ceiling: bool,
    },
    /// `minecraft:not`: the index of the inverted condition in `CONDITIONS`.
    Not(usize),
}

/// One material rule node; children are indices into `NODES`.
#[rustfmt::skip]
pub enum Node {
    Block(&'static str),
    Sequence(&'static [usize]),
    Condition { condition: usize, then_run: usize },
}

/// Every condition in the rule, in post-order.
#[rustfmt::skip]
pub const CONDITIONS: &[Condition] = &[
    Condition::YAbove { anchor: 100, surface_depth_multiplier: 0, add_stone_depth: false },
    Condition::Biome(&["the_bumblezone:bumbling_beepartments"]),
    Condition::StoneDepth { offset: 0, add_surface_depth: true, secondary_depth_range: 4, ceiling: true },
    Condition::YAbove { anchor: 150, surface_depth_multiplier: 0, add_stone_depth: false },
    Condition::Not(3),
    Condition::Biome(&["the_bumblezone:hive_pillar", "the_bumblezone:hive_wall", "the_bumblezone:sugar_water_floor", "the_bumblezone:pollinated_fields", "the_bumblezone:pollinated_pillar", "the_bumblezone:howling_constructs"]),
    Condition::YAbove { anchor: 40, surface_depth_multiplier: 2, add_stone_depth: true },
    Condition::Not(6),
    Condition::StoneDepth { offset: 0, add_surface_depth: true, secondary_depth_range: 0, ceiling: false },
    Condition::StoneDepth { offset: 0, add_surface_depth: true, secondary_depth_range: 0, ceiling: false },
    Condition::Biome(&["the_bumblezone:crystal_canyon"]),
    Condition::YAbove { anchor: 41, surface_depth_multiplier: 0, add_stone_depth: true },
    Condition::Not(11),
    Condition::StoneDepth { offset: 0, add_surface_depth: true, secondary_depth_range: 0, ceiling: false },
    Condition::StoneDepth { offset: 0, add_surface_depth: true, secondary_depth_range: 4, ceiling: false },
    Condition::Biome(&["the_bumblezone:bumbling_beepartments"]),
    Condition::StoneDepth { offset: 0, add_surface_depth: true, secondary_depth_range: 4, ceiling: false },
    Condition::Biome(&["the_bumblezone:floral_meadow"]),
    Condition::YAbove { anchor: 40, surface_depth_multiplier: 0, add_stone_depth: true },
    Condition::Not(18),
    Condition::StoneDepth { offset: 0, add_surface_depth: true, secondary_depth_range: 0, ceiling: false },
    Condition::StoneDepth { offset: 0, add_surface_depth: false, secondary_depth_range: 0, ceiling: false },
    Condition::YAbove { anchor: 60, surface_depth_multiplier: 0, add_stone_depth: true },
    Condition::Not(22),
    Condition::StoneDepth { offset: 0, add_surface_depth: true, secondary_depth_range: 6, ceiling: false },
];

/// Every rule node, in post-order.
#[rustfmt::skip]
pub const NODES: &[Node] = &[
    Node::Block("the_bumblezone:filled_porous_honeycomb_block"),
    Node::Condition { condition: 2, then_run: 0 },
    Node::Sequence(&[1]),
    Node::Condition { condition: 1, then_run: 2 },
    Node::Sequence(&[3]),
    Node::Condition { condition: 0, then_run: 4 },
    Node::Block("the_bumblezone:filled_porous_honeycomb_block"),
    Node::Condition { condition: 8, then_run: 6 },
    Node::Condition { condition: 7, then_run: 7 },
    Node::Block("the_bumblezone:porous_honeycomb_block"),
    Node::Condition { condition: 9, then_run: 9 },
    Node::Block("minecraft:honeycomb_block"),
    Node::Sequence(&[8, 10, 11]),
    Node::Condition { condition: 5, then_run: 12 },
    Node::Block("the_bumblezone:carvable_wax[carving=wavy]"),
    Node::Condition { condition: 13, then_run: 14 },
    Node::Condition { condition: 12, then_run: 15 },
    Node::Block("the_bumblezone:carvable_wax"),
    Node::Condition { condition: 14, then_run: 17 },
    Node::Block("minecraft:honeycomb_block"),
    Node::Sequence(&[16, 18, 19]),
    Node::Condition { condition: 10, then_run: 20 },
    Node::Block("the_bumblezone:beehive_beeswax"),
    Node::Condition { condition: 16, then_run: 22 },
    Node::Block("minecraft:honeycomb_block"),
    Node::Sequence(&[23, 24]),
    Node::Condition { condition: 15, then_run: 25 },
    Node::Block("minecraft:dirt"),
    Node::Condition { condition: 20, then_run: 27 },
    Node::Condition { condition: 19, then_run: 28 },
    Node::Block("minecraft:grass_block[snowy=false]"),
    Node::Condition { condition: 21, then_run: 30 },
    Node::Block("minecraft:dirt"),
    Node::Condition { condition: 24, then_run: 32 },
    Node::Condition { condition: 23, then_run: 33 },
    Node::Block("minecraft:honeycomb_block"),
    Node::Sequence(&[29, 31, 34, 35]),
    Node::Condition { condition: 17, then_run: 36 },
    Node::Sequence(&[13, 21, 26, 37]),
    Node::Condition { condition: 4, then_run: 38 },
    Node::Sequence(&[5, 39]),
];

/// The rule's root node index.
pub const ROOT: usize = 40;
