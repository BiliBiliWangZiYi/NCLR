//! The jar's biome tag membership, compiled by `tools/gen_biome_tags.py` from
//! `tools/biome_contract.json` (values only; no jar byte).
//! Do not edit by hand: `python3 tools/gen_biome_tags.py --check` is the gate.

pub struct BiomeTag {
    pub tag: &'static str,
    pub members: &'static [&'static str],
}

/// Each carried tag's members in the jar's order, sorted by tag id. Generated,
/// so rustfmt skips the table instead of re-flowing it on every regeneration.
#[rustfmt::skip]
pub const BIOME_TAGS: &[BiomeTag] = &[
    BiomeTag { tag: "the_bumblezone:blob_biomes", members: &["the_bumblezone:crystal_canyon", "the_bumblezone:hive_pillar"] },
    BiomeTag { tag: "the_bumblezone:crystal_canyon", members: &["the_bumblezone:crystal_canyon"] },
    BiomeTag { tag: "the_bumblezone:pillars", members: &["the_bumblezone:hive_pillar", "the_bumblezone:pollinated_pillar"] },
    BiomeTag { tag: "the_bumblezone:pollinated", members: &["the_bumblezone:pollinated_pillar", "the_bumblezone:pollinated_fields"] },
    BiomeTag { tag: "the_bumblezone:rare_blob_biomes", members: &["the_bumblezone:floral_meadow", "the_bumblezone:howling_constructs", "the_bumblezone:bumbling_beepartments"] },
    BiomeTag { tag: "the_bumblezone:regular", members: &["the_bumblezone:hive_pillar", "the_bumblezone:hive_wall", "the_bumblezone:floral_meadow"] },
    BiomeTag { tag: "the_bumblezone:sugar_water", members: &["the_bumblezone:sugar_water_floor"] },
    BiomeTag { tag: "the_bumblezone:the_bumblezone", members: &["the_bumblezone:hive_pillar", "the_bumblezone:hive_wall", "the_bumblezone:pollinated_fields", "the_bumblezone:pollinated_pillar", "the_bumblezone:sugar_water_floor", "the_bumblezone:crystal_canyon", "the_bumblezone:floral_meadow", "the_bumblezone:howling_constructs", "the_bumblezone:bumbling_beepartments"] },
];
