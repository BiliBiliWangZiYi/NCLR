//! Pure domain rules and material catalog for AllTheOres (`alltheores`).
//!
//! Zero Horizon types live here so every rule, color, ore-gen parameter, hammer
//! durability calculation, fluid interaction, and command response can be unit
//! tested directly in `tests/logic`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "alltheores";

/// Hardness and explosion resistance of every AllTheOres ore block (`OreBlock*.properties`).
pub const ORE_HARDNESS: f32 = 3.0;
pub const ORE_EXPLOSION_RESISTANCE: f32 = 3.0;

/// Experience drop range of every AllTheOres ore block (`OreBlock(0, 7, ...)`).
pub const ORE_XP_MIN: i32 = 0;
pub const ORE_XP_MAX: i32 = 7;

/// Hardness / resistance of metal, alloy, gem, dust, and raw storage blocks.
pub const STORAGE_BLOCK_HARDNESS: f32 = 5.0;
pub const STORAGE_BLOCK_RESISTANCE: f32 = 6.0;

/// Fire duration (ticks) applied by `MoltenBlock.entityInside` (`setRemainingFireTicks(100)`).
pub const MOLTEN_FIRE_TICKS: i32 = 100;

/// Emitted light level for every molten metal fluid (`FluidType.Properties.lightLevel(15)`).
pub const MOLTEN_LIGHT_LEVEL: u8 = 15;

/// Fluid drop-off per block flowed (`BaseFlowingFluid.Properties.levelDecreasePerBlock(2)`).
pub const MOLTEN_DROP_OFF: i32 = 2;

/// Flow tick delay for molten metal fluids (lava-like viscosity).
pub const MOLTEN_TICK_DELAY: i32 = 30;

/// Slope search distance for molten metal fluids.
pub const MOLTEN_SLOPE_FIND_DISTANCE: i32 = 2;

/// Standard raw-block replacement chances inside ingot ore veins (`ATOConfiguredFeatureProvider`).
pub const RAW_BLOCK_CHANCE_STONE: f64 = 0.005;
pub const RAW_BLOCK_CHANCE_DEEPSLATE: f64 = 0.03;
pub const RAW_BLOCK_CHANCE_NETHER: f64 = 0.01;
pub const RAW_BLOCK_CHANCE_END: f64 = 0.01;

/// Tool tier required to harvest an ore (and corresponding raw block).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MiningTier {
    Stone,
    Iron,
    Diamond,
}

impl MiningTier {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stone => "stone",
            Self::Iron => "iron",
            Self::Diamond => "diamond",
        }
    }

    pub const fn tag_id(self) -> &'static str {
        match self {
            Self::Stone => "minecraft:needs_stone_tool",
            Self::Iron => "minecraft:needs_iron_tool",
            Self::Diamond => "minecraft:needs_diamond_tool",
        }
    }
}

/// Host stone variant for each ore material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OreVariant {
    Stone,
    Deepslate,
    Nether,
    End,
    Other,
}

impl OreVariant {
    pub const ALL: [Self; 5] = [
        Self::Stone,
        Self::Deepslate,
        Self::Nether,
        Self::End,
        Self::Other,
    ];

    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Stone => "",
            Self::Deepslate => "deepslate_",
            Self::Nether => "nether_",
            Self::End => "end_",
            Self::Other => "other_",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Stone => "Overworld Stone",
            Self::Deepslate => "Overworld Deepslate",
            Self::Nether => "Nether",
            Self::End => "The End",
            Self::Other => "The Other (Ancient Stone)",
        }
    }

    pub const fn template_block(self) -> &'static str {
        match self {
            Self::Stone => "minecraft:iron_ore",
            Self::Deepslate => "minecraft:deepslate_iron_ore",
            Self::Nether => "minecraft:nether_gold_ore",
            Self::End => "minecraft:end_stone",
            Self::Other => "minecraft:iron_ore",
        }
    }

    /// Sound block ID (real vanilla block ID, never a sound-group name).
    pub const fn sound_block(self) -> &'static str {
        match self {
            Self::Stone | Self::End | Self::Other => "minecraft:stone",
            Self::Deepslate => "minecraft:deepslate",
            Self::Nether => "minecraft:netherrack",
        }
    }

    pub fn block_path(self, material: &str) -> String {
        format!("{}{}_ore", self.prefix(), material)
    }

    pub fn block_id(self, material: &str) -> String {
        format!("{MOD_ID}:{}", self.block_path(material))
    }
}

/// Worldgen parameters for an ore material (exact values from `ATORegistry`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OreGenSpec {
    pub name: &'static str,
    pub tier: MiningTier,
    pub vein_size: i32,
    pub min_y: i32,
    pub max_y: i32,
    pub count: i32,
    pub has_raw_block: bool,
    pub drop_kind: OreDropKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OreDropKind {
    Raw,
    Gem,
    Dust,
}

/// Ingot ore material with molten fluid color and worldgen settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IngotMaterial {
    pub name: &'static str,
    pub fluid_color: u32,
    pub tier: MiningTier,
    pub vein_size: i32,
    pub min_y: i32,
    pub max_y: i32,
    pub count: i32,
}

/// Alloy material with molten fluid color (no worldgen ore).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlloyMaterial {
    pub name: &'static str,
    pub fluid_color: u32,
}

/// Vanilla metal that receives molten fluid + processing items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VanillaFluidMaterial {
    pub name: &'static str,
    pub fluid_color: u32,
    pub storage_block: &'static str,
    pub raw_block: Option<&'static str>,
}

/// Ore Hammer item specification (`ATORegistry.*_ORE_HAMMER`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OreHammerSpec {
    pub path: &'static str,
    pub id: &'static str,
    pub max_damage: u32,
}

/// Result of using an Ore Hammer in a crafting grid (`OreHammer.getCraftingRemainingItem`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HammerCraftResult {
    /// Not an AllTheOres ore hammer; leave data remainder untouched.
    NotAHammer,
    /// Hammer survives with this incremented damage value.
    Damaged(u32),
    /// Hammer reached max damage and breaks (no remainder).
    Broken,
}

/// All 10 modded ingot ore sets (exact order and values from `ATORegistry`).
pub const INGOT_MATERIALS: [IngotMaterial; 10] = [
    IngotMaterial { name: "aluminum", fluid_color: 0xFFE3_E3E3, tier: MiningTier::Stone,   vein_size: 24, min_y: -64, max_y: 320, count: 4 },
    IngotMaterial { name: "lead",     fluid_color: 0xFF7C_8CC6, tier: MiningTier::Stone,   vein_size: 24, min_y: -64, max_y:  56, count: 3 },
    IngotMaterial { name: "nickel",   fluid_color: 0xFFA9_A984, tier: MiningTier::Iron,    vein_size: 24, min_y: -64, max_y:  56, count: 3 },
    IngotMaterial { name: "osmium",   fluid_color: 0xFFC0_C9DD, tier: MiningTier::Diamond, vein_size: 24, min_y: -64, max_y:  56, count: 3 },
    IngotMaterial { name: "platinum", fluid_color: 0xFFB5_B5FF, tier: MiningTier::Diamond, vein_size: 24, min_y: -64, max_y:  36, count: 1 },
    IngotMaterial { name: "silver",   fluid_color: 0xFFA4_E0E7, tier: MiningTier::Stone,   vein_size: 24, min_y: -64, max_y:  56, count: 3 },
    IngotMaterial { name: "tin",      fluid_color: 0xFF78_7878, tier: MiningTier::Stone,   vein_size: 24, min_y: -64, max_y: 196, count: 4 },
    IngotMaterial { name: "uranium",  fluid_color: 0xFF7E_E778, tier: MiningTier::Iron,    vein_size: 24, min_y: -64, max_y:  16, count: 2 },
    IngotMaterial { name: "zinc",     fluid_color: 0xFFB5_B5B5, tier: MiningTier::Stone,   vein_size: 24, min_y: -64, max_y: 126, count: 3 },
    IngotMaterial { name: "iridium",  fluid_color: 0xFFC0_C0C0, tier: MiningTier::Diamond, vein_size: 10, min_y: -64, max_y:  32, count: 4 },
];

/// All 9 alloy sets (exact order and colors from `ATORegistry`).
pub const ALLOY_MATERIALS: [AlloyMaterial; 9] = [
    AlloyMaterial { name: "steel",      fluid_color: 0xFF69_6969 },
    AlloyMaterial { name: "invar",      fluid_color: 0xFFCF_CFCF },
    AlloyMaterial { name: "electrum",   fluid_color: 0xFFEF_E5B2 },
    AlloyMaterial { name: "bronze",     fluid_color: 0xFFD9_8A3D },
    AlloyMaterial { name: "brass",      fluid_color: 0xFFF4_BA45 },
    AlloyMaterial { name: "enderium",   fluid_color: 0xFF0E_6464 },
    AlloyMaterial { name: "lumium",     fluid_color: 0xFFFF_DA7E },
    AlloyMaterial { name: "signalum",   fluid_color: 0xFFDB_7F15 },
    AlloyMaterial { name: "constantan", fluid_color: 0xFFDA_B38E },
];

/// All 5 gem ore sets (exact order and worldgen values from `ATORegistry`).
pub const GEM_MATERIALS: [OreGenSpec; 5] = [
    OreGenSpec { name: "ruby",     tier: MiningTier::Stone, vein_size:  7, min_y: -64, max_y: 228, count: 3, has_raw_block: false, drop_kind: OreDropKind::Gem },
    OreGenSpec { name: "peridot",  tier: MiningTier::Stone, vein_size:  7, min_y: -64, max_y: 196, count: 3, has_raw_block: false, drop_kind: OreDropKind::Gem },
    OreGenSpec { name: "sapphire", tier: MiningTier::Stone, vein_size:  7, min_y: -64, max_y: 296, count: 3, has_raw_block: false, drop_kind: OreDropKind::Gem },
    OreGenSpec { name: "cinnabar", tier: MiningTier::Iron,  vein_size: 27, min_y: -64, max_y: 228, count: 3, has_raw_block: false, drop_kind: OreDropKind::Gem },
    OreGenSpec { name: "fluorite", tier: MiningTier::Iron,  vein_size: 27, min_y: -64, max_y: 228, count: 3, has_raw_block: false, drop_kind: OreDropKind::Gem },
];

/// All 2 dust ore sets (exact order and worldgen values from `ATORegistry`).
pub const DUST_MATERIALS: [OreGenSpec; 2] = [
    OreGenSpec { name: "salt",   tier: MiningTier::Stone, vein_size: 27, min_y: -64, max_y: 228, count: 3, has_raw_block: false, drop_kind: OreDropKind::Dust },
    OreGenSpec { name: "sulfur", tier: MiningTier::Iron,  vein_size: 17, min_y: -64, max_y:  25, count: 1, has_raw_block: false, drop_kind: OreDropKind::Dust },
];

/// All 4 vanilla metals with molten fluid variants (`ATOFluidSet` via `VanillaIngotSet`/`VanillaDebrisSet`).
pub const VANILLA_FLUID_MATERIALS: [VanillaFluidMaterial; 4] = [
    VanillaFluidMaterial { name: "copper",    fluid_color: 0xFFC6_6740, storage_block: "minecraft:copper_block",    raw_block: Some("minecraft:raw_copper_block") },
    VanillaFluidMaterial { name: "iron",      fluid_color: 0xFFC4_9C6D, storage_block: "minecraft:iron_block",      raw_block: Some("minecraft:raw_iron_block") },
    VanillaFluidMaterial { name: "gold",      fluid_color: 0xFFE2_B928, storage_block: "minecraft:gold_block",      raw_block: Some("minecraft:raw_gold_block") },
    VanillaFluidMaterial { name: "netherite", fluid_color: 0xFF26_2626, storage_block: "minecraft:netherite_block", raw_block: None },
];

/// The 5 Ore Hammers with exact durabilities from `ATORegistry`.
pub const ORE_HAMMERS: [OreHammerSpec; 5] = [
    OreHammerSpec { path: "copper_ore_hammer",   id: "alltheores:copper_ore_hammer",   max_damage:  64 },
    OreHammerSpec { path: "iron_ore_hammer",     id: "alltheores:iron_ore_hammer",     max_damage:  96 },
    OreHammerSpec { path: "bronze_ore_hammer",   id: "alltheores:bronze_ore_hammer",   max_damage: 128 },
    OreHammerSpec { path: "invar_ore_hammer",    id: "alltheores:invar_ore_hammer",    max_damage: 192 },
    OreHammerSpec { path: "platinum_ore_hammer", id: "alltheores:platinum_ore_hammer", max_damage: 256 },
];

/// Biome tags receiving all 17 ore placed features (`data/alltheores/neoforge/biome_modifier/*`).
pub const ORE_BIOME_TAGS: [(&str, &str); 3] = [
    ("overworld", "#minecraft:is_overworld"),
    ("nether", "#minecraft:is_nether"),
    ("end", "#minecraft:is_end"),
];

/// Convert a signed 32-bit JVM ARGB int into an unsigned `0xAARRGGBB` color.
pub const fn argb_from_signed(signed: i32) -> u32 {
    signed as u32
}

/// Validate a Horizon identifier (`namespace:path` or bare path).
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Look up an Ore Hammer's max durability by full item id.
pub fn hammer_max_damage(item_id: &str) -> Option<u32> {
    ORE_HAMMERS
        .iter()
        .find(|h| h.id == item_id)
        .map(|h| h.max_damage)
}

/// Compute the crafting remainder of an Ore Hammer (`OreHammer.getCraftingRemainingItem`).
///
/// Each craft increments damage by 1; when `next_damage >= max_damage`, the hammer breaks
/// and leaves nothing behind (`HammerCraftResult::Broken`).
pub fn hammer_crafting_remainder(item_id: &str, current_damage: u32) -> HammerCraftResult {
    let Some(max_damage) = hammer_max_damage(item_id) else {
        return HammerCraftResult::NotAHammer;
    };
    let next = current_damage.saturating_add(1);
    if next >= max_damage {
        HammerCraftResult::Broken
    } else {
        HammerCraftResult::Damaged(next)
    }
}

/// All 17 ore generation specs (10 ingots + 5 gems + 2 dusts).
pub fn all_ore_specs() -> Vec<OreGenSpec> {
    let mut out = Vec::with_capacity(17);
    for m in INGOT_MATERIALS {
        out.push(OreGenSpec {
            name: m.name,
            tier: m.tier,
            vein_size: m.vein_size,
            min_y: m.min_y,
            max_y: m.max_y,
            count: m.count,
            has_raw_block: true,
            drop_kind: OreDropKind::Raw,
        });
    }
    out.extend_from_slice(&GEM_MATERIALS);
    out.extend_from_slice(&DUST_MATERIALS);
    out
}

/// Find an ore generation spec by material name (e.g. `"aluminum"`).
pub fn find_ore_spec(name: &str) -> Option<OreGenSpec> {
    all_ore_specs().into_iter().find(|s| s.name == name)
}

/// Parse an ore block or item id back to `(material, variant)`.
pub fn parse_ore_id(id: &str) -> Option<(OreGenSpec, OreVariant)> {
    let path = id.strip_prefix("alltheores:").unwrap_or(id);
    let stem = path.strip_suffix("_ore")?;
    for variant in [
        OreVariant::Deepslate,
        OreVariant::Nether,
        OreVariant::End,
        OreVariant::Other,
        OreVariant::Stone,
    ] {
        let prefix = variant.prefix();
        if let Some(mat) = stem.strip_prefix(prefix)
            && let Some(spec) = find_ore_spec(mat)
        {
            return Some((spec, variant));
        }
    }
    None
}

/// Clean-room tooltip lines for an AllTheOres ore block item.
pub fn ore_tooltip_lines(item_id: &str) -> Option<Vec<String>> {
    let (spec, variant) = parse_ore_id(item_id)?;
    Some(vec![
        format!("Spawns in: {}", variant.label()),
        format!(
            "Y: {} to {} | Vein: {} ({}/chunk)",
            spec.min_y, spec.max_y, spec.vein_size, spec.count
        ),
        format!("Requires: {} pickaxe or better", spec.tier.as_str()),
    ])
}

/// Metadata for a molten fluid block (`alltheores:molten_<name>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoltenFluidSpec {
    pub name: &'static str,
    pub block_id: String,
    pub bucket_id: String,
    pub flowing_id: String,
    pub color: u32,
    pub storage_block: String,
    pub raw_block: Option<String>,
}

/// All 23 molten metal fluids (10 ingots + 9 alloys + 4 vanilla metals).
pub fn all_molten_fluids() -> Vec<MoltenFluidSpec> {
    let mut out = Vec::with_capacity(23);
    for m in INGOT_MATERIALS {
        out.push(MoltenFluidSpec {
            name: m.name,
            block_id: format!("{MOD_ID}:molten_{}", m.name),
            bucket_id: format!("{MOD_ID}:molten_{}_bucket", m.name),
            flowing_id: format!("{MOD_ID}:flowing_molten_{}", m.name),
            color: m.fluid_color,
            storage_block: format!("{MOD_ID}:{}_block", m.name),
            raw_block: Some(format!("{MOD_ID}:raw_{}_block", m.name)),
        });
    }
    for m in ALLOY_MATERIALS {
        out.push(MoltenFluidSpec {
            name: m.name,
            block_id: format!("{MOD_ID}:molten_{}", m.name),
            bucket_id: format!("{MOD_ID}:molten_{}_bucket", m.name),
            flowing_id: format!("{MOD_ID}:flowing_molten_{}", m.name),
            color: m.fluid_color,
            storage_block: format!("{MOD_ID}:{}_block", m.name),
            raw_block: None,
        });
    }
    for m in VANILLA_FLUID_MATERIALS {
        out.push(MoltenFluidSpec {
            name: m.name,
            block_id: format!("{MOD_ID}:molten_{}", m.name),
            bucket_id: format!("{MOD_ID}:molten_{}_bucket", m.name),
            flowing_id: format!("{MOD_ID}:flowing_molten_{}", m.name),
            color: m.fluid_color,
            storage_block: m.storage_block.to_string(),
            raw_block: m.raw_block.map(str::to_string),
        });
    }
    out
}

/// Fire duration applied to entities inside a molten block (`None` for non-molten blocks).
pub fn molten_fire_ticks(block_id: &str) -> Option<i32> {
    if is_molten_block_id(block_id) {
        Some(MOLTEN_FIRE_TICKS)
    } else {
        None
    }
}

/// Whether `block_id` is one of the 23 AllTheOres molten metal blocks.
pub fn is_molten_block_id(block_id: &str) -> bool {
    let Some(rest) = block_id.strip_prefix("alltheores:molten_") else {
        return false;
    };
    !rest.ends_with("_bucket") && find_molten_fluid(rest).is_some()
}

/// Look up a molten fluid spec by material name (e.g. `"copper"` or `"steel"`).
pub fn find_molten_fluid(name: &str) -> Option<MoltenFluidSpec> {
    all_molten_fluids().into_iter().find(|f| f.name == name)
}

/// Exact `ATOFluidInteractionRegistry` rule for molten metal touching water or lava.
///
/// Upstream registers interactions for ingot sets and vanilla ingot sets:
/// - Touching **water**: source -> storage block, flowing -> `minecraft:cobblestone`
/// - Touching **lava**:  source -> `minecraft:obsidian`, flowing -> raw ore block
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdjacentLiquid {
    Water,
    Lava,
}

/// Determine the resulting block ID when `molten_block_id` meets an adjacent liquid.
pub fn molten_fluid_interaction(
    molten_block_id: &str,
    molten_is_source: bool,
    adjacent: AdjacentLiquid,
) -> Option<String> {
    let name = molten_block_id.strip_prefix("alltheores:molten_")?;
    let spec = find_molten_fluid(name)?;
    // Upstream registers fluid interactions for ATOIngotSet and VanillaIngotSet (those with raw blocks).
    let raw_block = spec.raw_block?;
    let target = match adjacent {
        AdjacentLiquid::Water => {
            if molten_is_source {
                spec.storage_block
            } else {
                "minecraft:cobblestone".to_string()
            }
        }
        AdjacentLiquid::Lava => {
            if molten_is_source {
                "minecraft:obsidian".to_string()
            } else {
                raw_block
            }
        }
    };
    Some(target)
}

/// Solid block declaration spec (all 85 ores + 36 storage/raw blocks = 121 blocks).
#[derive(Clone, Debug, PartialEq)]
pub struct BlockDeclSpec {
    pub id: String,
    pub template: &'static str,
    pub sound_block: &'static str,
    pub hardness: f32,
    pub resistance: f32,
    pub requires_tool: bool,
}

/// Generate all 121 solid block declarations (85 ore blocks + 36 storage/raw blocks).
pub fn all_solid_blocks() -> Vec<BlockDeclSpec> {
    let mut out = Vec::with_capacity(121);
    for spec in all_ore_specs() {
        for variant in OreVariant::ALL {
            out.push(BlockDeclSpec {
                id: variant.block_id(spec.name),
                template: variant.template_block(),
                sound_block: variant.sound_block(),
                hardness: ORE_HARDNESS,
                resistance: ORE_EXPLOSION_RESISTANCE,
                requires_tool: true,
            });
        }
    }
    for m in INGOT_MATERIALS {
        out.push(BlockDeclSpec {
            id: format!("{MOD_ID}:{}_block", m.name),
            template: "minecraft:iron_block",
            sound_block: "minecraft:iron_block",
            hardness: STORAGE_BLOCK_HARDNESS,
            resistance: STORAGE_BLOCK_RESISTANCE,
            requires_tool: true,
        });
        out.push(BlockDeclSpec {
            id: format!("{MOD_ID}:raw_{}_block", m.name),
            template: "minecraft:raw_iron_block",
            sound_block: "minecraft:stone",
            hardness: STORAGE_BLOCK_HARDNESS,
            resistance: STORAGE_BLOCK_RESISTANCE,
            requires_tool: true,
        });
    }
    for m in ALLOY_MATERIALS {
        out.push(BlockDeclSpec {
            id: format!("{MOD_ID}:{}_block", m.name),
            template: "minecraft:iron_block",
            sound_block: "minecraft:iron_block",
            hardness: STORAGE_BLOCK_HARDNESS,
            resistance: STORAGE_BLOCK_RESISTANCE,
            requires_tool: true,
        });
    }
    for m in GEM_MATERIALS {
        out.push(BlockDeclSpec {
            id: format!("{MOD_ID}:{}_block", m.name),
            template: "minecraft:emerald_block",
            sound_block: "minecraft:iron_block",
            hardness: STORAGE_BLOCK_HARDNESS,
            resistance: STORAGE_BLOCK_RESISTANCE,
            requires_tool: true,
        });
    }
    for m in DUST_MATERIALS {
        out.push(BlockDeclSpec {
            id: format!("{MOD_ID}:{}_block", m.name),
            template: "minecraft:iron_block",
            sound_block: "minecraft:stone",
            hardness: STORAGE_BLOCK_HARDNESS,
            resistance: STORAGE_BLOCK_RESISTANCE,
            requires_tool: true,
        });
    }
    out
}

/// Generate all 209 material item IDs (excluding block items, hammers, and buckets).
pub fn all_material_item_ids() -> Vec<String> {
    let mut out = Vec::with_capacity(209);
    for m in INGOT_MATERIALS {
        for suf in [
            "ingot", "nugget", "dust", "gear", "plate", "rod", "clump", "crystal", "shard",
        ] {
            out.push(format!("{MOD_ID}:{}_{suf}", m.name));
        }
        out.push(format!("{MOD_ID}:raw_{}", m.name));
        out.push(format!("{MOD_ID}:dirty_{}_dust", m.name));
    }
    for m in ALLOY_MATERIALS {
        for suf in ["ingot", "nugget", "dust", "gear", "plate", "rod"] {
            out.push(format!("{MOD_ID}:{}_{suf}", m.name));
        }
    }
    for m in GEM_MATERIALS {
        out.push(format!("{MOD_ID}:{}", m.name));
        out.push(format!("{MOD_ID}:{}_dust", m.name));
    }
    for m in DUST_MATERIALS {
        out.push(format!("{MOD_ID}:{}", m.name));
    }
    for name in ["copper", "iron", "gold"] {
        for suf in ["dust", "gear", "plate", "rod", "clump", "crystal", "shard"] {
            out.push(format!("{MOD_ID}:{name}_{suf}"));
        }
        out.push(format!("{MOD_ID}:dirty_{name}_dust"));
    }
    out.push(format!("{MOD_ID}:copper_nugget"));
    for name in ["diamond", "netherite"] {
        for suf in ["dust", "gear", "plate", "rod"] {
            out.push(format!("{MOD_ID}:{name}_{suf}"));
        }
    }
    out
}

/// All 51 biome modifier entries `(modifier_path, biome_tag, feature_id)`.
pub fn all_biome_modifiers() -> Vec<(String, &'static str, String)> {
    let mut out = Vec::with_capacity(51);
    for spec in all_ore_specs() {
        let feature = format!("{MOD_ID}:ore_{}_placed", spec.name);
        for (dim_name, biome_tag) in ORE_BIOME_TAGS {
            out.push((format!("{}_{dim_name}", spec.name), biome_tag, feature.clone()));
        }
    }
    out
}

/// Format the response text for `/alltheores ...` commands.
/// Returns `None` if `raw_command` does not belong to `/alltheores`.
pub fn handle_command_text(raw_command: &str) -> Option<String> {
    let trimmed = raw_command.trim().trim_start_matches('/');
    let mut parts = trimmed.split_whitespace();
    let root = parts.next()?;
    if root != MOD_ID {
        return None;
    }
    let sub = parts.next().unwrap_or("info");
    let reply = match sub {
        "info" => {
            let solid = all_solid_blocks().len();
            let fluids = all_molten_fluids().len();
            let materials = all_material_item_ids().len();
            let hammers = ORE_HAMMERS.len();
            let total_blocks = solid + fluids;
            let total_items = solid + fluids + hammers + materials;
            format!(
                "AllTheOres: {total_blocks} blocks ({} ores, {} storage, {fluids} molten), {total_items} items ({hammers} ore hammers, {materials} materials), 17 ore features (51 biome modifiers).",
                all_ore_specs().len() * OreVariant::ALL.len(),
                solid - all_ore_specs().len() * OreVariant::ALL.len(),
            )
        }
        "hammers" => {
            let list: Vec<String> = ORE_HAMMERS
                .iter()
                .map(|h| format!("{} ({} uses)", h.path, h.max_damage))
                .collect();
            format!("AllTheOres hammers: {}", list.join(", "))
        }
        "fluids" => {
            let list: Vec<&str> = all_molten_fluids().into_iter().map(|f| f.name).collect();
            format!("AllTheOres molten fluids ({}): {}", list.len(), list.join(", "))
        }
        "ore" => match parts.next() {
            Some(name) => match find_ore_spec(name) {
                Some(spec) => format!(
                    "AllTheOres ore '{name}': tier={}, Y={}..={}, vein={}, count={}/chunk, variants=5",
                    spec.tier.as_str(),
                    spec.min_y,
                    spec.max_y,
                    spec.vein_size,
                    spec.count
                ),
                None => format!(
                    "Unknown AllTheOres ore '{name}'. Available: aluminum, lead, nickel, osmium, platinum, silver, tin, uranium, zinc, iridium, ruby, peridot, sapphire, cinnabar, fluorite, salt, sulfur."
                ),
            },
            None => "Usage: /alltheores ore <material>".to_string(),
        },
        other => format!(
            "Unknown subcommand '{other}'. Usage: /alltheores [info|hammers|fluids|ore <material>]"
        ),
    };
    Some(reply)
}
