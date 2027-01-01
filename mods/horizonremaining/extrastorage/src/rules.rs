//! Pure domain rules for ExtraStorage (zero Horizon types; unit-tested in `tests/logic`).
//!
//! All numeric constants and formulas match `ExtraStorage-1.21.1-5.1.0.jar` bytecode:
//! - `CrafterTier`: speed `5^ordinal` (1, 5, 25, 125), rows `3 + 2 * ordinal` (3, 5, 7, 9),
//!   slots `rows * 9` (27, 45, 63, 81).
//! - `AdvancedAutocrafterBlockEntity`: `getTickRate(u) = 10 - u * 2`,
//!   `getSteps(IRON, u) = u + 1`, `getSteps(tier, u) = u * (speed / 5) + speed`.
//! - `Config$AdvancedCrafter`: `base_energy = 15` (range `1..=1000`),
//!   `include_pattern_energy = true`, `uniformly_distribute_processing = false`.
//! - `AdvancedItemStorageVariant`: 256k / 1024k / 4096k / 16384k, energy `(ordinal + 5) * 2`.
//! - `AdvancedFluidStorageVariant`: 16384b / 65536b / 262144b / 1048576b, energy `(ordinal + 5) * 2`.
//! - `AdvancedImporterBlockEntity` / `AdvancedExporterBlockEntity`: 18 filter slots each.

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "extrastorage";

/// Block entity type identifiers.
pub const BE_AUTOCRAFTER: &str = "extrastorage:advanced_autocrafter";
pub const BE_STORAGE_BLOCK: &str = "extrastorage:advanced_storage_block";
pub const BE_CABLE_BUS: &str = "extrastorage:advanced_cable_bus";

/// Custom recipe type identifier.
pub const UPGRADE_RECIPE_TYPE: &str = "extrastorage:upgrade_recipe";

/// Item data component storing serialized storage cell contents on dropped blocks/disks.
pub const STORAGE_COMPONENT: &str = "extrastorage:storage_cell";

/// Number of filter slots in both Advanced Importer and Advanced Exporter.
pub const ADVANCED_FILTER_SLOTS: usize = 18;

/// Maximum speed upgrades matching Refined Storage's 4-slot upgrade container.
pub const MAX_SPEED_UPGRADES: u32 = 4;

/// Energy usage per pattern when `include_pattern_energy` is enabled (matching RS2 default).
pub const ENERGY_PER_PATTERN: u64 = 1;

/// Energy usage per speed upgrade (matching RS2 speed upgrade default).
pub const ENERGY_PER_SPEED_UPGRADE: u64 = 2;

/// Millibuckets per bucket on NeoForge / Horizon.
pub const BUCKET_MB: u64 = 1000;

/// All 14 declared blocks.
pub const ALL_BLOCKS: &[&str] = &[
    "extrastorage:iron_crafter",
    "extrastorage:gold_crafter",
    "extrastorage:diamond_crafter",
    "extrastorage:netherite_crafter",
    "extrastorage:advanced_exporter",
    "extrastorage:advanced_importer",
    "extrastorage:block_256k",
    "extrastorage:block_1024k",
    "extrastorage:block_4096k",
    "extrastorage:block_16384k",
    "extrastorage:block_16384b_fluid",
    "extrastorage:block_65536b_fluid",
    "extrastorage:block_262144b_fluid",
    "extrastorage:block_1048576b_fluid",
];

/// All 18 standalone declared items.
pub const ALL_ITEMS: &[&str] = &[
    "extrastorage:raw_neural_processor",
    "extrastorage:neural_processor",
    "extrastorage:disk_256k",
    "extrastorage:disk_1024k",
    "extrastorage:disk_4096k",
    "extrastorage:disk_16384k",
    "extrastorage:disk_16384b_fluid",
    "extrastorage:disk_65536b_fluid",
    "extrastorage:disk_262144b_fluid",
    "extrastorage:disk_1048576b_fluid",
    "extrastorage:storagepart_256k",
    "extrastorage:storagepart_1024k",
    "extrastorage:storagepart_4096k",
    "extrastorage:storagepart_16384k",
    "extrastorage:storagepart_16384b_fluid",
    "extrastorage:storagepart_65536b_fluid",
    "extrastorage:storagepart_262144b_fluid",
    "extrastorage:storagepart_1048576b_fluid",
];

/// Validate a Horizon resource identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Six-way block direction matching ExtraStorage's `direction` blockstate property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Facing {
    North,
    East,
    South,
    West,
    Up,
    Down,
}

impl Facing {
    pub const ALL: [Facing; 6] = [
        Facing::North,
        Facing::East,
        Facing::South,
        Facing::West,
        Facing::Up,
        Facing::Down,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Facing::North => "north",
            Facing::East => "east",
            Facing::South => "south",
            Facing::West => "west",
            Facing::Up => "up",
            Facing::Down => "down",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "north" => Some(Facing::North),
            "east" => Some(Facing::East),
            "south" => Some(Facing::South),
            "west" => Some(Facing::West),
            "up" => Some(Facing::Up),
            "down" => Some(Facing::Down),
            _ => None,
        }
    }

    pub const fn opposite(self) -> Self {
        match self {
            Facing::North => Facing::South,
            Facing::South => Facing::North,
            Facing::East => Facing::West,
            Facing::West => Facing::East,
            Facing::Up => Facing::Down,
            Facing::Down => Facing::Up,
        }
    }

    pub const fn offset(self) -> [i32; 3] {
        match self {
            Facing::North => [0, 0, -1],
            Facing::South => [0, 0, 1],
            Facing::East => [1, 0, 0],
            Facing::West => [-1, 0, 0],
            Facing::Up => [0, 1, 0],
            Facing::Down => [0, -1, 0],
        }
    }
}

/// Advanced autocrafter tier matching `CrafterTier.java`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CrafterTier {
    Iron = 0,
    Gold = 1,
    Diamond = 2,
    Netherite = 3,
}

impl CrafterTier {
    pub const ALL: [CrafterTier; 4] = [
        CrafterTier::Iron,
        CrafterTier::Gold,
        CrafterTier::Diamond,
        CrafterTier::Netherite,
    ];

    pub const fn ordinal(self) -> u32 {
        self as u32
    }

    /// Base crafting speed: `5^ordinal` (1, 5, 25, 125).
    pub const fn crafting_speed(self) -> u32 {
        5u32.pow(self.ordinal())
    }

    /// Pattern inventory rows: `3 + 2 * ordinal` (3, 5, 7, 9).
    pub const fn rows_of_slots(self) -> u32 {
        3 + 2 * self.ordinal()
    }

    /// Total pattern slots: `rows * 9` (27, 45, 63, 81).
    pub const fn pattern_slots(self) -> u32 {
        self.rows_of_slots() * 9
    }

    /// Unprefixed registry path (`iron_crafter`, etc.).
    pub const fn id(self) -> &'static str {
        match self {
            CrafterTier::Iron => "iron_crafter",
            CrafterTier::Gold => "gold_crafter",
            CrafterTier::Diamond => "diamond_crafter",
            CrafterTier::Netherite => "netherite_crafter",
        }
    }

    /// Full namespaced block id (`extrastorage:iron_crafter`, etc.).
    pub const fn block_id(self) -> &'static str {
        match self {
            CrafterTier::Iron => "extrastorage:iron_crafter",
            CrafterTier::Gold => "extrastorage:gold_crafter",
            CrafterTier::Diamond => "extrastorage:diamond_crafter",
            CrafterTier::Netherite => "extrastorage:netherite_crafter",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            CrafterTier::Iron => "Iron Autocrafter",
            CrafterTier::Gold => "Gold Autocrafter",
            CrafterTier::Diamond => "Diamond Autocrafter",
            CrafterTier::Netherite => "Netherite Autocrafter",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        let low = s.to_ascii_lowercase();
        let key = low.strip_prefix("extrastorage:").unwrap_or(&low);
        match key {
            "iron" | "iron_crafter" => Some(CrafterTier::Iron),
            "gold" | "gold_crafter" => Some(CrafterTier::Gold),
            "diamond" | "diamond_crafter" => Some(CrafterTier::Diamond),
            "netherite" | "netherite_crafter" => Some(CrafterTier::Netherite),
            _ => None,
        }
    }

    /// Exact steps-per-operation formula from `AdvancedAutocrafterBlockEntity.getSteps`.
    pub fn steps(self, speed_upgrades: u32) -> u32 {
        let u = speed_upgrades.min(MAX_SPEED_UPGRADES);
        let speed = self.crafting_speed();
        if self == CrafterTier::Iron {
            u + speed
        } else {
            u * (speed / 5) + speed
        }
    }

    /// Exact tick interval from `AdvancedAutocrafterBlockEntity.getTickRate`.
    pub fn tick_rate(speed_upgrades: u32) -> u32 {
        let u = speed_upgrades.min(MAX_SPEED_UPGRADES);
        10u32.saturating_sub(u * 2).max(1)
    }
}

/// Server config matching `Config$AdvancedCrafter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrafterConfig {
    /// Minimum energy consumed per tick (`1..=1000`, default `15`).
    pub base_energy: u64,
    /// Include inserted pattern count in energy consumption (default `true`).
    pub include_pattern_energy: bool,
    /// Cap effective crafting speed to available target inventory slots (default `false`).
    pub uniformly_distribute_processing: bool,
}

impl Default for CrafterConfig {
    fn default() -> Self {
        Self {
            base_energy: 15,
            include_pattern_energy: true,
            uniformly_distribute_processing: false,
        }
    }
}

impl CrafterConfig {
    pub fn new(base_energy: u64, include_pattern_energy: bool, uniformly_distribute_processing: bool) -> Self {
        Self {
            base_energy: base_energy.clamp(1, 1000),
            include_pattern_energy,
            uniformly_distribute_processing,
        }
    }

    pub fn energy_usage(&self, pattern_count: u32, upgrade_energy: u64) -> u64 {
        let pat_e = if self.include_pattern_energy {
            u64::from(pattern_count) * ENERGY_PER_PATTERN
        } else {
            0
        };
        self.base_energy.saturating_add(pat_e).saturating_add(upgrade_energy)
    }

    pub fn effective_steps(&self, tier: CrafterTier, speed_upgrades: u32, available_slots: Option<u32>) -> u32 {
        let raw = tier.steps(speed_upgrades);
        if self.uniformly_distribute_processing
            && let Some(avail) = available_slots
        {
            return raw.min(avail.max(1));
        }
        raw
    }
}

/// Persistent state for a placed Advanced Autocrafter block entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrafterState {
    pub tier: CrafterTier,
    pub direction: Facing,
    pub active: bool,
    pub locked: bool,
    pub custom_name: Option<String>,
    pub speed_upgrades: u32,
    pub pattern_count: u32,
    pub tick_counter: u32,
    pub total_crafts: u64,
}

impl CrafterState {
    pub fn new(tier: CrafterTier) -> Self {
        Self {
            tier,
            direction: Facing::North,
            active: true,
            locked: false,
            custom_name: None,
            speed_upgrades: 0,
            pattern_count: 0,
            tick_counter: 0,
            total_crafts: 0,
        }
    }

    pub fn toggle_lock(&mut self) -> bool {
        self.locked = !self.locked;
        self.active = !self.locked;
        self.locked
    }

    pub fn add_speed_upgrade(&mut self) -> bool {
        if self.speed_upgrades >= MAX_SPEED_UPGRADES {
            return false;
        }
        self.speed_upgrades += 1;
        true
    }

    pub fn remove_speed_upgrade(&mut self) -> bool {
        if self.speed_upgrades == 0 {
            return false;
        }
        self.speed_upgrades -= 1;
        true
    }

    pub fn add_pattern(&mut self) -> bool {
        if self.pattern_count >= self.tier.pattern_slots() {
            return false;
        }
        self.pattern_count += 1;
        true
    }

    pub fn remove_pattern(&mut self) -> bool {
        if self.pattern_count == 0 {
            return false;
        }
        self.pattern_count -= 1;
        true
    }

    pub fn energy_usage(&self, cfg: &CrafterConfig) -> u64 {
        let upgrade_e = u64::from(self.speed_upgrades) * ENERGY_PER_SPEED_UPGRADE;
        cfg.energy_usage(self.pattern_count, upgrade_e)
    }

    pub fn tick_rate(&self) -> u32 {
        CrafterTier::tick_rate(self.speed_upgrades)
    }

    pub fn steps(&self, cfg: &CrafterConfig, available_slots: Option<u32>) -> u32 {
        cfg.effective_steps(self.tier, self.speed_upgrades, available_slots)
    }

    /// Advance by one server tick. Returns number of crafting steps executed this tick.
    pub fn tick(&mut self, cfg: &CrafterConfig, available_slots: Option<u32>) -> u32 {
        if !self.active || self.locked || self.pattern_count == 0 {
            return 0;
        }
        self.tick_counter += 1;
        let rate = self.tick_rate();
        if self.tick_counter >= rate {
            self.tick_counter = 0;
            let did = self.steps(cfg, available_slots);
            self.total_crafts = self.total_crafts.saturating_add(u64::from(did));
            did
        } else {
            0
        }
    }

    pub fn encode(&self) -> String {
        let name = self.custom_name.as_deref().unwrap_or("").replace('|', "");
        format!(
            "v1|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.tier.id(),
            self.direction.as_str(),
            u8::from(self.active),
            u8::from(self.locked),
            self.speed_upgrades,
            self.pattern_count,
            self.tick_counter,
            self.total_crafts,
            name
        )
    }

    pub fn decode(s: &str) -> Option<Self> {
        let parts: Vec<&str> = s.splitn(10, '|').collect();
        if parts.len() != 10 || parts[0] != "v1" {
            return None;
        }
        let tier = CrafterTier::from_name(parts[1])?;
        let direction = Facing::parse(parts[2]).unwrap_or(Facing::North);
        let active = parts[3] == "1";
        let locked = parts[4] == "1";
        let speed_upgrades = parts[5].parse::<u32>().ok()?.min(MAX_SPEED_UPGRADES);
        let pattern_count = parts[6].parse::<u32>().ok()?.min(tier.pattern_slots());
        let tick_counter = parts[7].parse::<u32>().ok()?;
        let total_crafts = parts[8].parse::<u64>().ok()?;
        let custom_name = if parts[9].is_empty() {
            None
        } else {
            Some(parts[9].to_string())
        };
        Some(Self {
            tier,
            direction,
            active,
            locked,
            custom_name,
            speed_upgrades,
            pattern_count,
            tick_counter,
            total_crafts,
        })
    }
}

/// Advanced item storage tier matching `AdvancedItemStorageVariant.java`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ItemStorageVariant {
    Tier5 = 0, // 256k
    Tier6 = 1, // 1024k
    Tier7 = 2, // 4096k
    Tier8 = 3, // 16384k
}

impl ItemStorageVariant {
    pub const ALL: [ItemStorageVariant; 4] = [
        ItemStorageVariant::Tier5,
        ItemStorageVariant::Tier6,
        ItemStorageVariant::Tier7,
        ItemStorageVariant::Tier8,
    ];

    pub const fn ordinal(self) -> u64 {
        self as u64
    }

    pub const fn label(self) -> &'static str {
        match self {
            ItemStorageVariant::Tier5 => "256k",
            ItemStorageVariant::Tier6 => "1024k",
            ItemStorageVariant::Tier7 => "4096k",
            ItemStorageVariant::Tier8 => "16384k",
        }
    }

    /// Capacity in items: `k * 1000` (exact bytecode: `ldc2_w 1000l; lmul`).
    pub const fn capacity(self) -> u64 {
        match self {
            ItemStorageVariant::Tier5 => 256_000,
            ItemStorageVariant::Tier6 => 1_024_000,
            ItemStorageVariant::Tier7 => 4_096_000,
            ItemStorageVariant::Tier8 => 16_384_000,
        }
    }

    /// Energy usage: `(ordinal + 5) * 2` (10, 12, 14, 16 FE/t).
    pub const fn energy_usage(self) -> u64 {
        (self.ordinal() + 5) * 2
    }

    pub const fn block_id(self) -> &'static str {
        match self {
            ItemStorageVariant::Tier5 => "extrastorage:block_256k",
            ItemStorageVariant::Tier6 => "extrastorage:block_1024k",
            ItemStorageVariant::Tier7 => "extrastorage:block_4096k",
            ItemStorageVariant::Tier8 => "extrastorage:block_16384k",
        }
    }

    pub const fn disk_id(self) -> &'static str {
        match self {
            ItemStorageVariant::Tier5 => "extrastorage:disk_256k",
            ItemStorageVariant::Tier6 => "extrastorage:disk_1024k",
            ItemStorageVariant::Tier7 => "extrastorage:disk_4096k",
            ItemStorageVariant::Tier8 => "extrastorage:disk_16384k",
        }
    }

    pub const fn part_id(self) -> &'static str {
        match self {
            ItemStorageVariant::Tier5 => "extrastorage:storagepart_256k",
            ItemStorageVariant::Tier6 => "extrastorage:storagepart_1024k",
            ItemStorageVariant::Tier7 => "extrastorage:storagepart_4096k",
            ItemStorageVariant::Tier8 => "extrastorage:storagepart_16384k",
        }
    }

    pub fn from_any_id(id: &str) -> Option<Self> {
        let low = id.to_ascii_lowercase();
        let key = low.strip_prefix("extrastorage:").unwrap_or(&low);
        match key {
            "256k" | "block_256k" | "disk_256k" | "storagepart_256k" => Some(Self::Tier5),
            "1024k" | "block_1024k" | "disk_1024k" | "storagepart_1024k" => Some(Self::Tier6),
            "4096k" | "block_4096k" | "disk_4096k" | "storagepart_4096k" => Some(Self::Tier7),
            "16384k" | "block_16384k" | "disk_16384k" | "storagepart_16384k" => Some(Self::Tier8),
            _ => None,
        }
    }
}

/// Advanced fluid storage tier matching `AdvancedFluidStorageVariant.java`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum FluidStorageVariant {
    Tier5 = 0, // 16384b
    Tier6 = 1, // 65536b
    Tier7 = 2, // 262144b
    Tier8 = 3, // 1048576b
}

impl FluidStorageVariant {
    pub const ALL: [FluidStorageVariant; 4] = [
        FluidStorageVariant::Tier5,
        FluidStorageVariant::Tier6,
        FluidStorageVariant::Tier7,
        FluidStorageVariant::Tier8,
    ];

    pub const fn ordinal(self) -> u64 {
        self as u64
    }

    pub const fn label(self) -> &'static str {
        match self {
            FluidStorageVariant::Tier5 => "16384b",
            FluidStorageVariant::Tier6 => "65536b",
            FluidStorageVariant::Tier7 => "262144b",
            FluidStorageVariant::Tier8 => "1048576b",
        }
    }

    pub const fn capacity_buckets(self) -> u64 {
        match self {
            FluidStorageVariant::Tier5 => 16_384,
            FluidStorageVariant::Tier6 => 65_536,
            FluidStorageVariant::Tier7 => 262_144,
            FluidStorageVariant::Tier8 => 1_048_576,
        }
    }

    pub const fn capacity_mb(self) -> u64 {
        self.capacity_buckets() * BUCKET_MB
    }

    /// Energy usage: `(ordinal + 5) * 2` (10, 12, 14, 16 FE/t).
    pub const fn energy_usage(self) -> u64 {
        (self.ordinal() + 5) * 2
    }

    pub const fn block_id(self) -> &'static str {
        match self {
            FluidStorageVariant::Tier5 => "extrastorage:block_16384b_fluid",
            FluidStorageVariant::Tier6 => "extrastorage:block_65536b_fluid",
            FluidStorageVariant::Tier7 => "extrastorage:block_262144b_fluid",
            FluidStorageVariant::Tier8 => "extrastorage:block_1048576b_fluid",
        }
    }

    pub const fn disk_id(self) -> &'static str {
        match self {
            FluidStorageVariant::Tier5 => "extrastorage:disk_16384b_fluid",
            FluidStorageVariant::Tier6 => "extrastorage:disk_65536b_fluid",
            FluidStorageVariant::Tier7 => "extrastorage:disk_262144b_fluid",
            FluidStorageVariant::Tier8 => "extrastorage:disk_1048576b_fluid",
        }
    }

    pub const fn part_id(self) -> &'static str {
        match self {
            FluidStorageVariant::Tier5 => "extrastorage:storagepart_16384b_fluid",
            FluidStorageVariant::Tier6 => "extrastorage:storagepart_65536b_fluid",
            FluidStorageVariant::Tier7 => "extrastorage:storagepart_262144b_fluid",
            FluidStorageVariant::Tier8 => "extrastorage:storagepart_1048576b_fluid",
        }
    }

    pub fn from_any_id(id: &str) -> Option<Self> {
        let low = id.to_ascii_lowercase();
        let key = low.strip_prefix("extrastorage:").unwrap_or(&low);
        match key {
            "16384b" | "16384b_fluid" | "block_16384b_fluid" | "disk_16384b_fluid" | "storagepart_16384b_fluid" => {
                Some(Self::Tier5)
            }
            "65536b" | "65536b_fluid" | "block_65536b_fluid" | "disk_65536b_fluid" | "storagepart_65536b_fluid" => {
                Some(Self::Tier6)
            }
            "262144b" | "262144b_fluid" | "block_262144b_fluid" | "disk_262144b_fluid" | "storagepart_262144b_fluid" => {
                Some(Self::Tier7)
            }
            "1048576b" | "1048576b_fluid" | "block_1048576b_fluid" | "disk_1048576b_fluid" | "storagepart_1048576b_fluid" => {
                Some(Self::Tier8)
            }
            _ => None,
        }
    }
}

/// Unified storage metadata lookup for any ExtraStorage block/disk/part id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageKind {
    Item(ItemStorageVariant),
    Fluid(FluidStorageVariant),
}

impl StorageKind {
    pub fn from_any_id(id: &str) -> Option<Self> {
        if let Some(v) = ItemStorageVariant::from_any_id(id) {
            Some(StorageKind::Item(v))
        } else {
            FluidStorageVariant::from_any_id(id).map(StorageKind::Fluid)
        }
    }

    pub const fn capacity(self) -> u64 {
        match self {
            StorageKind::Item(v) => v.capacity(),
            StorageKind::Fluid(v) => v.capacity_mb(),
        }
    }

    pub const fn energy_usage(self) -> u64 {
        match self {
            StorageKind::Item(v) => v.energy_usage(),
            StorageKind::Fluid(v) => v.energy_usage(),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            StorageKind::Item(v) => v.label(),
            StorageKind::Fluid(v) => v.label(),
        }
    }

    pub const fn unit(self) -> &'static str {
        match self {
            StorageKind::Item(_) => "items",
            StorageKind::Fluid(_) => "mB",
        }
    }

    pub const fn is_fluid(self) -> bool {
        matches!(self, StorageKind::Fluid(_))
    }
}

/// Deterministic stored-resource cell shared by storage blocks and disks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageCell {
    pub is_fluid: bool,
    pub capacity: u64,
    pub used: u64,
    pub entries: BTreeMap<String, u64>,
}

impl StorageCell {
    pub fn new_item(variant: ItemStorageVariant) -> Self {
        Self {
            is_fluid: false,
            capacity: variant.capacity(),
            used: 0,
            entries: BTreeMap::new(),
        }
    }

    pub fn new_fluid(variant: FluidStorageVariant) -> Self {
        Self {
            is_fluid: true,
            capacity: variant.capacity_mb(),
            used: 0,
            entries: BTreeMap::new(),
        }
    }

    pub fn from_kind(kind: StorageKind) -> Self {
        match kind {
            StorageKind::Item(v) => Self::new_item(v),
            StorageKind::Fluid(v) => Self::new_fluid(v),
        }
    }

    pub fn remaining(&self) -> u64 {
        self.capacity.saturating_sub(self.used)
    }

    pub fn fill_ratio(&self) -> f64 {
        if self.capacity == 0 {
            return 1.0;
        }
        (self.used as f64 / self.capacity as f64).clamp(0.0, 1.0)
    }

    /// Insert up to `amount` units of `resource_id`. Returns accepted amount.
    pub fn insert(&mut self, resource_id: &str, amount: u64) -> u64 {
        if amount == 0 || resource_id.is_empty() {
            return 0;
        }
        let accept = amount.min(self.remaining());
        if accept == 0 {
            return 0;
        }
        *self.entries.entry(resource_id.to_string()).or_insert(0) += accept;
        self.used += accept;
        accept
    }

    /// Extract up to `amount` units of `resource_id`. Returns extracted amount.
    pub fn extract(&mut self, resource_id: &str, amount: u64) -> u64 {
        if amount == 0 {
            return 0;
        }
        let Some(stored) = self.entries.get_mut(resource_id) else {
            return 0;
        };
        let take = amount.min(*stored);
        *stored -= take;
        if *stored == 0 {
            self.entries.remove(resource_id);
        }
        self.used = self.used.saturating_sub(take);
        take
    }

    /// Upgrade to a larger tier while preserving all stored resources (`upgrade_recipe` semantics).
    pub fn upgrade_to(&self, new_capacity: u64) -> Result<Self, &'static str> {
        if new_capacity < self.used {
            return Err("target capacity smaller than currently stored amount");
        }
        Ok(Self {
            is_fluid: self.is_fluid,
            capacity: new_capacity,
            used: self.used,
            entries: self.entries.clone(),
        })
    }

    /// Matches `top.extrastorage.occupiedSpace`: `"Occupied space: %s/%s"`.
    pub fn occupied_space_label(&self) -> String {
        format!("Occupied space: {}/{}", self.used, self.capacity)
    }

    /// Compact deterministic serialization for NBT string storage and item component transfer.
    pub fn encode(&self) -> String {
        let mut out = format!("s1|{}|{}|{}", u8::from(self.is_fluid), self.capacity, self.used);
        for (k, v) in &self.entries {
            let safe_k = k.replace(['|', '='], "");
            out.push('|');
            out.push_str(&safe_k);
            out.push('=');
            out.push_str(&v.to_string());
        }
        out
    }

    pub fn decode(s: &str) -> Option<Self> {
        let mut it = s.split('|');
        if it.next()? != "s1" {
            return None;
        }
        let is_fluid = it.next()? == "1";
        let capacity = it.next()?.parse::<u64>().ok()?;
        let _declared_used = it.next()?.parse::<u64>().ok()?;
        let mut entries = BTreeMap::new();
        let mut used = 0u64;
        for pair in it {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=')?;
            let count = v.parse::<u64>().ok()?;
            if count > 0 && !k.is_empty() {
                used = used.saturating_add(count);
                entries.insert(k.to_string(), count);
            }
        }
        Some(Self {
            is_fluid,
            capacity,
            used: used.min(capacity),
            entries,
        })
    }
}

/// Filter matching mode for Advanced Importer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMode {
    Block,
    Allow,
}

impl FilterMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            FilterMode::Block => "block",
            FilterMode::Allow => "allow",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "block" | "blacklist" => Some(FilterMode::Block),
            "allow" | "whitelist" => Some(FilterMode::Allow),
            _ => None,
        }
    }

    pub const fn toggle(self) -> Self {
        match self {
            FilterMode::Block => FilterMode::Allow,
            FilterMode::Allow => FilterMode::Block,
        }
    }
}

/// Scheduling mode for Advanced Exporter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedulingMode {
    Default,
    RoundRobin,
    Random,
}

impl SchedulingMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            SchedulingMode::Default => "default",
            SchedulingMode::RoundRobin => "round_robin",
            SchedulingMode::Random => "random",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "default" => Some(SchedulingMode::Default),
            "round_robin" | "roundrobin" => Some(SchedulingMode::RoundRobin),
            "random" => Some(SchedulingMode::Random),
            _ => None,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            SchedulingMode::Default => SchedulingMode::RoundRobin,
            SchedulingMode::RoundRobin => SchedulingMode::Random,
            SchedulingMode::Random => SchedulingMode::Default,
        }
    }
}

/// State for an Advanced Importer or Advanced Exporter (18 unique filter slots).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CableBusState {
    pub is_exporter: bool,
    pub direction: Facing,
    pub filter_mode: FilterMode,
    pub scheduling_mode: SchedulingMode,
    pub fuzzy_mode: bool,
    pub filters: Vec<String>,
    pub round_robin_cursor: usize,
    pub speed_upgrades: u32,
    pub transferred_total: u64,
}

impl CableBusState {
    pub fn new(is_exporter: bool) -> Self {
        Self {
            is_exporter,
            direction: Facing::North,
            filter_mode: FilterMode::Block,
            scheduling_mode: SchedulingMode::Default,
            fuzzy_mode: false,
            filters: Vec::new(),
            round_robin_cursor: 0,
            speed_upgrades: 0,
            transferred_total: 0,
        }
    }

    /// Toggle `item_id` inside the 18-slot filter. Returns `Ok(true)` if added, `Ok(false)` if removed.
    pub fn toggle_filter(&mut self, item_id: &str) -> Result<bool, &'static str> {
        if let Some(idx) = self.filters.iter().position(|x| x == item_id) {
            self.filters.remove(idx);
            if self.round_robin_cursor >= self.filters.len() {
                self.round_robin_cursor = 0;
            }
            return Ok(false);
        }
        if self.filters.len() >= ADVANCED_FILTER_SLOTS {
            return Err("all 18 filter slots are occupied");
        }
        self.filters.push(item_id.to_string());
        Ok(true)
    }

    pub fn matches_filter(&self, item_id: &str) -> bool {
        let contains = self.filters.iter().any(|f| {
            if self.fuzzy_mode {
                let f_base = f.split('[').next().unwrap_or(f);
                let i_base = item_id.split('[').next().unwrap_or(item_id);
                f_base == i_base
            } else {
                f == item_id
            }
        });
        match self.filter_mode {
            FilterMode::Block => !contains,
            FilterMode::Allow => contains,
        }
    }

    /// Deterministic next export candidate based on `scheduling_mode` and `seed`.
    pub fn next_export_slot(&mut self, seed: u64) -> Option<&str> {
        if self.filters.is_empty() {
            return None;
        }
        let idx = match self.scheduling_mode {
            SchedulingMode::Default => 0,
            SchedulingMode::RoundRobin => {
                let i = self.round_robin_cursor % self.filters.len();
                self.round_robin_cursor = (i + 1) % self.filters.len();
                i
            }
            SchedulingMode::Random => {
                let mixed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (mixed as usize) % self.filters.len()
            }
        };
        self.filters.get(idx).map(String::as_str)
    }

    pub fn encode(&self) -> String {
        let joined = self
            .filters
            .iter()
            .map(|s| s.replace(['|', ','], ""))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "c1|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            u8::from(self.is_exporter),
            self.direction.as_str(),
            self.filter_mode.as_str(),
            self.scheduling_mode.as_str(),
            u8::from(self.fuzzy_mode),
            self.round_robin_cursor,
            self.speed_upgrades,
            self.transferred_total,
            joined
        )
    }

    pub fn decode(s: &str) -> Option<Self> {
        let parts: Vec<&str> = s.splitn(10, '|').collect();
        if parts.len() != 10 || parts[0] != "c1" {
            return None;
        }
        let is_exporter = parts[1] == "1";
        let direction = Facing::parse(parts[2]).unwrap_or(Facing::North);
        let filter_mode = FilterMode::parse(parts[3]).unwrap_or(FilterMode::Block);
        let scheduling_mode = SchedulingMode::parse(parts[4]).unwrap_or(SchedulingMode::Default);
        let fuzzy_mode = parts[5] == "1";
        let round_robin_cursor = parts[6].parse::<usize>().ok().unwrap_or(0);
        let speed_upgrades = parts[7].parse::<u32>().ok().unwrap_or(0).min(MAX_SPEED_UPGRADES);
        let transferred_total = parts[8].parse::<u64>().ok().unwrap_or(0);
        let filters: Vec<String> = if parts[9].is_empty() {
            Vec::new()
        } else {
            parts[9]
                .split(',')
                .filter(|x| !x.is_empty())
                .take(ADVANCED_FILTER_SLOTS)
                .map(str::to_string)
                .collect()
        };
        Some(Self {
            is_exporter,
            direction,
            filter_mode,
            scheduling_mode,
            fuzzy_mode,
            filters,
            round_robin_cursor,
            speed_upgrades,
            transferred_total,
        })
    }
}

/// Resolved `extrastorage:upgrade_recipe` definition (matches all 16 JSON files in the jar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeRecipeDef {
    pub base_candidates: Vec<String>,
    pub storage_part: String,
    pub result_id: String,
    pub result_count: u32,
}

impl UpgradeRecipeDef {
    pub fn matches_pair(&self, a: &str, b: &str) -> bool {
        (self.storage_part == a && self.base_candidates.iter().any(|c| c == b))
            || (self.storage_part == b && self.base_candidates.iter().any(|c| c == a))
    }
}

/// Built-in upgrade recipe table matching the 16 `data/extrastorage/recipe/storage_upgrade/*.json` files.
pub fn resolve_upgrade_recipe(base_id: &str, part_id: &str) -> Option<&'static str> {
    let rs_item_bases = [
        "refinedstorage:1k_storage_disk",
        "refinedstorage:4k_storage_disk",
        "refinedstorage:16k_storage_disk",
        "refinedstorage:64k_storage_disk",
    ];
    let rs_item_blocks = [
        "refinedstorage:1k_storage_block",
        "refinedstorage:4k_storage_block",
        "refinedstorage:16k_storage_block",
        "refinedstorage:64k_storage_block",
    ];
    let rs_fluid_bases = [
        "refinedstorage:64b_fluid_storage_disk",
        "refinedstorage:256b_fluid_storage_disk",
        "refinedstorage:1024b_fluid_storage_disk",
        "refinedstorage:4096b_fluid_storage_disk",
    ];
    let rs_fluid_blocks = [
        "refinedstorage:64b_fluid_storage_block",
        "refinedstorage:256b_fluid_storage_block",
        "refinedstorage:1024b_fluid_storage_block",
        "refinedstorage:4096b_fluid_storage_block",
    ];

    match part_id {
        "extrastorage:storagepart_256k" => {
            if rs_item_bases.contains(&base_id) { Some("extrastorage:disk_256k") }
            else if rs_item_blocks.contains(&base_id) { Some("extrastorage:block_256k") }
            else { None }
        }
        "extrastorage:storagepart_1024k" => {
            if rs_item_bases.contains(&base_id) || base_id == "extrastorage:disk_256k" { Some("extrastorage:disk_1024k") }
            else if rs_item_blocks.contains(&base_id) || base_id == "extrastorage:block_256k" { Some("extrastorage:block_1024k") }
            else { None }
        }
        "extrastorage:storagepart_4096k" => {
            if rs_item_bases.contains(&base_id) || matches!(base_id, "extrastorage:disk_256k" | "extrastorage:disk_1024k") {
                Some("extrastorage:disk_4096k")
            } else if rs_item_blocks.contains(&base_id) || matches!(base_id, "extrastorage:block_256k" | "extrastorage:block_1024k") {
                Some("extrastorage:block_4096k")
            } else { None }
        }
        "extrastorage:storagepart_16384k" => {
            if rs_item_bases.contains(&base_id)
                || matches!(base_id, "extrastorage:disk_256k" | "extrastorage:disk_1024k" | "extrastorage:disk_4096k")
            {
                Some("extrastorage:disk_16384k")
            } else if rs_item_blocks.contains(&base_id)
                || matches!(base_id, "extrastorage:block_256k" | "extrastorage:block_1024k" | "extrastorage:block_4096k")
            {
                Some("extrastorage:block_16384k")
            } else { None }
        }
        "extrastorage:storagepart_16384b_fluid" => {
            if rs_fluid_bases.contains(&base_id) { Some("extrastorage:disk_16384b_fluid") }
            else if rs_fluid_blocks.contains(&base_id) { Some("extrastorage:block_16384b_fluid") }
            else { None }
        }
        "extrastorage:storagepart_65536b_fluid" => {
            if rs_fluid_bases.contains(&base_id) || base_id == "extrastorage:disk_16384b_fluid" {
                Some("extrastorage:disk_65536b_fluid")
            } else if rs_fluid_blocks.contains(&base_id) || base_id == "extrastorage:block_16384b_fluid" {
                Some("extrastorage:block_65536b_fluid")
            } else { None }
        }
        "extrastorage:storagepart_262144b_fluid" => {
            if rs_fluid_bases.contains(&base_id)
                || matches!(base_id, "extrastorage:disk_16384b_fluid" | "extrastorage:disk_65536b_fluid")
            {
                Some("extrastorage:disk_262144b_fluid")
            } else if rs_fluid_blocks.contains(&base_id)
                || matches!(base_id, "extrastorage:block_16384b_fluid" | "extrastorage:block_65536b_fluid")
            {
                Some("extrastorage:block_262144b_fluid")
            } else { None }
        }
        "extrastorage:storagepart_1048576b_fluid" => {
            if rs_fluid_bases.contains(&base_id)
                || matches!(base_id, "extrastorage:disk_16384b_fluid" | "extrastorage:disk_65536b_fluid" | "extrastorage:disk_262144b_fluid")
            {
                Some("extrastorage:disk_1048576b_fluid")
            } else if rs_fluid_blocks.contains(&base_id)
                || matches!(base_id, "extrastorage:block_16384b_fluid" | "extrastorage:block_65536b_fluid" | "extrastorage:block_262144b_fluid")
            {
                Some("extrastorage:block_1048576b_fluid")
            } else { None }
        }
        _ => None,
    }
}

/// Resolve an ExtraStorage self-tag under `refinedstorage:` to its concrete item id.
pub fn resolve_self_storage_tag(tag: &str) -> Option<&'static str> {
    let key = tag.strip_prefix('#').unwrap_or(tag);
    match key {
        "refinedstorage:parts/items/256k" => Some("extrastorage:storagepart_256k"),
        "refinedstorage:parts/items/1024k" => Some("extrastorage:storagepart_1024k"),
        "refinedstorage:parts/items/4096k" => Some("extrastorage:storagepart_4096k"),
        "refinedstorage:parts/items/16384k" => Some("extrastorage:storagepart_16384k"),
        "refinedstorage:parts/fluids/16384b" => Some("extrastorage:storagepart_16384b_fluid"),
        "refinedstorage:parts/fluids/65536b" => Some("extrastorage:storagepart_65536b_fluid"),
        "refinedstorage:parts/fluids/262144b" => Some("extrastorage:storagepart_262144b_fluid"),
        "refinedstorage:parts/fluids/1048576b" => Some("extrastorage:storagepart_1048576b_fluid"),
        "refinedstorage:disks/items/256k" => Some("extrastorage:disk_256k"),
        "refinedstorage:disks/items/1024k" => Some("extrastorage:disk_1024k"),
        "refinedstorage:disks/items/4096k" => Some("extrastorage:disk_4096k"),
        "refinedstorage:disks/items/16384k" => Some("extrastorage:disk_16384k"),
        "refinedstorage:disks/fluids/16384b" => Some("extrastorage:disk_16384b_fluid"),
        "refinedstorage:disks/fluids/65536b" => Some("extrastorage:disk_65536b_fluid"),
        "refinedstorage:disks/fluids/262144b" => Some("extrastorage:disk_262144b_fluid"),
        "refinedstorage:disks/fluids/1048576b" => Some("extrastorage:disk_1048576b_fluid"),
        "refinedstorage:storage_blocks/items/256k" => Some("extrastorage:block_256k"),
        "refinedstorage:storage_blocks/items/1024k" => Some("extrastorage:block_1024k"),
        "refinedstorage:storage_blocks/items/4096k" => Some("extrastorage:block_4096k"),
        "refinedstorage:storage_blocks/items/16384k" => Some("extrastorage:block_16384k"),
        "refinedstorage:storage_blocks/fluids/16384b" => Some("extrastorage:block_16384b_fluid"),
        "refinedstorage:storage_blocks/fluids/65536b" => Some("extrastorage:block_65536b_fluid"),
        "refinedstorage:storage_blocks/fluids/262144b" => Some("extrastorage:block_262144b_fluid"),
        "refinedstorage:storage_blocks/fluids/1048576b" => Some("extrastorage:block_1048576b_fluid"),
        _ => None,
    }
}

/// Return the reclaimed storage part left behind in the crafting grid when upgrading a
/// storage disk or storage block (`ESStorageContainerUpgradeRecipe.getRemainingItems`).
pub fn base_storage_part(item_id: &str) -> Option<&'static str> {
    match item_id {
        "extrastorage:disk_256k" | "extrastorage:block_256k" => Some("extrastorage:storagepart_256k"),
        "extrastorage:disk_1024k" | "extrastorage:block_1024k" => Some("extrastorage:storagepart_1024k"),
        "extrastorage:disk_4096k" | "extrastorage:block_4096k" => Some("extrastorage:storagepart_4096k"),
        "extrastorage:disk_16384k" | "extrastorage:block_16384k" => Some("extrastorage:storagepart_16384k"),
        "extrastorage:disk_16384b_fluid" | "extrastorage:block_16384b_fluid" => Some("extrastorage:storagepart_16384b_fluid"),
        "extrastorage:disk_65536b_fluid" | "extrastorage:block_65536b_fluid" => Some("extrastorage:storagepart_65536b_fluid"),
        "extrastorage:disk_262144b_fluid" | "extrastorage:block_262144b_fluid" => Some("extrastorage:storagepart_262144b_fluid"),
        "extrastorage:disk_1048576b_fluid" | "extrastorage:block_1048576b_fluid" => Some("extrastorage:storagepart_1048576b_fluid"),
        "refinedstorage:1k_storage_disk" | "refinedstorage:1k_storage_block" => Some("refinedstorage:1k_storage_part"),
        "refinedstorage:4k_storage_disk" | "refinedstorage:4k_storage_block" => Some("refinedstorage:4k_storage_part"),
        "refinedstorage:16k_storage_disk" | "refinedstorage:16k_storage_block" => Some("refinedstorage:16k_storage_part"),
        "refinedstorage:64k_storage_disk" | "refinedstorage:64k_storage_block" => Some("refinedstorage:64k_storage_part"),
        "refinedstorage:64b_fluid_storage_disk" | "refinedstorage:64b_fluid_storage_block" => Some("refinedstorage:64b_fluid_storage_part"),
        "refinedstorage:256b_fluid_storage_disk" | "refinedstorage:256b_fluid_storage_block" => Some("refinedstorage:256b_fluid_storage_part"),
        "refinedstorage:1024b_fluid_storage_disk" | "refinedstorage:1024b_fluid_storage_block" => Some("refinedstorage:1024b_fluid_storage_part"),
        "refinedstorage:4096b_fluid_storage_disk" | "refinedstorage:4096b_fluid_storage_block" => Some("refinedstorage:4096b_fluid_storage_part"),
        _ => None,
    }
}

/// Minimal dependency-free parser for `extrastorage:upgrade_recipe` JSON payloads.
///
/// Parses both `{"item": "..."}` and `{"tag": "..."}` entries inside `base_disk`,
/// expanding ExtraStorage self-tags (`refinedstorage:disks/*`, `storage_blocks/*`, `parts/*`).
pub fn parse_upgrade_recipe_json(json: &str) -> Result<UpgradeRecipeDef, String> {
    let extract_str = |haystack: &str, key: &str| -> Option<String> {
        let needle = format!("\"{key}\"");
        let idx = haystack.find(&needle)?;
        let after_colon = haystack[idx + needle.len()..].split_once(':')?.1.trim_start();
        let rest = after_colon.strip_prefix('"')?;
        let end = rest.find('"')?;
        Some(rest[..end].to_string())
    };
    fn extract_obj_after<'a>(haystack: &'a str, key: &str) -> Option<&'a str> {
        let needle = format!("\"{key}\"");
        let idx = haystack.find(&needle)?;
        let after_colon = haystack[idx + needle.len()..].split_once(':')?.1.trim_start();
        let start = after_colon.find('{')?;
        let mut depth = 0usize;
        for (i, ch) in after_colon[start..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&after_colon[start..=start + i]);
                    }
                }
                _ => {}
            }
        }
        None
    }

    let base_key = "\"base_disk\"";
    let base_idx = json.find(base_key).ok_or("missing base_disk")?;
    let base_after = json[base_idx + base_key.len()..]
        .split_once(':')
        .ok_or("invalid base_disk")?
        .1
        .trim_start();
    let arr_end = base_after.find(']').ok_or("unterminated base_disk array")?;
    let arr_slice = &base_after[..arr_end];
    let mut base_candidates = Vec::new();
    let mut cursor = arr_slice;
    while let Some(start) = cursor.find('{') {
        let sub = &cursor[start..];
        let Some(end) = sub.find('}') else { break };
        let obj = &sub[..=end];
        if let Some(id) = extract_str(obj, "item") {
            base_candidates.push(id);
        } else if let Some(tag) = extract_str(obj, "tag") {
            if let Some(resolved) = resolve_self_storage_tag(&tag) {
                base_candidates.push(resolved.to_string());
            } else {
                base_candidates.push(format!("#{tag}"));
            }
        }
        cursor = &sub[end + 1..];
    }
    if base_candidates.is_empty() {
        return Err("base_disk contains no items".into());
    }

    let part_obj = extract_obj_after(json, "storage_part").ok_or("missing storage_part")?;
    let storage_part = extract_str(part_obj, "item")
        .or_else(|| {
            extract_str(part_obj, "tag")
                .and_then(|t| resolve_self_storage_tag(&t).map(str::to_string))
        })
        .ok_or("storage_part missing item")?;

    let result_obj = extract_obj_after(json, "result").ok_or("missing result")?;
    let result_id = extract_str(result_obj, "id").ok_or("result missing id")?;
    let result_count = result_obj
        .find("\"count\"")
        .and_then(|i| result_obj[i + 7..].split_once(':'))
        .and_then(|(_, r)| r.trim_start().split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(1)
        .max(1);

    Ok(UpgradeRecipeDef {
        base_candidates,
        storage_part,
        result_id,
        result_count,
    })
}

/// Format the `/extrastorage` command responses (pure Rust for easy testing).
pub fn format_info() -> String {
    format!(
        "ExtraStorage v5.1.0 (Horizon port) | {} blocks, {} items | 4 crafter tiers (27/45/63/81 slots; 1x/5x/25x/125x speed) | 4 item + 4 fluid storage tiers | 18-slot importer/exporter filters",
        ALL_BLOCKS.len(),
        ALL_ITEMS.len(),
    )
}

pub fn format_crafter_info(tier: CrafterTier, speed_upgrades: u32, cfg: &CrafterConfig) -> String {
    let u = speed_upgrades.min(MAX_SPEED_UPGRADES);
    format!(
        "{} ({}): speed={}x, slots={} ({}x9), speed_upgrades={}, steps={}, tick_rate={}t, base_energy={} FE/t",
        tier.display_name(),
        tier.block_id(),
        tier.crafting_speed(),
        tier.pattern_slots(),
        tier.rows_of_slots(),
        u,
        tier.steps(u),
        CrafterTier::tick_rate(u),
        cfg.energy_usage(0, u64::from(u) * ENERGY_PER_SPEED_UPGRADE),
    )
}

pub fn format_storage_info(kind: StorageKind) -> String {
    format!(
        "{} storage: capacity={} {}, energy={} FE/t",
        kind.label(),
        kind.capacity(),
        kind.unit(),
        kind.energy_usage(),
    )
}
