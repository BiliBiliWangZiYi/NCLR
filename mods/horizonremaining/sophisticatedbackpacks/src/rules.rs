//! Pure domain rules for Sophisticated Backpacks (`sophisticatedbackpacks`).
//!
//! Zero Horizon types — thoroughly unit-tested standalone in `tests/logic/`.
//! Clean-room rewrite matching Sophisticated Backpacks 3.26.17 (ATM10 Aeronautics) mechanics.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "sophisticatedbackpacks";

/// Key inside `minecraft:custom_data` storing serialized backpack metadata.
pub const META_KEY: &str = "sbp_meta";

/// Maximum slots shown in a single Horizon chest menu page (`generic_9x6`).
pub const MENU_PAGE_SLOTS: usize = 54;

/// Default base ticks between automatic upgrade operations.
pub const XP_PUMP_INTERVAL_TICKS: u64 = 5;
pub const MAGNET_INTERVAL_TICKS: u64 = 10;
pub const FEEDING_INTERVAL_TICKS: u64 = 20;
pub const VOID_INTERVAL_TICKS: u64 = 20;
pub const REFILL_INTERVAL_TICKS: u64 = 20;
pub const COMPACTING_INTERVAL_TICKS: u64 = 40;

/// Exact Tank Upgrade defaults from `TankUpgradeConfig`.
pub const TANK_CAPACITY_PER_ROW_MB: u64 = 4_000;
pub const TANK_STACK_MULTIPLIER_RATIO: f64 = 5.0;
pub const TANK_AUTO_CONTAINER_COOLDOWN_TICKS: u32 = 20;
pub const TANK_BASE_MAX_IO_MB: u64 = 20;

/// Exact Battery Upgrade defaults from `BatteryUpgradeConfig`.
pub const BATTERY_ENERGY_PER_ROW_FE: u64 = 10_000;
pub const BATTERY_STACK_MULTIPLIER_RATIO: f64 = 5.0;
pub const BATTERY_BASE_MAX_IO_FE: u64 = 20;

/// Exact XP Pump Upgrade defaults from `XpPumpUpgradeConfig`.
pub const XP_PUMP_MAX_POINTS_PER_OP: u32 = 5;
pub const XP_PUMP_DURABILITY_PER_POINT: u32 = 2;

/// Default leather backpack main/accent RGB colors (clean-room warm saddle leather).
pub const DEFAULT_MAIN_COLOR: u32 = 0xCC6D3D;
pub const DEFAULT_ACCENT_COLOR: u32 = 0x622E1A;

/// All six Sophisticated Backpacks tiers in progression order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackpackTier {
    Leather,
    Copper,
    Iron,
    Gold,
    Diamond,
    Netherite,
}

impl BackpackTier {
    /// All tiers in ascending progression order.
    pub const ALL: [BackpackTier; 6] = [
        BackpackTier::Leather,
        BackpackTier::Copper,
        BackpackTier::Iron,
        BackpackTier::Gold,
        BackpackTier::Diamond,
        BackpackTier::Netherite,
    ];

    /// Block/item path without namespace.
    pub const fn path(self) -> &'static str {
        match self {
            BackpackTier::Leather => "backpack",
            BackpackTier::Copper => "copper_backpack",
            BackpackTier::Iron => "iron_backpack",
            BackpackTier::Gold => "gold_backpack",
            BackpackTier::Diamond => "diamond_backpack",
            BackpackTier::Netherite => "netherite_backpack",
        }
    }

    /// Fully qualified namespaced block/item ID.
    pub const fn id(self) -> &'static str {
        match self {
            BackpackTier::Leather => "sophisticatedbackpacks:backpack",
            BackpackTier::Copper => "sophisticatedbackpacks:copper_backpack",
            BackpackTier::Iron => "sophisticatedbackpacks:iron_backpack",
            BackpackTier::Gold => "sophisticatedbackpacks:gold_backpack",
            BackpackTier::Diamond => "sophisticatedbackpacks:diamond_backpack",
            BackpackTier::Netherite => "sophisticatedbackpacks:netherite_backpack",
        }
    }

    /// Human-readable display label.
    pub const fn display_name(self) -> &'static str {
        match self {
            BackpackTier::Leather => "Backpack",
            BackpackTier::Copper => "Copper Backpack",
            BackpackTier::Iron => "Iron Backpack",
            BackpackTier::Gold => "Gold Backpack",
            BackpackTier::Diamond => "Diamond Backpack",
            BackpackTier::Netherite => "Netherite Backpack",
        }
    }

    /// Exact inventory slot count from `Config.Server` defaults.
    pub const fn slots(self) -> usize {
        match self {
            BackpackTier::Leather => 27,
            BackpackTier::Copper => 45,
            BackpackTier::Iron => 54,
            BackpackTier::Gold => 81,
            BackpackTier::Diamond => 108,
            BackpackTier::Netherite => 120,
        }
    }

    /// Exact upgrade slot count from `Config.Server` defaults.
    pub const fn upgrade_slots(self) -> usize {
        match self {
            BackpackTier::Leather => 1,
            BackpackTier::Copper => 1,
            BackpackTier::Iron => 2,
            BackpackTier::Gold => 3,
            BackpackTier::Diamond => 5,
            BackpackTier::Netherite => 7,
        }
    }

    /// Number of 9-slot rows (ceiling division for Netherite's 120 slots -> 14 rows).
    pub const fn slot_rows(self) -> usize {
        self.slots().div_ceil(9)
    }

    /// Block break hardness (all tiers: 0.8).
    pub const fn hardness(self) -> f32 {
        0.8
    }

    /// Block explosion resistance (Netherite: 1200.0, others: 0.8).
    pub const fn explosion_resistance(self) -> f32 {
        match self {
            BackpackTier::Netherite => 1200.0,
            _ => 0.8,
        }
    }

    /// Whether this tier is blast- and fire-resistant in world logic.
    pub const fn is_fireproof(self) -> bool {
        matches!(self, BackpackTier::Netherite)
    }

    /// Next tier in progression, if any.
    pub const fn next(self) -> Option<BackpackTier> {
        match self {
            BackpackTier::Leather => Some(BackpackTier::Copper),
            BackpackTier::Copper => Some(BackpackTier::Iron),
            BackpackTier::Iron => Some(BackpackTier::Gold),
            BackpackTier::Gold => Some(BackpackTier::Diamond),
            BackpackTier::Diamond => Some(BackpackTier::Netherite),
            BackpackTier::Netherite => None,
        }
    }

    /// Number of Horizon chest menu pages (up to 54 slots per page).
    pub const fn page_count(self) -> usize {
        self.slots().div_ceil(MENU_PAGE_SLOTS)
    }

    /// Slot range `[start, end)` and chest row count `(1..=6)` for a 0-based page index.
    pub fn page_bounds(self, page: usize) -> Option<(usize, usize, u8)> {
        let pages = self.page_count();
        if page >= pages {
            return None;
        }
        let start = page * MENU_PAGE_SLOTS;
        let end = (start + MENU_PAGE_SLOTS).min(self.slots());
        let rows = (end - start).div_ceil(9).clamp(1, 6) as u8;
        Some((start, end, rows))
    }

    /// Look up a tier by full ID or bare path/name (case-insensitive).
    pub fn from_id(raw: &str) -> Option<Self> {
        let s = raw.trim().to_ascii_lowercase();
        let path = s.strip_prefix("sophisticatedbackpacks:").unwrap_or(&s);
        match path {
            "backpack" | "leather" | "leather_backpack" => Some(BackpackTier::Leather),
            "copper_backpack" | "copper" => Some(BackpackTier::Copper),
            "iron_backpack" | "iron" => Some(BackpackTier::Iron),
            "gold_backpack" | "gold" => Some(BackpackTier::Gold),
            "diamond_backpack" | "diamond" => Some(BackpackTier::Diamond),
            "netherite_backpack" | "netherite" => Some(BackpackTier::Netherite),
            _ => None,
        }
    }
}

/// Functional category of an upgrade item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpgradeCategory {
    Base,
    Pickup,
    Filter,
    Magnet,
    Feeding,
    Compacting,
    Void,
    Restock,
    Deposit,
    Refill,
    Inception,
    Everlasting,
    Cooking,
    Utility,
    Stack,
    StackConversion,
    FluidEnergy,
    Xp,
    Jukebox,
    ToolSwapper,
    Alchemy,
    Infinity,
    MobCatcher,
}

/// Metadata specification for every registered upgrade/base item in Sophisticated Backpacks 3.26.17.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UpgradeSpec {
    pub path: &'static str,
    pub display_name: &'static str,
    pub category: UpgradeCategory,
    pub advanced: bool,
    pub stack_multiplier: Option<f64>,
    pub filter_slots: usize,
    pub magnet_range: Option<i32>,
    pub toggleable: bool,
}

/// Complete catalog of upgrade items matching `ModItems` of Sophisticated Backpacks 3.26.17.
pub const UPGRADE_SPECS: &[UpgradeSpec] = &[
    // Base
    UpgradeSpec { path: "upgrade_base", display_name: "Upgrade Base", category: UpgradeCategory::Base, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    // Pickup
    UpgradeSpec { path: "pickup_upgrade", display_name: "Pickup Upgrade", category: UpgradeCategory::Pickup, advanced: false, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_pickup_upgrade", display_name: "Advanced Pickup Upgrade", category: UpgradeCategory::Pickup, advanced: true, stack_multiplier: None, filter_slots: 16, magnet_range: None, toggleable: true },
    // Filter
    UpgradeSpec { path: "filter_upgrade", display_name: "Filter Upgrade", category: UpgradeCategory::Filter, advanced: false, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_filter_upgrade", display_name: "Advanced Filter Upgrade", category: UpgradeCategory::Filter, advanced: true, stack_multiplier: None, filter_slots: 16, magnet_range: None, toggleable: true },
    // Magnet
    UpgradeSpec { path: "magnet_upgrade", display_name: "Magnet Upgrade", category: UpgradeCategory::Magnet, advanced: false, stack_multiplier: None, filter_slots: 9, magnet_range: Some(3), toggleable: true },
    UpgradeSpec { path: "advanced_magnet_upgrade", display_name: "Advanced Magnet Upgrade", category: UpgradeCategory::Magnet, advanced: true, stack_multiplier: None, filter_slots: 16, magnet_range: Some(5), toggleable: true },
    // Feeding
    UpgradeSpec { path: "feeding_upgrade", display_name: "Feeding Upgrade", category: UpgradeCategory::Feeding, advanced: false, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_feeding_upgrade", display_name: "Advanced Feeding Upgrade", category: UpgradeCategory::Feeding, advanced: true, stack_multiplier: None, filter_slots: 16, magnet_range: None, toggleable: true },
    // Compacting
    UpgradeSpec { path: "compacting_upgrade", display_name: "Compacting Upgrade", category: UpgradeCategory::Compacting, advanced: false, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_compacting_upgrade", display_name: "Advanced Compacting Upgrade", category: UpgradeCategory::Compacting, advanced: true, stack_multiplier: None, filter_slots: 16, magnet_range: None, toggleable: true },
    // Void
    UpgradeSpec { path: "void_upgrade", display_name: "Void Upgrade", category: UpgradeCategory::Void, advanced: false, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_void_upgrade", display_name: "Advanced Void Upgrade", category: UpgradeCategory::Void, advanced: true, stack_multiplier: None, filter_slots: 16, magnet_range: None, toggleable: true },
    // Restock
    UpgradeSpec { path: "restock_upgrade", display_name: "Restock Upgrade", category: UpgradeCategory::Restock, advanced: false, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_restock_upgrade", display_name: "Advanced Restock Upgrade", category: UpgradeCategory::Restock, advanced: true, stack_multiplier: None, filter_slots: 16, magnet_range: None, toggleable: true },
    // Deposit
    UpgradeSpec { path: "deposit_upgrade", display_name: "Deposit Upgrade", category: UpgradeCategory::Deposit, advanced: false, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_deposit_upgrade", display_name: "Advanced Deposit Upgrade", category: UpgradeCategory::Deposit, advanced: true, stack_multiplier: None, filter_slots: 16, magnet_range: None, toggleable: true },
    // Refill
    UpgradeSpec { path: "refill_upgrade", display_name: "Refill Upgrade", category: UpgradeCategory::Refill, advanced: false, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_refill_upgrade", display_name: "Advanced Refill Upgrade", category: UpgradeCategory::Refill, advanced: true, stack_multiplier: None, filter_slots: 16, magnet_range: None, toggleable: true },
    // Inception & Everlasting
    UpgradeSpec { path: "inception_upgrade", display_name: "Inception Upgrade", category: UpgradeCategory::Inception, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "everlasting_upgrade", display_name: "Everlasting Upgrade", category: UpgradeCategory::Everlasting, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    // Cooking
    UpgradeSpec { path: "smelting_upgrade", display_name: "Smelting Upgrade", category: UpgradeCategory::Cooking, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "auto_smelting_upgrade", display_name: "Auto-Smelting Upgrade", category: UpgradeCategory::Cooking, advanced: true, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "smoking_upgrade", display_name: "Smoking Upgrade", category: UpgradeCategory::Cooking, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "auto_smoking_upgrade", display_name: "Auto-Smoking Upgrade", category: UpgradeCategory::Cooking, advanced: true, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "blasting_upgrade", display_name: "Blasting Upgrade", category: UpgradeCategory::Cooking, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "auto_blasting_upgrade", display_name: "Auto-Blasting Upgrade", category: UpgradeCategory::Cooking, advanced: true, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    // Utility benches
    UpgradeSpec { path: "crafting_upgrade", display_name: "Crafting Upgrade", category: UpgradeCategory::Utility, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stonecutter_upgrade", display_name: "Stonecutter Upgrade", category: UpgradeCategory::Utility, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "anvil_upgrade", display_name: "Anvil Upgrade", category: UpgradeCategory::Utility, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "smithing_upgrade", display_name: "Smithing Upgrade", category: UpgradeCategory::Utility, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    // Stack upgrades & downgrades (exact ModItems multipliers)
    UpgradeSpec { path: "stack_upgrade_starter_tier", display_name: "Stack Upgrade Starter Tier", category: UpgradeCategory::Stack, advanced: false, stack_multiplier: Some(1.5), filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_tier_1", display_name: "Stack Upgrade Tier 1", category: UpgradeCategory::Stack, advanced: false, stack_multiplier: Some(2.0), filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_tier_2", display_name: "Stack Upgrade Tier 2", category: UpgradeCategory::Stack, advanced: false, stack_multiplier: Some(4.0), filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_tier_3", display_name: "Stack Upgrade Tier 3", category: UpgradeCategory::Stack, advanced: false, stack_multiplier: Some(8.0), filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_tier_4", display_name: "Stack Upgrade Tier 4", category: UpgradeCategory::Stack, advanced: false, stack_multiplier: Some(16.0), filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_omega_tier", display_name: "Stack Upgrade Omega Tier", category: UpgradeCategory::Stack, advanced: true, stack_multiplier: Some(2_147_483_647.0), filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_downgrade_tier_1", display_name: "Stack Downgrade Tier 1", category: UpgradeCategory::Stack, advanced: false, stack_multiplier: Some(0.125), filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_downgrade_tier_2", display_name: "Stack Downgrade Tier 2", category: UpgradeCategory::Stack, advanced: false, stack_multiplier: Some(0.0625), filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_downgrade_tier_3", display_name: "Stack Downgrade Tier 3", category: UpgradeCategory::Stack, advanced: false, stack_multiplier: Some(0.03125), filter_slots: 0, magnet_range: None, toggleable: false },
    // Stack conversion items
    UpgradeSpec { path: "stack_upgrade_starter_tier_to_tier_1_conversion", display_name: "Stack Upgrade Starter to T1 Conversion", category: UpgradeCategory::StackConversion, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_starter_tier_to_tier_2_conversion", display_name: "Stack Upgrade Starter to T2 Conversion", category: UpgradeCategory::StackConversion, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_starter_tier_to_tier_3_conversion", display_name: "Stack Upgrade Starter to T3 Conversion", category: UpgradeCategory::StackConversion, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_starter_tier_to_tier_4_conversion", display_name: "Stack Upgrade Starter to T4 Conversion", category: UpgradeCategory::StackConversion, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_tier_1_to_tier_2_conversion", display_name: "Stack Upgrade T1 to T2 Conversion", category: UpgradeCategory::StackConversion, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_tier_1_to_tier_3_conversion", display_name: "Stack Upgrade T1 to T3 Conversion", category: UpgradeCategory::StackConversion, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_tier_1_to_tier_4_conversion", display_name: "Stack Upgrade T1 to T4 Conversion", category: UpgradeCategory::StackConversion, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_tier_2_to_tier_3_conversion", display_name: "Stack Upgrade T2 to T3 Conversion", category: UpgradeCategory::StackConversion, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_tier_2_to_tier_4_conversion", display_name: "Stack Upgrade T2 to T4 Conversion", category: UpgradeCategory::StackConversion, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "stack_upgrade_tier_3_to_tier_4_conversion", display_name: "Stack Upgrade T3 to T4 Conversion", category: UpgradeCategory::StackConversion, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    // Jukebox
    UpgradeSpec { path: "jukebox_upgrade", display_name: "Jukebox Upgrade", category: UpgradeCategory::Jukebox, advanced: false, stack_multiplier: None, filter_slots: 1, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_jukebox_upgrade", display_name: "Advanced Jukebox Upgrade", category: UpgradeCategory::Jukebox, advanced: true, stack_multiplier: None, filter_slots: 12, magnet_range: None, toggleable: true },
    // Tool swapper
    UpgradeSpec { path: "tool_swapper_upgrade", display_name: "Tool Swapper Upgrade", category: UpgradeCategory::ToolSwapper, advanced: false, stack_multiplier: None, filter_slots: 8, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_tool_swapper_upgrade", display_name: "Advanced Tool Swapper Upgrade", category: UpgradeCategory::ToolSwapper, advanced: true, stack_multiplier: None, filter_slots: 8, magnet_range: None, toggleable: true },
    // Tank / Battery / Pump / XP Pump
    UpgradeSpec { path: "tank_upgrade", display_name: "Tank Upgrade", category: UpgradeCategory::FluidEnergy, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "battery_upgrade", display_name: "Battery Upgrade", category: UpgradeCategory::FluidEnergy, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "pump_upgrade", display_name: "Pump Upgrade", category: UpgradeCategory::FluidEnergy, advanced: false, stack_multiplier: None, filter_slots: 4, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_pump_upgrade", display_name: "Advanced Pump Upgrade", category: UpgradeCategory::FluidEnergy, advanced: true, stack_multiplier: None, filter_slots: 4, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "xp_pump_upgrade", display_name: "XP Pump Upgrade", category: UpgradeCategory::Xp, advanced: false, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: true },
    // Alchemy
    UpgradeSpec { path: "alchemy_upgrade", display_name: "Alchemy Upgrade", category: UpgradeCategory::Alchemy, advanced: false, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_alchemy_upgrade", display_name: "Advanced Alchemy Upgrade", category: UpgradeCategory::Alchemy, advanced: true, stack_multiplier: None, filter_slots: 16, magnet_range: None, toggleable: true },
    // Infinity
    UpgradeSpec { path: "infinity_upgrade", display_name: "Infinity Upgrade", category: UpgradeCategory::Infinity, advanced: true, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    UpgradeSpec { path: "survival_infinity_upgrade", display_name: "Survival Infinity Upgrade", category: UpgradeCategory::Infinity, advanced: true, stack_multiplier: None, filter_slots: 0, magnet_range: None, toggleable: false },
    // Mob catcher
    UpgradeSpec { path: "mob_catcher_upgrade", display_name: "Mob Catcher Upgrade", category: UpgradeCategory::MobCatcher, advanced: false, stack_multiplier: None, filter_slots: 9, magnet_range: None, toggleable: true },
    UpgradeSpec { path: "advanced_mob_catcher_upgrade", display_name: "Advanced Mob Catcher Upgrade", category: UpgradeCategory::MobCatcher, advanced: true, stack_multiplier: None, filter_slots: 16, magnet_range: None, toggleable: true },
];

/// Look up an upgrade spec by full ID (`sophisticatedbackpacks:magnet_upgrade`) or bare path.
pub fn find_upgrade(raw: &str) -> Option<&'static UpgradeSpec> {
    let s = raw.trim().to_ascii_lowercase();
    let path = s.strip_prefix("sophisticatedbackpacks:").unwrap_or(&s);
    UPGRADE_SPECS.iter().find(|spec| spec.path == path)
}

/// Whether an upgrade item can actually be installed into a backpack upgrade slot.
pub fn is_installable_upgrade(raw: &str) -> bool {
    matches!(
        find_upgrade(raw),
        Some(spec) if !matches!(spec.category, UpgradeCategory::Base | UpgradeCategory::StackConversion)
    )
}

/// Whether an item ID belongs to any of the six backpack tiers.
pub fn is_backpack_item(raw: &str) -> bool {
    BackpackTier::from_id(raw).is_some()
}

/// Validate a Horizon-style namespaced identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Installed upgrade entry inside a backpack's metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledUpgrade {
    /// Bare upgrade path (e.g. `"magnet_upgrade"`).
    pub path: String,
    /// Whether this upgrade is currently enabled.
    pub enabled: bool,
    /// If true, `filter` acts as an allow-list; if false, a block-list.
    pub allow_list: bool,
    /// Optional filtered item IDs (capped at `spec.filter_slots`).
    pub filter: Vec<String>,
}

impl InstalledUpgrade {
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            enabled: true,
            allow_list: true,
            filter: Vec::new(),
        }
    }

    pub fn spec(&self) -> Option<&'static UpgradeSpec> {
        find_upgrade(&self.path)
    }

    /// Check whether `item_id` passes this upgrade's filter.
    /// An empty allow-list matches everything for convenience on basic pickup/magnet/feeding.
    pub fn matches_item(&self, item_id: &str, empty_allow_matches_all: bool) -> bool {
        if self.filter.is_empty() {
            return if self.allow_list {
                empty_allow_matches_all
            } else {
                true
            };
        }
        let contained = self.filter.iter().any(|f| f == item_id);
        if self.allow_list {
            contained
        } else {
            !contained
        }
    }
}

/// Error returned when mutating backpack upgrades.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpgradeError {
    UnknownUpgrade(String),
    NotInstallable(String),
    SlotsFull { max: usize },
    InvalidSlot { slot: usize, count: usize },
    NotToggleable(String),
    NoFilterSupport,
    FilterFull { max: usize },
}

/// Persistent per-backpack configuration & installed upgrade state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackpackMeta {
    pub main_color: u32,
    pub accent_color: u32,
    pub upgrades: Vec<InstalledUpgrade>,
    /// Stored tank fluid amount in mB (for tank upgrade metadata tracking).
    pub tank_mb: u64,
    /// Stored battery energy in FE (for battery upgrade metadata tracking).
    pub battery_fe: u64,
}

impl Default for BackpackMeta {
    fn default() -> Self {
        Self {
            main_color: DEFAULT_MAIN_COLOR,
            accent_color: DEFAULT_ACCENT_COLOR,
            upgrades: Vec::new(),
            tank_mb: 0,
            battery_fe: 0,
        }
    }
}

impl BackpackMeta {
    /// Install an upgrade into this backpack, enforcing the tier's upgrade slot count.
    pub fn install_upgrade(&mut self, tier: BackpackTier, raw_id: &str) -> Result<usize, UpgradeError> {
        let Some(spec) = find_upgrade(raw_id) else {
            return Err(UpgradeError::UnknownUpgrade(raw_id.to_string()));
        };
        if !is_installable_upgrade(spec.path) {
            return Err(UpgradeError::NotInstallable(spec.path.to_string()));
        }
        if self.upgrades.len() >= tier.upgrade_slots() {
            return Err(UpgradeError::SlotsFull {
                max: tier.upgrade_slots(),
            });
        }
        self.upgrades.push(InstalledUpgrade::new(spec.path));
        Ok(self.upgrades.len() - 1)
    }

    /// Remove and return the installed upgrade at `slot`.
    pub fn remove_upgrade(&mut self, slot: usize) -> Result<InstalledUpgrade, UpgradeError> {
        if slot >= self.upgrades.len() {
            return Err(UpgradeError::InvalidSlot {
                slot,
                count: self.upgrades.len(),
            });
        }
        Ok(self.upgrades.remove(slot))
    }

    /// Toggle an installed upgrade ON/OFF, returning its new enabled state.
    pub fn toggle_upgrade(&mut self, slot: usize) -> Result<bool, UpgradeError> {
        let count = self.upgrades.len();
        let Some(up) = self.upgrades.get_mut(slot) else {
            return Err(UpgradeError::InvalidSlot { slot, count });
        };
        if let Some(spec) = up.spec()
            && !spec.toggleable
        {
            return Err(UpgradeError::NotToggleable(up.path.clone()));
        }
        up.enabled = !up.enabled;
        Ok(up.enabled)
    }

    /// Toggle an item ID inside the first upgrade that supports filters (add if absent, remove if present).
    pub fn toggle_filter_item(&mut self, item_id: &str) -> Result<(String, bool), UpgradeError> {
        let normalized = normalize_id(item_id);
        let Some(up) = self
            .upgrades
            .iter_mut()
            .find(|u| u.spec().is_some_and(|s| s.filter_slots > 0))
        else {
            return Err(UpgradeError::NoFilterSupport);
        };
        if let Some(idx) = up.filter.iter().position(|x| x == &normalized) {
            up.filter.remove(idx);
            return Ok((up.path.clone(), false));
        }
        let max = up.spec().map_or(0, |s| s.filter_slots);
        if up.filter.len() >= max {
            return Err(UpgradeError::FilterFull { max });
        }
        up.filter.push(normalized);
        Ok((up.path.clone(), true))
    }

    /// Toggle allow-list / block-list mode on the first upgrade that supports filters.
    /// Returns `(upgrade_path, new_allow_list)`.
    pub fn toggle_filter_mode(&mut self) -> Result<(String, bool), UpgradeError> {
        let Some(up) = self
            .upgrades
            .iter_mut()
            .find(|u| u.spec().is_some_and(|s| s.filter_slots > 0))
        else {
            return Err(UpgradeError::NoFilterSupport);
        };
        up.allow_list = !up.allow_list;
        Ok((up.path.clone(), up.allow_list))
    }

    /// Whether an active upgrade of `category` is installed.
    pub fn has_enabled(&self, category: UpgradeCategory) -> bool {
        self.upgrades
            .iter()
            .any(|u| u.enabled && u.spec().is_some_and(|s| s.category == category))
    }

    /// Whether an Everlasting Upgrade is installed (prevents dropped backpack despawn).
    pub fn has_everlasting(&self) -> bool {
        self.upgrades
            .iter()
            .any(|u| u.spec().is_some_and(|s| s.category == UpgradeCategory::Everlasting))
    }

    /// Returns the best enabled magnet range (`3` basic, `5` advanced), or `None`.
    pub fn magnet_range(&self) -> Option<i32> {
        self.upgrades
            .iter()
            .filter(|u| u.enabled)
            .filter_map(|u| u.spec().and_then(|s| s.magnet_range))
            .max()
    }

    /// Multiplicative stack size multiplier across all installed stack upgrades/downgrades.
    pub fn stack_multiplier(&self) -> f64 {
        let mut mult = 1.0_f64;
        for u in &self.upgrades {
            if let Some(m) = u.spec().and_then(|s| s.stack_multiplier) {
                mult *= m;
                if mult >= i32::MAX as f64 {
                    return i32::MAX as f64;
                }
            }
        }
        mult.max(0.03125)
    }

    /// Effective per-slot item limit given a base vanilla max stack size (`1`, `16`, or `64`).
    pub fn effective_slot_limit(&self, base_max_stack: u32) -> u32 {
        let scaled = (f64::from(base_max_stack) * self.stack_multiplier()).floor();
        if !scaled.is_finite() || scaled >= f64::from(i32::MAX) {
            i32::MAX as u32
        } else {
            (scaled as u32).max(1)
        }
    }

    /// Whether another backpack may be inserted into this backpack.
    pub fn can_insert_item(&self, item_id: &str) -> bool {
        if is_backpack_item(item_id) {
            return self.has_enabled(UpgradeCategory::Inception);
        }
        true
    }

    /// Computed Tank Upgrade capacity in mB (`4000 * rows * max(1, stack_mult * 5)`).
    pub fn tank_capacity_mb(&self, tier: BackpackTier) -> u64 {
        if !self.upgrades.iter().any(|u| u.path == "tank_upgrade") {
            return 0;
        }
        let mult = (self.stack_multiplier() * TANK_STACK_MULTIPLIER_RATIO).max(1.0);
        let raw = (TANK_CAPACITY_PER_ROW_MB * tier.slot_rows() as u64) as f64 * mult;
        raw.min(u64::MAX as f64) as u64
    }

    /// Computed Battery Upgrade capacity in FE (`10000 * rows * max(1, stack_mult * 5)`).
    pub fn battery_capacity_fe(&self, tier: BackpackTier) -> u64 {
        if !self.upgrades.iter().any(|u| u.path == "battery_upgrade") {
            return 0;
        }
        let mult = (self.stack_multiplier() * BATTERY_STACK_MULTIPLIER_RATIO).max(1.0);
        let raw = (BATTERY_ENERGY_PER_ROW_FE * tier.slot_rows() as u64) as f64 * mult;
        raw.min(u64::MAX as f64) as u64
    }

    /// First enabled feeding upgrade filter check.
    pub fn should_feed(&self, food_id: &str) -> bool {
        self.upgrades
            .iter()
            .filter(|u| u.enabled && u.spec().is_some_and(|s| s.category == UpgradeCategory::Feeding))
            .any(|u| u.matches_item(food_id, true))
    }

    /// Whether an item should be voided by an enabled void upgrade.
    /// Note: empty allow-list on a void upgrade intentionally matches NOTHING (safety!).
    pub fn should_void(&self, item_id: &str) -> bool {
        self.upgrades
            .iter()
            .filter(|u| u.enabled && u.spec().is_some_and(|s| s.category == UpgradeCategory::Void))
            .any(|u| u.matches_item(item_id, false))
    }

    /// Whether an item may be pulled in by an enabled magnet upgrade.
    pub fn should_magnet(&self, item_id: &str) -> bool {
        if !self.can_insert_item(item_id) {
            return false;
        }
        self.upgrades
            .iter()
            .filter(|u| u.enabled && u.spec().is_some_and(|s| s.category == UpgradeCategory::Magnet))
            .any(|u| u.matches_item(item_id, true))
    }

    /// Whether a picked-up ground item may be routed into this backpack by an enabled pickup upgrade.
    pub fn should_pickup(&self, item_id: &str) -> bool {
        if !self.can_insert_item(item_id) {
            return false;
        }
        self.upgrades
            .iter()
            .filter(|u| u.enabled && u.spec().is_some_and(|s| s.category == UpgradeCategory::Pickup))
            .any(|u| u.matches_item(item_id, true))
    }

    /// Whether an item matches an enabled compacting upgrade filter.
    pub fn should_compact(&self, item_id: &str) -> bool {
        self.upgrades
            .iter()
            .filter(|u| u.enabled && u.spec().is_some_and(|s| s.category == UpgradeCategory::Compacting))
            .any(|u| u.matches_item(item_id, true))
    }

    /// Whether an item matches an enabled refill upgrade filter.
    pub fn should_refill(&self, item_id: &str) -> bool {
        self.upgrades
            .iter()
            .filter(|u| u.enabled && u.spec().is_some_and(|s| s.category == UpgradeCategory::Refill))
            .any(|u| u.matches_item(item_id, true))
    }

    /// Deterministic compact encoding stored in `minecraft:custom_data.sbp_meta`.
    /// Format: `v1;main_hex;accent_hex;tank_mb;battery_fe;path:en:allow:f1|f2,...`
    pub fn encode(&self) -> String {
        let mut ups = Vec::with_capacity(self.upgrades.len());
        for u in &self.upgrades {
            let filters = u.filter.join("|");
            ups.push(format!(
                "{}:{}:{}:{}",
                u.path,
                u8::from(u.enabled),
                u8::from(u.allow_list),
                filters
            ));
        }
        format!(
            "v1;{:06x};{:06x};{};{};{}",
            self.main_color & 0xFFFFFF,
            self.accent_color & 0xFFFFFF,
            self.tank_mb,
            self.battery_fe,
            ups.join(",")
        )
    }

    /// Decode metadata produced by [`BackpackMeta::encode`]. Returns default on malformed input.
    pub fn decode(raw: &str) -> Self {
        let mut parts = raw.splitn(6, ';');
        let Some("v1") = parts.next() else {
            return Self::default();
        };
        let main_color = parts
            .next()
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .unwrap_or(DEFAULT_MAIN_COLOR);
        let accent_color = parts
            .next()
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .unwrap_or(DEFAULT_ACCENT_COLOR);
        let tank_mb = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let battery_fe = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let mut upgrades = Vec::new();
        if let Some(list) = parts.next()
            && !list.is_empty()
        {
            for entry in list.split(',') {
                let mut fields = entry.splitn(4, ':');
                let Some(path) = fields.next() else { continue };
                if find_upgrade(path).is_none() {
                    continue;
                }
                let enabled = fields.next().map_or(true, |v| v != "0");
                let allow_list = fields.next().map_or(true, |v| v != "0");
                let filter = fields
                    .next()
                    .filter(|s| !s.is_empty())
                    .map(|s| {
                        s.split('|')
                            .filter(|x| !x.is_empty())
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                upgrades.push(InstalledUpgrade {
                    path: path.to_string(),
                    enabled,
                    allow_list,
                    filter,
                });
            }
        }
        Self {
            main_color,
            accent_color,
            upgrades,
            tank_mb,
            battery_fe,
        }
    }
}

/// Normalize an item ID to explicit `minecraft:` namespace when bare.
pub fn normalize_id(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.contains(':') {
        trimmed
    } else {
        format!("minecraft:{trimmed}")
    }
}

/// Vanilla-style dye color mixing (averages current RGB with dye RGBs).
pub fn mix_dye_colors(base_rgb: u32, dye_rgbs: &[u32]) -> u32 {
    if dye_rgbs.is_empty() {
        return base_rgb & 0xFFFFFF;
    }
    let mut r = ((base_rgb >> 16) & 0xFF) as u32;
    let mut g = ((base_rgb >> 8) & 0xFF) as u32;
    let mut b = (base_rgb & 0xFF) as u32;
    for &c in dye_rgbs {
        r += (c >> 16) & 0xFF;
        g += (c >> 8) & 0xFF;
        b += c & 0xFF;
    }
    let count = (dye_rgbs.len() + 1) as u32;
    ((r / count) << 16) | ((g / count) << 8) | (b / count)
}

/// Vanilla comparator analog signal (`0..=15`) from filled slot ratios `(count, max_stack)`.
pub fn comparator_signal(total_slots: usize, slots: &[(u32, u32)]) -> u8 {
    if total_slots == 0 || slots.is_empty() {
        return 0;
    }
    let mut sum = 0.0_f32;
    let mut nonempty = 0usize;
    for &(count, max_stack) in slots {
        if count > 0 {
            nonempty += 1;
            let cap = max_stack.max(1) as f32;
            sum += (count as f32 / cap).min(1.0);
        }
    }
    if nonempty == 0 {
        return 0;
    }
    let avg = sum / total_slots as f32;
    (avg * 14.0).floor() as u8 + 1
}

/// Reversible compacting rule (`count` of `input` -> `1` of `output`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactRule {
    pub input: &'static str,
    pub count: u32,
    pub output: &'static str,
}

/// Built-in vanilla 3×3 / 2×2 compacting rules used by the Compacting Upgrade.
pub const COMPACT_RULES: &[CompactRule] = &[
    // Nuggets -> Ingots
    CompactRule { input: "minecraft:iron_nugget", count: 9, output: "minecraft:iron_ingot" },
    CompactRule { input: "minecraft:gold_nugget", count: 9, output: "minecraft:gold_ingot" },
    // Ingots/gems -> Blocks
    CompactRule { input: "minecraft:iron_ingot", count: 9, output: "minecraft:iron_block" },
    CompactRule { input: "minecraft:gold_ingot", count: 9, output: "minecraft:gold_block" },
    CompactRule { input: "minecraft:copper_ingot", count: 9, output: "minecraft:copper_block" },
    CompactRule { input: "minecraft:netherite_ingot", count: 9, output: "minecraft:netherite_block" },
    CompactRule { input: "minecraft:diamond", count: 9, output: "minecraft:diamond_block" },
    CompactRule { input: "minecraft:emerald", count: 9, output: "minecraft:emerald_block" },
    CompactRule { input: "minecraft:redstone", count: 9, output: "minecraft:redstone_block" },
    CompactRule { input: "minecraft:lapis_lazuli", count: 9, output: "minecraft:lapis_block" },
    CompactRule { input: "minecraft:coal", count: 9, output: "minecraft:coal_block" },
    CompactRule { input: "minecraft:raw_iron", count: 9, output: "minecraft:raw_iron_block" },
    CompactRule { input: "minecraft:raw_gold", count: 9, output: "minecraft:raw_gold_block" },
    CompactRule { input: "minecraft:raw_copper", count: 9, output: "minecraft:raw_copper_block" },
    // Organic / misc 3x3 & 2x2
    CompactRule { input: "minecraft:wheat", count: 9, output: "minecraft:hay_block" },
    CompactRule { input: "minecraft:bone_meal", count: 9, output: "minecraft:bone_block" },
    CompactRule { input: "minecraft:slime_ball", count: 9, output: "minecraft:slime_block" },
    CompactRule { input: "minecraft:dried_kelp", count: 9, output: "minecraft:dried_kelp_block" },
    CompactRule { input: "minecraft:melon_slice", count: 9, output: "minecraft:melon" },
    CompactRule { input: "minecraft:resin_clump", count: 9, output: "minecraft:resin_block" },
    CompactRule { input: "minecraft:quartz", count: 4, output: "minecraft:quartz_block" },
    CompactRule { input: "minecraft:glowstone_dust", count: 4, output: "minecraft:glowstone" },
    CompactRule { input: "minecraft:snowball", count: 4, output: "minecraft:snow_block" },
    CompactRule { input: "minecraft:clay_ball", count: 4, output: "minecraft:clay" },
    CompactRule { input: "minecraft:brick", count: 4, output: "minecraft:bricks" },
    CompactRule { input: "minecraft:nether_brick", count: 4, output: "minecraft:nether_bricks" },
    CompactRule { input: "minecraft:amethyst_shard", count: 4, output: "minecraft:amethyst_block" },
    CompactRule { input: "minecraft:honeycomb", count: 4, output: "minecraft:honeycomb_block" },
];

/// Look up a compacting rule matching `input_id`.
pub fn find_compact_rule(input_id: &str) -> Option<&'static CompactRule> {
    COMPACT_RULES.iter().find(|r| r.input == input_id)
}

/// Vanilla nutrition values for common foods used by the Feeding Upgrade.
pub fn food_nutrition(item_id: &str) -> Option<(i32, f32)> {
    match item_id {
        "minecraft:golden_carrot" => Some((6, 14.4)),
        "minecraft:cooked_beef" | "minecraft:cooked_porkchop" => Some((8, 12.8)),
        "minecraft:cooked_mutton" | "minecraft:cooked_salmon" => Some((6, 9.6)),
        "minecraft:cooked_chicken" => Some((6, 7.2)),
        "minecraft:cooked_cod" | "minecraft:baked_potato" | "minecraft:bread" => Some((5, 6.0)),
        "minecraft:cooked_rabbit" => Some((5, 6.0)),
        "minecraft:carrot" => Some((3, 3.6)),
        "minecraft:apple" => Some((4, 2.4)),
        "minecraft:melon_slice" | "minecraft:sweet_berries" | "minecraft:glow_berries" => Some((2, 0.4)),
        "minecraft:cookie" => Some((2, 0.4)),
        "minecraft:pumpkin_pie" => Some((8, 4.8)),
        "minecraft:golden_apple" | "minecraft:enchanted_golden_apple" => Some((4, 9.6)),
        "minecraft:mushroom_stew" | "minecraft:beetroot_soup" => Some((6, 7.2)),
        "minecraft:rabbit_stew" => Some((10, 12.0)),
        "minecraft:dried_kelp" => Some((1, 0.6)),
        "minecraft:beetroot" | "minecraft:potato" => Some((1, 1.2)),
        "minecraft:honey_bottle" => Some((6, 1.2)),
        "minecraft:suspicious_stew" => Some((6, 7.2)),
        _ => None,
    }
}

/// Pick the best food item slot to feed a player missing `missing_hunger` food points.
/// Prefers the highest nutrition item that does not waste more than 2 points (or the largest available).
pub fn choose_food_slot(missing_hunger: i32, candidates: &[(usize, &str)], meta: &BackpackMeta) -> Option<(usize, i32)> {
    if missing_hunger <= 0 {
        return None;
    }
    let mut best_exact: Option<(usize, i32)> = None;
    let mut best_any: Option<(usize, i32)> = None;
    for &(slot, id) in candidates {
        if !meta.should_feed(id) {
            continue;
        }
        let Some((nutrition, _sat)) = food_nutrition(id) else {
            continue;
        };
        if best_any.is_none_or(|(_, n)| nutrition > n) {
            best_any = Some((slot, nutrition));
        }
        if nutrition <= missing_hunger + 2 && best_exact.is_none_or(|(_, n)| nutrition > n) {
            best_exact = Some((slot, nutrition));
        }
    }
    best_exact.or(best_any)
}

/// Compute how many XP points to spend to repair `damage` durability (1 XP = 2 durability, max 5 XP/op).
pub fn xp_points_for_mending(damage: u32, available_xp: u32) -> (u32, u32) {
    if damage == 0 || available_xp == 0 {
        return (0, 0);
    }
    let needed = damage.div_ceil(XP_PUMP_DURABILITY_PER_POINT);
    let spent = needed.min(XP_PUMP_MAX_POINTS_PER_OP).min(available_xp);
    let repaired = (spent * XP_PUMP_DURABILITY_PER_POINT).min(damage);
    (spent, repaired)
}

/// Parsed `/sbp` command variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SbpCommand {
    List,
    Info,
    Open,
    Page(usize),
    Give(String),
    Install(String),
    Remove(usize),
    Toggle(usize),
    Filter(String),
    Mode,
}

/// Parse a raw mod command string (with or without leading `/`).
pub fn parse_command(raw: &str) -> Option<SbpCommand> {
    let trimmed = raw.trim().trim_start_matches('/');
    let mut it = trimmed.split_whitespace();
    let root = it.next()?;
    if root != "sbp" && root != "sophisticatedbackpacks" {
        return None;
    }
    match it.next()? {
        "list" => Some(SbpCommand::List),
        "info" => Some(SbpCommand::Info),
        "open" => Some(SbpCommand::Open),
        "page" => {
            let n: usize = it.next()?.parse().ok()?;
            Some(SbpCommand::Page(n.saturating_sub(1)))
        }
        "give" => Some(SbpCommand::Give(it.next()?.to_string())),
        "install" => Some(SbpCommand::Install(it.next()?.to_string())),
        "remove" => Some(SbpCommand::Remove(it.next()?.parse().ok()?)),
        "toggle" => Some(SbpCommand::Toggle(it.next()?.parse().ok()?)),
        "filter" => Some(SbpCommand::Filter(it.next()?.to_string())),
        "mode" => Some(SbpCommand::Mode),
        _ => None,
    }
}
