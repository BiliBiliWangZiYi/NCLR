//! Pure-Rust Excavator mineral vein system for Immersive Engineering.
//!
//! All 23 vein IDs, weights, fail chances, biome predicates, and ore compositions match
//! `ImmersiveEngineering-1.21.1-12.4.2-194.jar` (`data/immersiveengineering/recipe/mineral/`).
//! Zero Horizon types — unit-tested directly in `tests/logic`.

use std::collections::BTreeMap;

/// Maximum excavator operations per chunk vein before full depletion.
pub const MAX_VEIN_OPERATIONS: u32 = 38_400;

/// Dimension tag filter for a mineral vein.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VeinDimension {
    Overworld,
    Nether,
    End,
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MineralOre {
    pub id: &'static str,
    pub chance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MineralVein {
    pub id: &'static str,
    pub label: &'static str,
    pub weight: u32,
    pub fail_chance: f32,
    pub dimension: VeinDimension,
    pub biome_tag: Option<&'static str>,
    pub ores: &'static [MineralOre],
}

/// Exact 23 mineral mixes from `ImmersiveEngineering-1.21.1-12.4.2-194.jar`.
pub const MINERAL_VEINS: &[MineralVein] = &[
    MineralVein {
        id: "immersiveengineering:alluvial_sift",
        label: "Alluvial Sift",
        weight: 15,
        fail_chance: 0.20,
        dimension: VeinDimension::Overworld,
        biome_tag: Some("minecraft:is_river"),
        ores: &[
            MineralOre { id: "c:gems/diamond", chance: 0.20 },
            MineralOre { id: "minecraft:clay", chance: 0.40 },
            MineralOre { id: "minecraft:sand", chance: 0.40 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:amethyst_crevasse",
        label: "Amethyst Crevasse",
        weight: 10,
        fail_chance: 0.10,
        dimension: VeinDimension::Overworld,
        biome_tag: None,
        ores: &[
            MineralOre { id: "minecraft:amethyst_block", chance: 0.40 },
            MineralOre { id: "minecraft:calcite", chance: 0.30 },
            MineralOre { id: "minecraft:smooth_basalt", chance: 0.30 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:ancient_debris",
        label: "Ancient Debris",
        weight: 8,
        fail_chance: 0.50,
        dimension: VeinDimension::Nether,
        biome_tag: None,
        ores: &[
            MineralOre { id: "minecraft:polished_blackstone_bricks", chance: 0.40 },
            MineralOre { id: "minecraft:polished_blackstone", chance: 0.30 },
            MineralOre { id: "minecraft:ancient_debris", chance: 0.20 },
            MineralOre { id: "minecraft:gilded_blackstone", chance: 0.10 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:ancient_seabed",
        label: "Ancient Seabed",
        weight: 15,
        fail_chance: 0.05,
        dimension: VeinDimension::Overworld,
        biome_tag: Some("immersiveengineering:generate_ancient_seabed"),
        ores: &[
            MineralOre { id: "minecraft:calcite", chance: 0.65 },
            MineralOre { id: "minecraft:dripstone_block", chance: 0.30 },
            MineralOre { id: "minecraft:bone_block", chance: 0.05 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:auricupride",
        label: "Auricupride",
        weight: 20,
        fail_chance: 0.10,
        dimension: VeinDimension::Overworld,
        biome_tag: None,
        ores: &[
            MineralOre { id: "c:ores/copper", chance: 0.70 },
            MineralOre { id: "c:ores/gold", chance: 0.30 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:banded_iron",
        label: "Banded Iron",
        weight: 25,
        fail_chance: 0.05,
        dimension: VeinDimension::Overworld,
        biome_tag: None,
        ores: &[
            MineralOre { id: "c:ores/iron", chance: 0.80 },
            MineralOre { id: "minecraft:dripstone_block", chance: 0.20 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:beryl",
        label: "Beryl",
        weight: 15,
        fail_chance: 0.20,
        dimension: VeinDimension::Overworld,
        biome_tag: Some("minecraft:is_mountain"),
        ores: &[
            MineralOre { id: "c:ores/emerald", chance: 0.30 },
            MineralOre { id: "minecraft:prismarine", chance: 0.70 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:bituminous_coal",
        label: "Bituminous Coal",
        weight: 25,
        fail_chance: 0.05,
        dimension: VeinDimension::Overworld,
        biome_tag: None,
        ores: &[
            MineralOre { id: "c:ores/coal", chance: 0.80 },
            MineralOre { id: "c:dusts/sulfur", chance: 0.20 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:chalcopyrite",
        label: "Chalcopyrite",
        weight: 25,
        fail_chance: 0.05,
        dimension: VeinDimension::Overworld,
        biome_tag: Some("minecraft:is_mountain"),
        ores: &[
            MineralOre { id: "c:ores/iron", chance: 0.50 },
            MineralOre { id: "c:ores/copper", chance: 0.45 },
            MineralOre { id: "c:dusts/sulfur", chance: 0.05 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:cinnabar",
        label: "Cinnabar",
        weight: 20,
        fail_chance: 0.10,
        dimension: VeinDimension::Overworld,
        biome_tag: None,
        ores: &[
            MineralOre { id: "c:ores/redstone", chance: 0.60 },
            MineralOre { id: "c:dusts/sulfur", chance: 0.40 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:cooled_lava_tube",
        label: "Cooled Lava Tube",
        weight: 15,
        fail_chance: 0.05,
        dimension: VeinDimension::Nether,
        biome_tag: None,
        ores: &[
            MineralOre { id: "minecraft:magma_block", chance: 0.50 },
            MineralOre { id: "minecraft:smooth_basalt", chance: 0.30 },
            MineralOre { id: "minecraft:obsidian", chance: 0.20 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:galena",
        label: "Galena",
        weight: 20,
        fail_chance: 0.05,
        dimension: VeinDimension::Overworld,
        biome_tag: None,
        ores: &[
            MineralOre { id: "c:ores/lead", chance: 0.40 },
            MineralOre { id: "c:ores/silver", chance: 0.25 },
            MineralOre { id: "c:ores/gold", chance: 0.25 },
            MineralOre { id: "c:dusts/sulfur", chance: 0.10 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:hardened_clay_pan",
        label: "Hardened Clay Pan",
        weight: 15,
        fail_chance: 0.05,
        dimension: VeinDimension::Overworld,
        biome_tag: Some("immersiveengineering:generate_hardened_clay_pan"),
        ores: &[
            MineralOre { id: "minecraft:terracotta", chance: 0.60 },
            MineralOre { id: "minecraft:red_sandstone", chance: 0.30 },
            MineralOre { id: "minecraft:red_sand", chance: 0.10 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:igneous_rock",
        label: "Igneous Rock",
        weight: 25,
        fail_chance: 0.05,
        dimension: VeinDimension::Overworld,
        biome_tag: None,
        ores: &[
            MineralOre { id: "minecraft:granite", chance: 0.30 },
            MineralOre { id: "minecraft:diorite", chance: 0.30 },
            MineralOre { id: "minecraft:andesite", chance: 0.30 },
            MineralOre { id: "minecraft:obsidian", chance: 0.10 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:laterite",
        label: "Laterite",
        weight: 20,
        fail_chance: 0.05,
        dimension: VeinDimension::Overworld,
        biome_tag: None,
        ores: &[
            MineralOre { id: "c:ores/aluminum", chance: 0.60 },
            MineralOre { id: "c:ores/iron", chance: 0.30 },
            MineralOre { id: "c:ores/nickel", chance: 0.10 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:lazulitic_intrusion",
        label: "Lazulitic Intrusion",
        weight: 15,
        fail_chance: 0.10,
        dimension: VeinDimension::Overworld,
        biome_tag: None,
        ores: &[
            MineralOre { id: "c:ores/lapis", chance: 0.75 },
            MineralOre { id: "c:ores/gold", chance: 0.15 },
            MineralOre { id: "c:dusts/sulfur", chance: 0.10 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:mephitic_quarzite",
        label: "Mephitic Quartzite",
        weight: 20,
        fail_chance: 0.15,
        dimension: VeinDimension::Nether,
        biome_tag: None,
        ores: &[
            MineralOre { id: "minecraft:nether_quartz_ore", chance: 0.60 },
            MineralOre { id: "minecraft:nether_gold_ore", chance: 0.20 },
            MineralOre { id: "c:dusts/sulfur", chance: 0.20 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:nether_silt",
        label: "Nether Silt",
        weight: 15,
        fail_chance: 0.05,
        dimension: VeinDimension::Nether,
        biome_tag: None,
        ores: &[
            MineralOre { id: "minecraft:soul_soil", chance: 0.50 },
            MineralOre { id: "minecraft:soul_sand", chance: 0.30 },
            MineralOre { id: "minecraft:gravel", chance: 0.20 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:pentlandite",
        label: "Pentlandite",
        weight: 15,
        fail_chance: 0.10,
        dimension: VeinDimension::Overworld,
        biome_tag: None,
        ores: &[
            MineralOre { id: "c:ores/nickel", chance: 0.65 },
            MineralOre { id: "c:ores/iron", chance: 0.25 },
            MineralOre { id: "c:dusts/sulfur", chance: 0.10 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:rich_auricupride",
        label: "Rich Auricupride",
        weight: 20,
        fail_chance: 0.10,
        dimension: VeinDimension::Overworld,
        biome_tag: Some("minecraft:is_badlands"),
        ores: &[
            MineralOre { id: "c:ores/gold", chance: 0.60 },
            MineralOre { id: "c:ores/copper", chance: 0.40 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:silt",
        label: "Silt",
        weight: 25,
        fail_chance: 0.20,
        dimension: VeinDimension::Overworld,
        biome_tag: Some("minecraft:is_river"),
        ores: &[
            MineralOre { id: "minecraft:clay", chance: 0.60 },
            MineralOre { id: "minecraft:sand", chance: 0.40 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:uraninite",
        label: "Uraninite",
        weight: 15,
        fail_chance: 0.15,
        dimension: VeinDimension::Overworld,
        biome_tag: Some("minecraft:is_badlands"),
        ores: &[
            MineralOre { id: "c:ores/uranium", chance: 0.60 },
            MineralOre { id: "c:ores/lead", chance: 0.40 },
        ],
    },
    MineralVein {
        id: "immersiveengineering:wolframite",
        label: "Wolframite",
        weight: 5,
        fail_chance: 0.15,
        dimension: VeinDimension::Overworld,
        biome_tag: None,
        ores: &[
            MineralOre { id: "c:ores/tungsten", chance: 0.70 },
            MineralOre { id: "c:ores/iron", chance: 0.30 },
        ],
    },
];

/// Find a mineral vein by full ID (`immersiveengineering:laterite`), short name (`laterite`),
/// or Horizon-canonicalized `minecraft:laterite` form.
pub fn find_mineral(id: &str) -> Option<&'static MineralVein> {
    let bare = id
        .strip_prefix("immersiveengineering:")
        .or_else(|| id.strip_prefix("minecraft:"))
        .unwrap_or(id);
    MINERAL_VEINS
        .iter()
        .find(|v| v.id == id || v.id.strip_prefix("immersiveengineering:") == Some(bare))
}

/// Deterministic splitmix64 hash for chunk vein generation.
fn hash_chunk(seed: u64, cx: i32, cz: i32) -> u64 {
    let mut z = seed
        .wrapping_add((cx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add((cz as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Classify a dimension ID into `VeinDimension`.
pub fn parse_dimension(dim: &str) -> VeinDimension {
    if dim.contains("nether") {
        VeinDimension::Nether
    } else if dim.contains("end") {
        VeinDimension::End
    } else {
        VeinDimension::Overworld
    }
}

/// Deterministically pick a mineral vein for `(world_seed, dimension, chunk_x, chunk_z)`.
pub fn vein_for_chunk(
    world_seed: u64,
    dim: &str,
    cx: i32,
    cz: i32,
) -> Option<&'static MineralVein> {
    let vd = parse_dimension(dim);
    let candidates: Vec<&'static MineralVein> = MINERAL_VEINS
        .iter()
        .filter(|v| (v.dimension == vd || v.dimension == VeinDimension::Any) && v.biome_tag.is_none())
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let total_weight: u32 = candidates.iter().map(|v| v.weight).sum();
    if total_weight == 0 {
        return None;
    }
    let h = hash_chunk(world_seed, cx, cz);
    // ~20% of chunks carry no mineral vein in IE.
    if h % 5 == 0 {
        return None;
    }
    let mut pick = ((h >> 8) % u64::from(total_weight)) as u32;
    for v in candidates {
        if pick < v.weight {
            return Some(v);
        }
        pick -= v.weight;
    }
    None
}

/// Per-chunk mineral override and depletion store (backing `/ie mineral *` and Core Sample Drill).
#[derive(Clone, Debug, Default)]
pub struct MineralStore {
    overrides: BTreeMap<(String, i32, i32), &'static str>,
    depletion: BTreeMap<(String, i32, i32), u32>,
}

impl MineralStore {
    pub fn get(
        &self,
        world_seed: u64,
        dim: &str,
        cx: i32,
        cz: i32,
    ) -> (Option<&'static MineralVein>, u32) {
        let key = (dim.to_string(), cx, cz);
        let vein = if let Some(&ov) = self.overrides.get(&key) {
            find_mineral(ov)
        } else {
            vein_for_chunk(world_seed, dim, cx, cz)
        };
        let depl = self.depletion.get(&key).copied().unwrap_or(0);
        (vein, depl)
    }

    pub fn put(
        &mut self,
        dim: &str,
        cx: i32,
        cz: i32,
        mineral_id: &str,
    ) -> Result<&'static MineralVein, &'static str> {
        let vein = find_mineral(mineral_id).ok_or("Unknown mineral vein ID")?;
        let key = (dim.to_string(), cx, cz);
        self.overrides.insert(key.clone(), vein.id);
        self.depletion.entry(key).or_insert(0);
        Ok(vein)
    }

    pub fn set_depletion(&mut self, dim: &str, cx: i32, cz: i32, amount: u32) {
        let key = (dim.to_string(), cx, cz);
        self.depletion.insert(key, amount.min(MAX_VEIN_OPERATIONS));
    }

    pub fn remaining_fraction(&self, dim: &str, cx: i32, cz: i32) -> f64 {
        let depl = self.depletion.get(&(dim.to_string(), cx, cz)).copied().unwrap_or(0);
        let left = MAX_VEIN_OPERATIONS.saturating_sub(depl);
        f64::from(left) / f64::from(MAX_VEIN_OPERATIONS)
    }
}
