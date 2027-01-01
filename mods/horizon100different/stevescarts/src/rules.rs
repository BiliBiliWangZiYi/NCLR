//! Pure domain rules for StevesCarts2 (`stevescarts`).
//!
//! Zero Horizon types — unit-tested standalone in `tests/logic/`.
//! Constants and formulas match StevesCarts2 1.21-1.2.18 clean-room specifications.

use std::collections::{BTreeMap, BTreeSet};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "stevescarts";

/// Item id for assembled modular carts.
pub const MODULAR_CART_ITEM: &str = "stevescarts:modularcart";

/// Data component id storing serialized [`CartSpec`] on modular carts.
pub const CART_DATA_COMPONENT: &str = "stevescarts:cart_data";

// ---------------------------------------------------------------------------
// Config constants (matching SCConfig$Common defaults)
// ---------------------------------------------------------------------------

pub const MAX_DYNAMITES: u32 = 50;
pub const MAX_DRILL_SIZE: u32 = 4;

pub const BASIC_SOLAR_PRODUCTION: u32 = 10;
pub const COMPACT_SOLAR_PRODUCTION: u32 = 20;
pub const STANDARD_SOLAR_PRODUCTION: u32 = 20;

pub const ASSEMBLER_BASE_FUEL_CAPACITY: i32 = 4_000;
pub const ASSEMBLER_MAX_FUEL_CAPACITY: i32 = 200_000;
pub const ASSEMBLER_BASE_TIME_TICKS: i32 = 100;

/// Detector rail redstone latch duration in server ticks.
pub const DETECTOR_LATCH_TICKS: u32 = 20;

/// Cargo Manager container slot count (exact `TileEntityCargo.getContainerSize()`).
pub const CARGO_MANAGER_SLOTS: usize = 60;

/// Liquid Manager item container slot count (exact `TileEntityLiquid.getContainerSize()`).
pub const LIQUID_MANAGER_SLOTS: usize = 12;

/// Liquid Manager fluid tank count (exact `TileEntityLiquid` constructor).
pub const LIQUID_MANAGER_TANK_COUNT: usize = 4;

/// Liquid Manager capacity per tank in millibuckets (exact `TileEntityLiquid` constructor).
pub const LIQUID_MANAGER_TANK_CAPACITY_MB: i32 = 32_000;

/// Convert block `(x, z)` coordinates to chunk `(cx, cz)` coordinates (floor division by 16).
pub const fn block_to_chunk(x: i32, z: i32) -> [i32; 2] {
    [x.div_euclid(16), z.div_euclid(16)]
}

/// Fuel burn values (in assembler/cart fuel units).
pub fn fuel_value(item_id: &str, allows_combustion: bool, allows_thermal: bool) -> u32 {
    let id = strip_ns(item_id);
    match id {
        "coal" | "charcoal" => 1_600,
        "coal_block" => 16_000,
        "lava_bucket" if allows_thermal => 20_000,
        "blaze_rod" if allows_combustion => 2_400,
        "dried_kelp_block" if allows_combustion => 4_000,
        "bamboo" if allows_combustion => 50,
        "stick" if allows_combustion => 100,
        s if allows_combustion && s.ends_with("_planks") => 300,
        s if allows_combustion && s.ends_with("_log") => 300,
        _ => 0,
    }
}

/// Strip an optional `stevescarts:` or `minecraft:` prefix.
pub fn strip_ns(id: &str) -> &str {
    id.split_once(':').map(|(_, rest)| rest).unwrap_or(id)
}

/// Validate a Horizon identifier or namespace segment.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

// ---------------------------------------------------------------------------
// Tool durability & repair definitions (matching SCConfig$Common defaults)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolSpec {
    pub module_id: &'static str,
    pub max_durability: u32,
    pub repair_item: &'static str,
    pub repair_amount: u32,
}

pub const TOOL_SPECS: &[ToolSpec] = &[
    ToolSpec {
        module_id: "iron_drill",
        max_durability: 50_000,
        repair_item: "minecraft:iron_ingot",
        repair_amount: 20_000,
    },
    ToolSpec {
        module_id: "basic_drill",
        max_durability: 300_000,
        repair_item: "minecraft:diamond_block",
        repair_amount: 100_000,
    },
    ToolSpec {
        module_id: "hardened_drill",
        max_durability: 1_000_000,
        repair_item: "stevescarts:component_reinforced_metal",
        repair_amount: 450_000,
    },
    ToolSpec {
        module_id: "basic_wood_cutter",
        max_durability: 320_000,
        repair_item: "minecraft:diamond_block",
        repair_amount: 160_000,
    },
    ToolSpec {
        module_id: "hardened_wood_cutter",
        max_durability: 640_000,
        repair_item: "stevescarts:component_reinforced_metal",
        repair_amount: 320_000,
    },
    ToolSpec {
        module_id: "netherite_wood_cutter",
        max_durability: 1_000_000,
        repair_item: "minecraft:netherite_ingot",
        repair_amount: 450_000,
    },
    ToolSpec {
        module_id: "basic_farmer",
        max_durability: 300_000,
        repair_item: "minecraft:diamond_block",
        repair_amount: 150_000,
    },
];

pub fn find_tool_spec(module_id: &str) -> Option<&'static ToolSpec> {
    let bare = strip_module_prefix(module_id);
    TOOL_SPECS.iter().find(|t| t.module_id == bare)
}

// ---------------------------------------------------------------------------
// Block IDs
// ---------------------------------------------------------------------------

pub const BLOCK_CART_ASSEMBLER: &str = "stevescarts:blockcartassembler";
pub const BLOCK_CARGO_MANAGER: &str = "stevescarts:blockcargomanager";
pub const BLOCK_LIQUID_MANAGER: &str = "stevescarts:blockliquidmanager";
pub const BLOCK_DISTRIBUTOR: &str = "stevescarts:blockdistributor";
pub const BLOCK_ACTIVATOR: &str = "stevescarts:blockactivator";
pub const BLOCK_JUNCTION: &str = "stevescarts:blockjunction";
pub const BLOCK_ADV_DETECTOR: &str = "stevescarts:blockadvdetector";

pub const BLOCK_REINFORCED_METAL: &str = "stevescarts:reinforced_metal";
pub const BLOCK_GALGADORIAN_METAL: &str = "stevescarts:galgadorian_metal";
pub const BLOCK_ENHANCED_GALGADORIAN_METAL: &str = "stevescarts:enhanced_galgadorian_metal";

pub const UPGRADE_BLOCK_IDS: &[&str] = &[
    "stevescarts:upgrade_batteries",
    "stevescarts:upgrade_power_crystal",
    "stevescarts:upgrade_module_knowledge",
    "stevescarts:upgrade_industrial_espionage",
    "stevescarts:upgrade_experienced_assembler",
    "stevescarts:upgrade_new_era",
    "stevescarts:upgrade_cotwo_friendly",
    "stevescarts:upgrade_generic_engine",
    "stevescarts:upgrade_module_input",
    "stevescarts:upgrade_production_line",
    "stevescarts:upgrade_cart_deployer",
    "stevescarts:upgrade_cart_modifier",
    "stevescarts:upgrade_cart_crane",
    "stevescarts:upgrade_redstone_control",
    "stevescarts:upgrade_creative_mode",
    "stevescarts:upgrade_quick_demolisher",
    "stevescarts:upgrade_entropy",
    "stevescarts:upgrade_manager_bridge",
    "stevescarts:upgrade_thermal_engine",
    "stevescarts:upgrade_solar_panel",
];

// ---------------------------------------------------------------------------
// Hulls & Modules (exact definitions matching StevesCartsModules)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ModuleType {
    Hull,
    Engine,
    Storage,
    Tool,
    Attachment,
    Addon,
}

impl ModuleType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hull => "hull",
            Self::Engine => "engine",
            Self::Storage => "storage",
            Self::Tool => "tool",
            Self::Attachment => "attachment",
            Self::Addon => "addon",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "hull" => Some(Self::Hull),
            "engine" => Some(Self::Engine),
            "storage" => Some(Self::Storage),
            "tool" => Some(Self::Tool),
            "attachment" => Some(Self::Attachment),
            "addon" => Some(Self::Addon),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HullDef {
    pub id: &'static str,
    pub capacity: u32,
    pub engine_max: u8,
    pub addon_max: u8,
    pub complexity_max: u32,
}

pub const HULLS: &[HullDef] = &[
    HullDef { id: "wooden_hull", capacity: 50, engine_max: 1, addon_max: 0, complexity_max: 15 },
    HullDef { id: "standard_hull", capacity: 200, engine_max: 3, addon_max: 6, complexity_max: 50 },
    HullDef { id: "reinforced_hull", capacity: 500, engine_max: 5, addon_max: 12, complexity_max: 150 },
    HullDef { id: "pumpkin_chariot", capacity: 40, engine_max: 1, addon_max: 0, complexity_max: 15 },
    HullDef { id: "mechanical_pig", capacity: 150, engine_max: 2, addon_max: 4, complexity_max: 50 },
    HullDef { id: "galgadorian_hull", capacity: 1_000, engine_max: 5, addon_max: 12, complexity_max: 150 },
    HullDef { id: "creative_hull", capacity: 10_000, engine_max: 5, addon_max: 12, complexity_max: 150 },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleDef {
    pub id: &'static str,
    pub kind: ModuleType,
    pub cost: u32,
}

/// All 76 non-hull modules registered in StevesCarts2.
pub const MODULES: &[ModuleDef] = &[
    // Storage - tanks
    ModuleDef { id: "internal_sctank", kind: ModuleType::Storage, cost: 37 },
    ModuleDef { id: "side_tanks", kind: ModuleType::Storage, cost: 10 },
    ModuleDef { id: "top_sctank", kind: ModuleType::Storage, cost: 22 },
    ModuleDef { id: "advanced_sctank", kind: ModuleType::Storage, cost: 54 },
    ModuleDef { id: "front_sctank", kind: ModuleType::Storage, cost: 15 },
    ModuleDef { id: "open_sctank", kind: ModuleType::Storage, cost: 31 },
    // Engines
    ModuleDef { id: "coal_engine", kind: ModuleType::Engine, cost: 15 },
    ModuleDef { id: "tiny_coal_engine", kind: ModuleType::Engine, cost: 2 },
    ModuleDef { id: "creative_engine", kind: ModuleType::Engine, cost: 1 },
    ModuleDef { id: "thermal_engine", kind: ModuleType::Engine, cost: 28 },
    ModuleDef { id: "advanced_thermal_engine", kind: ModuleType::Engine, cost: 58 },
    ModuleDef { id: "solar_engine", kind: ModuleType::Engine, cost: 20 },
    ModuleDef { id: "basic_solar_engine", kind: ModuleType::Engine, cost: 12 },
    ModuleDef { id: "compact_solar_engine", kind: ModuleType::Engine, cost: 32 },
    // Storage - chests
    ModuleDef { id: "side_chests", kind: ModuleType::Storage, cost: 3 },
    ModuleDef { id: "top_chest", kind: ModuleType::Storage, cost: 6 },
    ModuleDef { id: "front_chest", kind: ModuleType::Storage, cost: 6 },
    ModuleDef { id: "internal_storage", kind: ModuleType::Storage, cost: 6 },
    // Attachments & tools
    ModuleDef { id: "torch_placer", kind: ModuleType::Attachment, cost: 10 },
    ModuleDef { id: "basic_drill", kind: ModuleType::Tool, cost: 10 },
    ModuleDef { id: "iron_drill", kind: ModuleType::Tool, cost: 10 },
    ModuleDef { id: "hardened_drill", kind: ModuleType::Tool, cost: 45 },
    ModuleDef { id: "galgadorian_drill", kind: ModuleType::Tool, cost: 45 },
    ModuleDef { id: "railer", kind: ModuleType::Attachment, cost: 3 },
    ModuleDef { id: "large_railer", kind: ModuleType::Attachment, cost: 17 },
    ModuleDef { id: "bridge_builder", kind: ModuleType::Attachment, cost: 14 },
    ModuleDef { id: "track_remover", kind: ModuleType::Tool, cost: 8 },
    ModuleDef { id: "basic_farmer", kind: ModuleType::Tool, cost: 36 },
    ModuleDef { id: "galgadorian_farmer", kind: ModuleType::Tool, cost: 55 },
    ModuleDef { id: "basic_wood_cutter", kind: ModuleType::Tool, cost: 34 },
    ModuleDef { id: "hardened_wood_cutter", kind: ModuleType::Tool, cost: 65 },
    ModuleDef { id: "galgadorian_wood_cutter", kind: ModuleType::Tool, cost: 120 },
    ModuleDef { id: "netherite_wood_cutter", kind: ModuleType::Tool, cost: 120 },
    // Addons & attachments
    ModuleDef { id: "hydrator", kind: ModuleType::Addon, cost: 6 },
    ModuleDef { id: "fertilizer", kind: ModuleType::Addon, cost: 10 },
    ModuleDef { id: "height_controller", kind: ModuleType::Addon, cost: 20 },
    ModuleDef { id: "liquid_sensors", kind: ModuleType::Addon, cost: 27 },
    ModuleDef { id: "seat", kind: ModuleType::Addon, cost: 3 },
    ModuleDef { id: "brake_handle", kind: ModuleType::Attachment, cost: 12 },
    ModuleDef { id: "advanced_control_system", kind: ModuleType::Attachment, cost: 38 },
    ModuleDef { id: "shooter", kind: ModuleType::Attachment, cost: 15 },
    ModuleDef { id: "advanced_shooter", kind: ModuleType::Attachment, cost: 50 },
    ModuleDef { id: "entity_detector_animal", kind: ModuleType::Addon, cost: 1 },
    ModuleDef { id: "entity_detector_player", kind: ModuleType::Addon, cost: 7 },
    ModuleDef { id: "entity_detector_villager", kind: ModuleType::Addon, cost: 1 },
    ModuleDef { id: "entity_detector_monster", kind: ModuleType::Addon, cost: 1 },
    ModuleDef { id: "entity_detector_bat", kind: ModuleType::Addon, cost: 1 },
    ModuleDef { id: "cleaning_machine", kind: ModuleType::Addon, cost: 23 },
    ModuleDef { id: "dynamite_carrier", kind: ModuleType::Addon, cost: 3 },
    ModuleDef { id: "divine_shield", kind: ModuleType::Addon, cost: 60 },
    ModuleDef { id: "melter", kind: ModuleType::Addon, cost: 10 },
    ModuleDef { id: "extreme_melter", kind: ModuleType::Addon, cost: 19 },
    ModuleDef { id: "invisibility_core", kind: ModuleType::Addon, cost: 21 },
    ModuleDef { id: "note_sequencer", kind: ModuleType::Addon, cost: 30 },
    ModuleDef { id: "freezer", kind: ModuleType::Addon, cost: 24 },
    ModuleDef { id: "cage", kind: ModuleType::Addon, cost: 7 },
    ModuleDef { id: "crop_nether_wart", kind: ModuleType::Addon, cost: 20 },
    ModuleDef { id: "firework_display", kind: ModuleType::Addon, cost: 45 },
    ModuleDef { id: "incinerator", kind: ModuleType::Addon, cost: 23 },
    ModuleDef { id: "liquid_cleaner", kind: ModuleType::Addon, cost: 30 },
    ModuleDef { id: "drill_intelligence", kind: ModuleType::Addon, cost: 21 },
    ModuleDef { id: "power_observer", kind: ModuleType::Addon, cost: 12 },
    ModuleDef { id: "steves_arcade", kind: ModuleType::Addon, cost: 10 },
    ModuleDef { id: "enchanter", kind: ModuleType::Addon, cost: 72 },
    ModuleDef { id: "ore_extractor", kind: ModuleType::Addon, cost: 80 },
    ModuleDef { id: "lawn_mower", kind: ModuleType::Addon, cost: 38 },
    ModuleDef { id: "milker", kind: ModuleType::Addon, cost: 26 },
    ModuleDef { id: "crafter", kind: ModuleType::Addon, cost: 22 },
    ModuleDef { id: "planter_range_extender", kind: ModuleType::Addon, cost: 20 },
    ModuleDef { id: "smelter", kind: ModuleType::Addon, cost: 22 },
    ModuleDef { id: "advanced_crafter", kind: ModuleType::Addon, cost: 42 },
    ModuleDef { id: "advanced_smelter", kind: ModuleType::Addon, cost: 42 },
    ModuleDef { id: "information_provider", kind: ModuleType::Addon, cost: 12 },
    ModuleDef { id: "experience_bank", kind: ModuleType::Addon, cost: 36 },
    ModuleDef { id: "cake_server", kind: ModuleType::Addon, cost: 10 },
    ModuleDef { id: "chunk_loader", kind: ModuleType::Addon, cost: 10 },
];

/// Strip `stevescarts:` and optional `module_` prefix for convenient lookup.
pub fn strip_module_prefix(id: &str) -> &str {
    let bare = strip_ns(id);
    bare.strip_prefix("module_").unwrap_or(bare)
}

pub fn find_hull(id: &str) -> Option<&'static HullDef> {
    let bare = strip_module_prefix(id);
    HULLS.iter().find(|h| h.id == bare)
}

pub fn find_module(id: &str) -> Option<&'static ModuleDef> {
    let bare = strip_module_prefix(id);
    MODULES.iter().find(|m| m.id == bare)
}

// ---------------------------------------------------------------------------
// Module compatibility & requirement rules
// ---------------------------------------------------------------------------

/// Pairs of modules that cannot occupy the same cart slot/side.
pub const NEMESIS_PAIRS: &[(&str, &str)] = &[
    ("top_chest", "top_sctank"),
    ("front_chest", "front_sctank"),
    ("side_chests", "side_tanks"),
    ("railer", "large_railer"),
    ("shooter", "advanced_shooter"),
    ("melter", "extreme_melter"),
    ("crafter", "advanced_crafter"),
    ("smelter", "advanced_smelter"),
    ("basic_solar_engine", "compact_solar_engine"),
    ("solar_engine", "compact_solar_engine"),
    ("brake_handle", "advanced_control_system"),
];

/// Modules marked `setAllowDuplicate()` in `vswe.stevescarts.init.StevesCartsModules`.
pub const ALLOW_DUPLICATE_MODULES: &[&str] = &[
    "internal_sctank",
    "internal_storage",
    "crafter",
    "smelter",
    "advanced_crafter",
    "advanced_smelter",
];

pub fn allows_duplicate(module_id: &str) -> bool {
    let bare = strip_module_prefix(module_id);
    ALLOW_DUPLICATE_MODULES.contains(&bare)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleRequirement {
    pub any_of: &'static [&'static str],
    pub count: usize,
}

const TANK_GROUP: &[&str] = &[
    "internal_sctank",
    "side_tanks",
    "top_sctank",
    "advanced_sctank",
    "front_sctank",
    "open_sctank",
];
const DRILL_GROUP: &[&str] = &["iron_drill", "basic_drill", "hardened_drill", "galgadorian_drill"];
const FARMER_GROUP: &[&str] = &["basic_farmer", "galgadorian_farmer"];
const WOODCUTTER_GROUP: &[&str] = &[
    "basic_wood_cutter",
    "hardened_wood_cutter",
    "galgadorian_wood_cutter",
    "netherite_wood_cutter",
];
const ENGINE_GROUP: &[&str] = &[
    "coal_engine",
    "tiny_coal_engine",
    "creative_engine",
    "thermal_engine",
    "advanced_thermal_engine",
    "solar_engine",
    "basic_solar_engine",
    "compact_solar_engine",
];
const ENTITY_DETECTOR_GROUP: &[&str] = &[
    "entity_detector_animal",
    "entity_detector_player",
    "entity_detector_villager",
    "entity_detector_monster",
    "entity_detector_bat",
];

/// Exact module requirements matching `StevesCartsModules.addRequirement()`.
pub fn module_requirement(module_id: &str) -> Option<ModuleRequirement> {
    match strip_module_prefix(module_id) {
        "thermal_engine" | "hydrator" | "liquid_cleaner" => {
            Some(ModuleRequirement { any_of: TANK_GROUP, count: 1 })
        }
        "advanced_thermal_engine" => {
            Some(ModuleRequirement { any_of: TANK_GROUP, count: 2 })
        }
        "drill_intelligence" | "liquid_sensors" | "incinerator" | "ore_extractor" => {
            Some(ModuleRequirement { any_of: DRILL_GROUP, count: 1 })
        }
        "crop_nether_wart" => Some(ModuleRequirement { any_of: FARMER_GROUP, count: 1 }),
        "planter_range_extender" => {
            Some(ModuleRequirement { any_of: WOODCUTTER_GROUP, count: 1 })
        }
        "power_observer" | "enchanter" => {
            Some(ModuleRequirement { any_of: ENGINE_GROUP, count: 1 })
        }
        "advanced_shooter" => {
            Some(ModuleRequirement { any_of: ENTITY_DETECTOR_GROUP, count: 1 })
        }
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    UnknownHull(String),
    UnknownModule(String),
    DuplicateModule(String),
    TooManyTools,
    TooManyEngines { count: usize, max: u8 },
    TooManyAddons { count: usize, max: u8 },
    ModuleTooComplex { module: String, cost: u32, max: u32 },
    OverCapacity { total: u32, capacity: u32 },
    Incompatible { a: String, b: String },
    MissingRequirement { module: String, any_of: &'static [&'static str], need: usize, have: usize },
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownHull(h) => write!(f, "unknown hull: {h}"),
            Self::UnknownModule(m) => write!(f, "unknown module: {m}"),
            Self::DuplicateModule(m) => write!(f, "duplicate module: {m}"),
            Self::TooManyTools => write!(f, "a cart may only carry one primary tool module"),
            Self::TooManyEngines { count, max } => write!(f, "too many engines ({count}/{max})"),
            Self::TooManyAddons { count, max } => write!(f, "too many addons ({count}/{max})"),
            Self::ModuleTooComplex { module, cost, max } => {
                write!(f, "module {module} complexity {cost} exceeds hull limit {max}")
            }
            Self::OverCapacity { total, capacity } => {
                write!(f, "total module cost {total} exceeds hull capacity {capacity}")
            }
            Self::Incompatible { a, b } => write!(f, "modules {a} and {b} are incompatible"),
            Self::MissingRequirement { module, any_of, need, have } => {
                write!(
                    f,
                    "module {module} requires {need} of [{}] (found {have})",
                    any_of.join(", ")
                )
            }
        }
    }
}

/// A validated modular cart specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CartSpec {
    pub hull: String,
    pub modules: Vec<String>,
    pub fuel: u32,
    pub disabled_modules: BTreeSet<String>,
}

impl CartSpec {
    pub fn empty(hull_id: &str) -> Result<Self, ValidationError> {
        let hull = find_hull(hull_id).ok_or_else(|| ValidationError::UnknownHull(hull_id.into()))?;
        Ok(Self {
            hull: hull.id.into(),
            modules: Vec::new(),
            fuel: 0,
            disabled_modules: BTreeSet::new(),
        })
    }

    pub fn total_cost(&self) -> u32 {
        self.modules
            .iter()
            .filter_map(|m| find_module(m))
            .map(|d| d.cost)
            .sum()
    }

    pub fn hull_def(&self) -> Option<&'static HullDef> {
        find_hull(&self.hull)
    }

    pub fn has_module(&self, id: &str) -> bool {
        let bare = strip_module_prefix(id);
        self.modules.iter().any(|m| m == bare)
    }

    pub fn is_module_enabled(&self, id: &str) -> bool {
        let bare = strip_module_prefix(id);
        self.has_module(bare) && !self.disabled_modules.contains(bare)
    }

    pub fn count_type(&self, kind: ModuleType) -> usize {
        self.modules
            .iter()
            .filter_map(|m| find_module(m))
            .filter(|d| d.kind == kind)
            .count()
    }

    pub fn has_creative_engine(&self) -> bool {
        self.is_module_enabled("creative_engine")
    }

    pub fn has_chunk_loader(&self) -> bool {
        self.is_module_enabled("chunk_loader")
    }

    pub fn solar_output(&self) -> u32 {
        let mut out = 0;
        for m in &self.modules {
            if !self.is_module_enabled(m) {
                continue;
            }
            out += match m.as_str() {
                "basic_solar_engine" => BASIC_SOLAR_PRODUCTION,
                "compact_solar_engine" => COMPACT_SOLAR_PRODUCTION,
                "solar_engine" => STANDARD_SOLAR_PRODUCTION,
                _ => 0,
            };
        }
        out
    }

    /// Fuel consumption per tick when moving with fuel-burning engines active.
    pub fn engine_fuel_drain_per_tick(&self) -> u32 {
        if self.has_creative_engine() {
            return 0;
        }
        let mut drain = 0;
        for m in &self.modules {
            if !self.is_module_enabled(m) {
                continue;
            }
            drain += match m.as_str() {
                "tiny_coal_engine" => 1,
                "coal_engine" => 2,
                "thermal_engine" => 2,
                "advanced_thermal_engine" => 4,
                _ => 0,
            };
        }
        drain
    }

    /// Relative cart speed multiplier based on enabled engines, weight, and brake handle.
    pub fn speed_multiplier(&self) -> f32 {
        let active_engines = self
            .modules
            .iter()
            .filter(|m| self.is_module_enabled(m))
            .filter_map(|m| find_module(m))
            .filter(|d| d.kind == ModuleType::Engine)
            .count();
        if active_engines == 0 {
            return 0.0;
        }
        let brake = if self.is_module_enabled("brake_handle") { 0.5 } else { 1.0 };
        let weight_penalty = 1.0 / (1.0 + self.total_cost() as f32 / 1000.0);
        ((0.85 + 0.15 * active_engines.min(5) as f32) * weight_penalty * brake).clamp(0.15, 1.8)
    }

    /// Encode into a compact deterministic string for item components & NBT.
    pub fn encode(&self) -> String {
        let mods = self.modules.join(",");
        let off: Vec<&str> = self.disabled_modules.iter().map(String::as_str).collect();
        format!("{}|{}|{}|{}", self.hull, mods, self.fuel, off.join(","))
    }

    /// Decode from [`Self::encode`].
    pub fn decode(raw: &str) -> Option<Self> {
        let mut parts = raw.split('|');
        let hull = parts.next()?.to_string();
        if find_hull(&hull).is_none() {
            return None;
        }
        let mods_part = parts.next().unwrap_or("");
        let fuel_part = parts.next().unwrap_or("0");
        let off_part = parts.next().unwrap_or("");
        let modules: Vec<String> = mods_part
            .split(',')
            .filter(|s| !s.is_empty() && find_module(s).is_some())
            .map(|s| strip_module_prefix(s).to_string())
            .collect();
        let fuel = fuel_part.parse::<u32>().unwrap_or(0);
        let disabled_modules: BTreeSet<String> = off_part
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| strip_module_prefix(s).to_string())
            .collect();
        Some(Self { hull, modules, fuel, disabled_modules })
    }

    /// Apply a module toggler rule to matching modules of `category`.
    pub fn apply_toggle(&mut self, category: ModuleType, action: ToggleAction) -> usize {
        let mut changed = 0;
        for m in &self.modules {
            let Some(def) = find_module(m) else { continue };
            if def.kind != category {
                continue;
            }
            match action {
                ToggleAction::Enable => {
                    if self.disabled_modules.remove(m) {
                        changed += 1;
                    }
                }
                ToggleAction::Disable => {
                    if self.disabled_modules.insert(m.clone()) {
                        changed += 1;
                    }
                }
                ToggleAction::Toggle => {
                    if !self.disabled_modules.remove(m) {
                        self.disabled_modules.insert(m.clone());
                    }
                    changed += 1;
                }
            }
        }
        changed
    }
}

/// Validate a hull and list of module IDs against all StevesCarts2 rules.
pub fn validate_cart(hull_id: &str, module_ids: &[String]) -> Result<CartSpec, Vec<ValidationError>> {
    let mut errors = Vec::new();
    let Some(hull) = find_hull(hull_id) else {
        return Err(vec![ValidationError::UnknownHull(hull_id.into())]);
    };

    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut normalized = Vec::new();
    let mut total_cost = 0u32;
    let mut engines = 0usize;
    let mut addons = 0usize;
    let mut tools = 0usize;

    for raw in module_ids {
        let bare = strip_module_prefix(raw);
        let Some(def) = find_module(bare) else {
            errors.push(ValidationError::UnknownModule(raw.clone()));
            continue;
        };
        let entry = counts.entry(def.id).or_insert(0);
        if *entry > 0 && !allows_duplicate(def.id) {
            errors.push(ValidationError::DuplicateModule(def.id.into()));
            continue;
        }
        *entry += 1;
        if def.cost > hull.complexity_max {
            errors.push(ValidationError::ModuleTooComplex {
                module: def.id.into(),
                cost: def.cost,
                max: hull.complexity_max,
            });
        }
        total_cost += def.cost;
        match def.kind {
            ModuleType::Engine => engines += 1,
            ModuleType::Addon => addons += 1,
            ModuleType::Tool => tools += 1,
            ModuleType::Hull | ModuleType::Storage | ModuleType::Attachment => {}
        }
        normalized.push(def.id.to_string());
    }

    if engines > hull.engine_max as usize {
        errors.push(ValidationError::TooManyEngines { count: engines, max: hull.engine_max });
    }
    if addons > hull.addon_max as usize {
        errors.push(ValidationError::TooManyAddons { count: addons, max: hull.addon_max });
    }
    if tools > 1 {
        errors.push(ValidationError::TooManyTools);
    }
    if total_cost > hull.capacity {
        errors.push(ValidationError::OverCapacity { total: total_cost, capacity: hull.capacity });
    }

    for &(a, b) in NEMESIS_PAIRS {
        if counts.contains_key(a) && counts.contains_key(b) {
            errors.push(ValidationError::Incompatible { a: a.into(), b: b.into() });
        }
    }

    for &m in counts.keys() {
        if let Some(req) = module_requirement(m) {
            let have: usize = req.any_of.iter().filter_map(|r| counts.get(r)).sum();
            if have < req.count {
                errors.push(ValidationError::MissingRequirement {
                    module: m.into(),
                    any_of: req.any_of,
                    need: req.count,
                    have,
                });
            }
        }
    }

    if errors.is_empty() {
        Ok(CartSpec {
            hull: hull.id.into(),
            modules: normalized,
            fuel: 0,
            disabled_modules: BTreeSet::new(),
        })
    } else {
        Err(errors)
    }
}

// ---------------------------------------------------------------------------
// Assembler Upgrades (exact effects from AssemblerUpgrade.init())
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UpgradeDef {
    pub id: &'static str,
    pub fuel_capacity: i32,
    pub recharge: i32,
    pub time_flat: i32,
    pub time_flat_cart: i32,
    pub time_flat_removed: i32,
    pub work_efficiency: f32,
    pub fuel_cost: f32,
    pub allows_combustion: bool,
    pub allows_thermal: bool,
    pub has_solar: bool,
    pub has_deployer: bool,
    pub has_disassembler: bool,
    pub has_redstone_control: bool,
    pub has_blueprint: bool,
    pub has_input_chest: bool,
    pub has_crane: bool,
    pub has_manager_bridge: bool,
}

const fn base_upgrade(id: &'static str) -> UpgradeDef {
    UpgradeDef {
        id,
        fuel_capacity: 0,
        recharge: 0,
        time_flat: 0,
        time_flat_cart: 0,
        time_flat_removed: 0,
        work_efficiency: 0.0,
        fuel_cost: 0.0,
        allows_combustion: false,
        allows_thermal: false,
        has_solar: false,
        has_deployer: false,
        has_disassembler: false,
        has_redstone_control: false,
        has_blueprint: false,
        has_input_chest: false,
        has_crane: false,
        has_manager_bridge: false,
    }
}

pub const UPGRADES: &[UpgradeDef] = &[
    UpgradeDef { fuel_capacity: 5_000, recharge: 40, ..base_upgrade("upgrade_batteries") },
    UpgradeDef { fuel_capacity: 15_000, recharge: 150, ..base_upgrade("upgrade_power_crystal") },
    UpgradeDef {
        time_flat: -750,
        time_flat_cart: -5_000,
        work_efficiency: -0.01,
        ..base_upgrade("upgrade_module_knowledge")
    },
    UpgradeDef {
        time_flat: -2_500,
        time_flat_cart: -14_000,
        work_efficiency: -0.01,
        ..base_upgrade("upgrade_industrial_espionage")
    },
    UpgradeDef {
        work_efficiency: 0.1,
        fuel_cost: 0.3,
        ..base_upgrade("upgrade_experienced_assembler")
    },
    UpgradeDef { work_efficiency: 1.0, fuel_cost: 30.0, ..base_upgrade("upgrade_new_era") },
    UpgradeDef { fuel_cost: -0.15, ..base_upgrade("upgrade_cotwo_friendly") },
    UpgradeDef {
        allows_combustion: true,
        fuel_cost: 0.05,
        ..base_upgrade("upgrade_generic_engine")
    },
    UpgradeDef { has_input_chest: true, ..base_upgrade("upgrade_module_input") },
    UpgradeDef { has_blueprint: true, ..base_upgrade("upgrade_production_line") },
    UpgradeDef { has_deployer: true, ..base_upgrade("upgrade_cart_deployer") },
    UpgradeDef { has_disassembler: true, ..base_upgrade("upgrade_cart_modifier") },
    UpgradeDef { has_crane: true, ..base_upgrade("upgrade_cart_crane") },
    UpgradeDef { has_redstone_control: true, ..base_upgrade("upgrade_redstone_control") },
    UpgradeDef {
        work_efficiency: 10_000.0,
        fuel_cost: -1.0,
        ..base_upgrade("upgrade_creative_mode")
    },
    UpgradeDef { time_flat_removed: -8_000, ..base_upgrade("upgrade_quick_demolisher") },
    UpgradeDef {
        time_flat_removed: -32_000,
        time_flat: 3_000,
        ..base_upgrade("upgrade_entropy")
    },
    UpgradeDef {
        has_manager_bridge: true,
        time_flat_cart: 200,
        ..base_upgrade("upgrade_manager_bridge")
    },
    UpgradeDef {
        allows_thermal: true,
        fuel_cost: 0.05,
        ..base_upgrade("upgrade_thermal_engine")
    },
    UpgradeDef { has_solar: true, ..base_upgrade("upgrade_solar_panel") },
];

pub fn find_upgrade(id: &str) -> Option<&'static UpgradeDef> {
    let bare = strip_ns(id);
    UPGRADES.iter().find(|u| u.id == bare)
}

/// Aggregated effect summary of all upgrades attached to a Cart Assembler.
#[derive(Debug, Clone, PartialEq)]
pub struct UpgradeTotals {
    pub max_fuel_level: i32,
    pub recharge_rate: i32,
    pub time_decreased_kept: i32,
    pub time_decreased_removed: i32,
    pub time_flat_cart: i32,
    pub efficiency: f32,
    pub fuel_cost: f32,
    pub allows_combustion: bool,
    pub allows_thermal: bool,
    pub has_solar: bool,
    pub has_deployer: bool,
    pub has_disassembler: bool,
    pub has_redstone_control: bool,
    pub has_blueprint: bool,
    pub has_manager_bridge: bool,
}

pub fn aggregate_upgrades<'a>(upgrade_ids: impl IntoIterator<Item = &'a str>) -> UpgradeTotals {
    let mut fuel_cap = ASSEMBLER_BASE_FUEL_CAPACITY;
    let mut recharge = 0;
    let mut time_flat = 0;
    let mut time_removed = 0;
    let mut time_cart = 0;
    let mut eff = 1.0_f32;
    let mut fuel_cost = 1.0_f32;
    let mut allows_combustion = false;
    let mut allows_thermal = false;
    let mut has_solar = false;
    let mut has_deployer = false;
    let mut has_disassembler = false;
    let mut has_redstone_control = false;
    let mut has_blueprint = false;
    let mut has_manager_bridge = false;

    for raw in upgrade_ids {
        let Some(u) = find_upgrade(raw) else { continue };
        fuel_cap += u.fuel_capacity;
        recharge += u.recharge;
        time_flat += u.time_flat;
        time_removed += u.time_flat_removed;
        time_cart += u.time_flat_cart;
        eff += u.work_efficiency;
        fuel_cost += u.fuel_cost;
        allows_combustion |= u.allows_combustion;
        allows_thermal |= u.allows_thermal;
        has_solar |= u.has_solar;
        has_deployer |= u.has_deployer;
        has_disassembler |= u.has_disassembler;
        has_redstone_control |= u.has_redstone_control;
        has_blueprint |= u.has_blueprint;
        has_manager_bridge |= u.has_manager_bridge;
    }

    UpgradeTotals {
        max_fuel_level: fuel_cap.clamp(1, ASSEMBLER_MAX_FUEL_CAPACITY),
        recharge_rate: recharge,
        time_decreased_kept: time_flat,
        time_decreased_removed: time_flat + time_removed,
        time_flat_cart: time_cart,
        efficiency: eff.max(0.01),
        fuel_cost: fuel_cost.max(0.0),
        allows_combustion,
        allows_thermal,
        has_solar,
        has_deployer,
        has_disassembler,
        has_redstone_control,
        has_blueprint,
        has_manager_bridge,
    }
}

/// Exact StevesCarts2 per-module assembly time formula: `max(0, floor(5 * cost^2.2) + time_decreased)`.
pub fn module_assembling_time(cost: u32, time_decreased: i32) -> i32 {
    let base = (5.0_f64 * (cost as f64).powf(2.2)) as i32;
    (base + time_decreased).max(0)
}

/// Exact StevesCarts2 total cart assembly time in ticks.
pub fn total_assembling_time(
    kept_costs: &[u32],
    removed_costs: &[u32],
    upgrades: &UpgradeTotals,
) -> i32 {
    let mut total = ASSEMBLER_BASE_TIME_TICKS;
    for &c in kept_costs {
        total += module_assembling_time(c, upgrades.time_decreased_kept);
    }
    for &c in removed_costs {
        total += module_assembling_time(c, upgrades.time_decreased_removed);
    }
    total += upgrades.time_flat_cart;
    total.max(0)
}

// ---------------------------------------------------------------------------
// Cart Assembler State Machine
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct AssemblerState {
    pub hull: Option<String>,
    pub modules: Vec<String>,
    pub fuel: f32,
    pub max_assembling_time: i32,
    pub current_assembling_time: f32,
    pub is_assembling: bool,
    pub output_ready: Option<CartSpec>,
}

impl Default for AssemblerState {
    fn default() -> Self {
        Self {
            hull: None,
            modules: Vec::new(),
            fuel: 0.0,
            max_assembling_time: 0,
            current_assembling_time: 0.0,
            is_assembling: false,
            output_ready: None,
        }
    }
}

impl AssemblerState {
    pub fn add_fuel(&mut self, amount: u32, upgrades: &UpgradeTotals) -> u32 {
        let cap = upgrades.max_fuel_level as f32;
        let before = self.fuel;
        self.fuel = (self.fuel + amount as f32).min(cap);
        (self.fuel - before).max(0.0) as u32
    }

    pub fn start_assembly(&mut self, upgrades: &UpgradeTotals) -> Result<i32, Vec<ValidationError>> {
        let hull = self
            .hull
            .as_deref()
            .ok_or_else(|| vec![ValidationError::UnknownHull("none".into())])?;
        validate_cart(hull, &self.modules)?;
        let costs: Vec<u32> = self
            .modules
            .iter()
            .filter_map(|m| find_module(m))
            .map(|d| d.cost)
            .collect();
        let total = total_assembling_time(&costs, &[], upgrades);
        self.max_assembling_time = total;
        self.current_assembling_time = 0.0;
        self.is_assembling = true;
        Ok(total)
    }

    /// Advance the assembler by one server tick. Returns `Some(CartSpec)` on completion.
    pub fn tick(&mut self, upgrades: &UpgradeTotals, daytime_sky: bool) -> Option<CartSpec> {
        if upgrades.has_solar && daytime_sky {
            self.add_fuel(2, upgrades);
        }
        if !self.is_assembling {
            return None;
        }
        if self.fuel < upgrades.fuel_cost {
            return None;
        }
        self.fuel = (self.fuel - upgrades.fuel_cost).max(0.0);
        self.current_assembling_time += upgrades.efficiency;
        if self.current_assembling_time >= self.max_assembling_time as f32 {
            self.is_assembling = false;
            self.current_assembling_time = self.max_assembling_time as f32;
            let hull = self.hull.take()?;
            let modules = std::mem::take(&mut self.modules);
            let spec = CartSpec { hull, modules, fuel: 0, disabled_modules: BTreeSet::new() };
            self.output_ready = Some(spec.clone());
            return Some(spec);
        }
        None
    }

    pub fn progress_pct(&self) -> f32 {
        if self.max_assembling_time <= 0 {
            return if self.output_ready.is_some() { 100.0 } else { 0.0 };
        }
        ((self.current_assembling_time / self.max_assembling_time as f32) * 100.0).clamp(0.0, 100.0)
    }
}

// ---------------------------------------------------------------------------
// Station / Manager / Rail State Machines
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagerMode {
    Load,
    Unload,
    Both,
}

impl ManagerMode {
    pub fn next(self) -> Self {
        match self {
            Self::Load => Self::Unload,
            Self::Unload => Self::Both,
            Self::Both => Self::Load,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Load => "load",
            Self::Unload => "unload",
            Self::Both => "both",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "unload" => Self::Unload,
            "both" => Self::Both,
            _ => Self::Load,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleAction {
    Enable,
    Disable,
    Toggle,
}

impl ToggleAction {
    pub fn next(self) -> Self {
        match self {
            Self::Enable => Self::Disable,
            Self::Disable => Self::Toggle,
            Self::Toggle => Self::Enable,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Enable => "enable",
            Self::Disable => "disable",
            Self::Toggle => "toggle",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "disable" => Self::Disable,
            "toggle" => Self::Toggle,
            _ => Self::Enable,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivatorConfig {
    pub category: ModuleType,
    pub action: ToggleAction,
}

impl Default for ActivatorConfig {
    fn default() -> Self {
        Self { category: ModuleType::Tool, action: ToggleAction::Toggle }
    }
}

impl ActivatorConfig {
    pub fn cycle_category(&mut self) {
        self.category = match self.category {
            ModuleType::Tool => ModuleType::Engine,
            ModuleType::Engine => ModuleType::Storage,
            ModuleType::Storage => ModuleType::Attachment,
            ModuleType::Attachment => ModuleType::Addon,
            _ => ModuleType::Tool,
        };
    }

    pub fn cycle_action(&mut self) {
        self.action = self.action.next();
    }
}

/// Straight-axis junction rail routing decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailAxis {
    NorthSouth,
    EastWest,
}

/// Given an incoming horizontal velocity `[vx, vz]`, pick which straight axis the junction routes along.
pub fn junction_axis(vx: f64, vz: f64, fallback: RailAxis) -> RailAxis {
    let ax = vx.abs();
    let az = vz.abs();
    if ax < 1e-4 && az < 1e-4 {
        fallback
    } else if ax >= az {
        RailAxis::EastWest
    } else {
        RailAxis::NorthSouth
    }
}

/// Per-position redstone latch tracker for Advanced Detector Rails.
#[derive(Debug, Default)]
pub struct DetectorLatches {
    timers: BTreeMap<[i32; 3], u32>,
}

impl DetectorLatches {
    pub fn trigger(&mut self, pos: [i32; 3]) -> bool {
        let was_active = self.is_active(pos);
        self.timers.insert(pos, DETECTOR_LATCH_TICKS);
        !was_active
    }

    pub fn is_active(&self, pos: [i32; 3]) -> bool {
        self.timers.get(&pos).copied().unwrap_or(0) > 0
    }

    pub fn signal(&self, pos: [i32; 3]) -> i32 {
        if self.is_active(pos) { 15 } else { 0 }
    }

    /// Tick all detector latches, returning positions whose signal just dropped to 0.
    pub fn tick(&mut self) -> Vec<[i32; 3]> {
        let mut expired = Vec::new();
        for (&pos, timer) in self.timers.iter_mut() {
            if *timer > 0 {
                *timer -= 1;
                if *timer == 0 {
                    expired.push(pos);
                }
            }
        }
        for pos in &expired {
            self.timers.remove(pos);
        }
        expired
    }

    pub fn active_count(&self) -> usize {
        self.timers.len()
    }
}
