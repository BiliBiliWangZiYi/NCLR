//! Pure domain rules for MEGA Cells (`megacells`).
//!
//! Zero Horizon types — compiled and unit-tested standalone in `tests/logic`.
//! Numbers and formulas match `megacells-4.11.0.jar` bytecode:
//! - `MEGAItems.tier(index, component)` (tiers 6..=10 -> 1M, 4M, 16M, 64M, 256M)
//! - `BulkCellInventory` & `CompressionChain` (`u128` exact unit arithmetic)
//! - `RadioactiveCellInventory` (`256 * 1000 = 256,000 mB`, config-gated waste)
//! - `MEGAPortableCell` (`18 + (tier.index - 5) * 9` item slots, `2x` charge, `8x` max power)
//! - `MEGABlocks.MEGA_ENERGY_CELL` (`12,800,000 AE`, `3,200 AE/t`, 2 FE = 1 AE)
//! - `MEGACraftingUnitType` (`4` co-processing threads per accelerator, `1M..256M` storage)
//! - `MEGAConfig` (`spentNuclearWasteAllowed = false`)
//! - `LavaTransformLogic` (`sky_steel_ingot`, `sky_bronze_ingot`, `sky_osmium_ingot`)

pub const MOD_ID: &str = "megacells";
pub const MOD_NAME: &str = "MEGA Cells";
pub const MOD_VERSION: &str = "0.2.0-alpha.1";

/// Superdense Energy Cell maximum stored energy in AE (`MEGABlocks.MEGA_ENERGY_CELL`).
pub const MEGA_ENERGY_CELL_MAX_AE: u64 = 12_800_000;
/// Superdense Energy Cell maximum charge/discharge rate in AE/t.
pub const MEGA_ENERGY_CELL_MAX_RATE_AE: u64 = 3_200;
/// AE2 standard conversion ratio (2 FE = 1 AE).
pub const FE_PER_AE: u64 = 2;
/// Superdense Energy Cell capacity in FE (fits in `i32`).
pub const MEGA_ENERGY_CELL_MAX_FE: i32 = (MEGA_ENERGY_CELL_MAX_AE * FE_PER_AE) as i32;
/// Superdense Energy Cell max transfer rate in FE/t (fits in `i32`).
pub const MEGA_ENERGY_CELL_MAX_RATE_FE: i32 = (MEGA_ENERGY_CELL_MAX_RATE_AE * FE_PER_AE) as i32;

/// Co-processing threads provided by each `mega_crafting_accelerator` block.
pub const MEGA_ACCELERATOR_THREADS: u32 = 4;

/// MEGA Interface and MEGA Pattern Provider slot counts (`MEGAPatternProviderBlock.createLogic`).
pub const MEGA_INTERFACE_SLOTS: usize = 18;
pub const MEGA_PATTERN_PROVIDER_SLOTS: usize = 18;

/// Radioactive Chemical Cell capacity (`256 * MekanismKeyType.getAmountPerByte()` = `256,000 mB`).
pub const RADIOACTIVE_CELL_MAX_BYTES: u64 = 256;
pub const RADIOACTIVE_CELL_AMOUNT_PER_BYTE: u64 = 1_000;
pub const RADIOACTIVE_CELL_MAX_MB: u64 = RADIOACTIVE_CELL_MAX_BYTES * RADIOACTIVE_CELL_AMOUNT_PER_BYTE;

/// Portable cell base multipliers (`MEGAPortableCell`).
pub const PORTABLE_CELL_IDLE_DRAIN: f64 = 1.0;
pub const PORTABLE_CELL_CHARGE_RATE_MULT: f64 = 2.0;
pub const PORTABLE_CELL_MAX_POWER_MULT: f64 = 8.0;
pub const PORTABLE_CELL_DEFAULT_COLOR: u32 = 0x80_CB_FF; // 8440575

/// Maximum item types per cell (`MEGAItems.itemCell` = 63, `MEGAItems.fluidCell` = 18).
pub const ITEM_CELL_MAX_TYPES: usize = 63;
pub const FLUID_CELL_MAX_TYPES: usize = 18;

/// Item units per single storage byte in AE2 (`AEKeyType.items().getAmountPerByte()`).
pub const ITEMS_PER_BYTE: u64 = 8;

/// Maximum stack count per compressed variant inside `CompressionChain.STACK_LIMIT` (Java `Long.MAX_VALUE`).
pub const COMPRESSION_STACK_LIMIT: u128 = i64::MAX as u128;

/// Mod IDs that are considered radioactive spent nuclear waste for the config check.
pub const SPENT_NUCLEAR_WASTE_IDS: &[&str] = &[
    "mekanism:spent_nuclear_waste",
];

/// Complete list of all 15 blocks in `megacells`.
pub const ALL_BLOCKS: &[&str] = &[
    "megacells:sky_steel_block",
    "megacells:sky_bronze_block",
    "megacells:sky_osmium_block",
    "megacells:mega_energy_cell",
    "megacells:mega_crafting_unit",
    "megacells:mega_crafting_accelerator",
    "megacells:1m_crafting_storage",
    "megacells:4m_crafting_storage",
    "megacells:16m_crafting_storage",
    "megacells:64m_crafting_storage",
    "megacells:256m_crafting_storage",
    "megacells:mega_crafting_monitor",
    "megacells:mega_interface",
    "megacells:mega_pattern_provider",
    "megacells:mega_emc_interface",
];

/// Crafting unit blocks (`MEGACraftingUnitType`).
pub const CRAFTING_UNIT_BLOCKS: &[&str] = &[
    "megacells:mega_crafting_unit",
    "megacells:mega_crafting_accelerator",
    "megacells:1m_crafting_storage",
    "megacells:4m_crafting_storage",
    "megacells:16m_crafting_storage",
    "megacells:64m_crafting_storage",
    "megacells:256m_crafting_storage",
    "megacells:mega_crafting_monitor",
];

/// Tiered item storage cell ids.
pub const ITEM_STORAGE_CELLS: &[&str] = &[
    "megacells:item_storage_cell_1m",
    "megacells:item_storage_cell_4m",
    "megacells:item_storage_cell_16m",
    "megacells:item_storage_cell_64m",
    "megacells:item_storage_cell_256m",
];

/// Tiered portable item cell ids.
pub const PORTABLE_ITEM_CELLS: &[&str] = &[
    "megacells:portable_item_cell_1m",
    "megacells:portable_item_cell_4m",
    "megacells:portable_item_cell_16m",
    "megacells:portable_item_cell_64m",
    "megacells:portable_item_cell_256m",
];

/// Tiered fluid storage cell ids.
pub const FLUID_STORAGE_CELLS: &[&str] = &[
    "megacells:fluid_storage_cell_1m",
    "megacells:fluid_storage_cell_4m",
    "megacells:fluid_storage_cell_16m",
    "megacells:fluid_storage_cell_64m",
    "megacells:fluid_storage_cell_256m",
];

/// Tiered portable fluid cell ids.
pub const PORTABLE_FLUID_CELLS: &[&str] = &[
    "megacells:portable_fluid_cell_1m",
    "megacells:portable_fluid_cell_4m",
    "megacells:portable_fluid_cell_16m",
    "megacells:portable_fluid_cell_64m",
    "megacells:portable_fluid_cell_256m",
];

/// Addon-integration storage & portable cell ids (registered with honest info interactions).
pub const ADDON_INFO_CELLS: &[&str] = &[
    "megacells:chemical_storage_cell_1m",
    "megacells:chemical_storage_cell_4m",
    "megacells:chemical_storage_cell_16m",
    "megacells:chemical_storage_cell_64m",
    "megacells:chemical_storage_cell_256m",
    "megacells:portable_chemical_cell_1m",
    "megacells:portable_chemical_cell_4m",
    "megacells:portable_chemical_cell_16m",
    "megacells:portable_chemical_cell_64m",
    "megacells:portable_chemical_cell_256m",
    "megacells:experience_storage_cell_1m",
    "megacells:experience_storage_cell_4m",
    "megacells:experience_storage_cell_16m",
    "megacells:experience_storage_cell_64m",
    "megacells:experience_storage_cell_256m",
    "megacells:portable_experience_cell_1m",
    "megacells:portable_experience_cell_4m",
    "megacells:portable_experience_cell_16m",
    "megacells:portable_experience_cell_64m",
    "megacells:portable_experience_cell_256m",
    "megacells:mana_storage_cell_1m",
    "megacells:mana_storage_cell_4m",
    "megacells:mana_storage_cell_16m",
    "megacells:mana_storage_cell_64m",
    "megacells:mana_storage_cell_256m",
    "megacells:portable_mana_cell_1m",
    "megacells:portable_mana_cell_4m",
    "megacells:portable_mana_cell_16m",
    "megacells:portable_mana_cell_64m",
    "megacells:portable_mana_cell_256m",
    "megacells:soul_storage_cell_1m",
    "megacells:soul_storage_cell_4m",
    "megacells:soul_storage_cell_16m",
    "megacells:soul_storage_cell_64m",
    "megacells:soul_storage_cell_256m",
    "megacells:source_storage_cell_1m",
    "megacells:source_storage_cell_4m",
    "megacells:source_storage_cell_16m",
    "megacells:source_storage_cell_64m",
    "megacells:source_storage_cell_256m",
    "megacells:portable_source_cell_1m",
    "megacells:portable_source_cell_4m",
    "megacells:portable_source_cell_16m",
    "megacells:portable_source_cell_64m",
    "megacells:portable_source_cell_256m",
];

/// Return true if `id` names a standard or portable fluid storage cell.
pub fn is_fluid_cell_id(id: &str) -> bool {
    id.contains("fluid_storage_cell_") || id.contains("portable_fluid_cell_")
}

/// Identify an addon-integration cell's required foreign mod label, tier, and portability.
pub fn addon_cell_info(id: &str) -> Option<(&'static str, CellTier, bool)> {
    let tier = CellTier::from_item_id(id)?;
    let portable = id.contains("portable_");
    let addon = if id.contains("chemical_") {
        "AppMek (Mekanism)"
    } else if id.contains("experience_") {
        "Applied Experienced (Experience Obelisk)"
    } else if id.contains("mana_") {
        "Applied Botanics (Botania)"
    } else if id.contains("soul_") {
        "Applied Soul"
    } else if id.contains("source_") {
        "Ars Énergistique (Ars Nouveau)"
    } else {
        return None;
    };
    Some((addon, tier, portable))
}

/// Check whether a string is a valid namespaced or plain identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Configuration mirroring `MEGAConfig.java`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MegaConfig {
    /// Whether the Radioactive Chemical Cell may store Spent Nuclear Waste (default `false`).
    pub spent_nuclear_waste_allowed: bool,
}

impl Default for MegaConfig {
    fn default() -> Self {
        Self {
            spent_nuclear_waste_allowed: false,
        }
    }
}

/// The five MEGA storage tiers (`MEGAItems.TIER_1M` .. `TIER_256M`, indices 6..=10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CellTier {
    M1,
    M4,
    M16,
    M64,
    M256,
}

impl CellTier {
    pub const ALL: [CellTier; 5] = [
        CellTier::M1,
        CellTier::M4,
        CellTier::M16,
        CellTier::M64,
        CellTier::M256,
    ];

    /// Tier index matching `StorageTier.index()` (6..=10).
    pub const fn index(self) -> u32 {
        match self {
            CellTier::M1 => 6,
            CellTier::M4 => 7,
            CellTier::M16 => 8,
            CellTier::M64 => 9,
            CellTier::M256 => 10,
        }
    }

    /// Name prefix matching `StorageTier.namePrefix()`.
    pub const fn prefix(self) -> &'static str {
        match self {
            CellTier::M1 => "1m",
            CellTier::M4 => "4m",
            CellTier::M16 => "16m",
            CellTier::M64 => "64m",
            CellTier::M256 => "256m",
        }
    }

    /// Capacity in kilobytes (`4^(index - 1)`).
    pub const fn kilo_bytes(self) -> u64 {
        1u64 << (2 * (self.index() - 1))
    }

    /// Capacity in bytes (`1024 * 4^(index - 1)`).
    pub const fn bytes(self) -> u64 {
        1024 * self.kilo_bytes()
    }

    /// Bytes consumed per stored type (`bytes / 128`).
    pub const fn bytes_per_type(self) -> u64 {
        self.bytes() / 128
    }

    /// Idle AE/t power drain (`0.5 * index`).
    pub fn idle_drain(self) -> f64 {
        0.5 * f64::from(self.index())
    }

    /// Number of inventory slots for a portable item cell (`18 + (index - 5) * 9`).
    pub const fn portable_item_slots(self) -> usize {
        18 + (self.index() as usize - 5) * 9
    }

    /// Number of inventory slots for a non-item portable cell (`18`).
    pub const fn portable_other_slots(self) -> usize {
        18
    }

    /// Parse a tier from an item ID suffix (`..._1m`, `..._4m`, etc.).
    pub fn from_item_id(id: &str) -> Option<Self> {
        if id.ends_with("_256m") || id.starts_with("megacells:256m_") {
            Some(CellTier::M256)
        } else if id.ends_with("_64m") || id.starts_with("megacells:64m_") {
            Some(CellTier::M64)
        } else if id.ends_with("_16m") || id.starts_with("megacells:16m_") {
            Some(CellTier::M16)
        } else if id.ends_with("_4m") || id.starts_with("megacells:4m_") {
            Some(CellTier::M4)
        } else if id.ends_with("_1m") || id.starts_with("megacells:1m_") {
            Some(CellTier::M1)
        } else {
            None
        }
    }
}

/// Cell storage state matching AE2 `CellState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellState {
    Empty,
    NotEmpty,
    TypesFull,
    Full,
}

impl CellState {
    pub const fn as_str(self) -> &'static str {
        match self {
            CellState::Empty => "EMPTY",
            CellState::NotEmpty => "NOT_EMPTY",
            CellState::TypesFull => "TYPES_FULL",
            CellState::Full => "FULL",
        }
    }
}

/// Crafting unit specification matching `MEGACraftingUnitType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CraftingUnitSpec {
    Unit,
    Accelerator { threads: u32 },
    Storage { tier: CellTier },
    Monitor,
}

impl CraftingUnitSpec {
    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            "megacells:mega_crafting_unit" => Some(Self::Unit),
            "megacells:mega_crafting_accelerator" => Some(Self::Accelerator {
                threads: MEGA_ACCELERATOR_THREADS,
            }),
            "megacells:1m_crafting_storage" => Some(Self::Storage { tier: CellTier::M1 }),
            "megacells:4m_crafting_storage" => Some(Self::Storage { tier: CellTier::M4 }),
            "megacells:16m_crafting_storage" => Some(Self::Storage { tier: CellTier::M16 }),
            "megacells:64m_crafting_storage" => Some(Self::Storage { tier: CellTier::M64 }),
            "megacells:256m_crafting_storage" => Some(Self::Storage { tier: CellTier::M256 }),
            "megacells:mega_crafting_monitor" => Some(Self::Monitor),
            _ => None,
        }
    }

    pub const fn storage_bytes(self) -> u64 {
        match self {
            Self::Storage { tier } => tier.bytes(),
            _ => 0,
        }
    }

    pub const fn co_processors(self) -> u32 {
        match self {
            Self::Accelerator { threads } => threads,
            _ => 0,
        }
    }

    pub fn summary(self) -> String {
        match self {
            Self::Unit => "MEGA Crafting Unit (structural multiblock block)".to_string(),
            Self::Accelerator { threads } => {
                format!("MEGA Crafting Co-Processing Unit ({threads} threads/block)")
            }
            Self::Storage { tier } => format!(
                "{} MEGA Crafting Storage ({} bytes, {} KB)",
                tier.prefix().to_ascii_uppercase(),
                tier.bytes(),
                tier.kilo_bytes()
            ),
            Self::Monitor => "MEGA Crafting Monitor (displays active crafting job)".to_string(),
        }
    }
}

/// Push direction cycle matching AE2 `PushDirection` on `MEGAPatternProviderBlock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PushDirection {
    #[default]
    All,
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl PushDirection {
    pub const fn next(self) -> Self {
        match self {
            Self::All => Self::Down,
            Self::Down => Self::Up,
            Self::Up => Self::North,
            Self::North => Self::South,
            Self::South => Self::West,
            Self::West => Self::East,
            Self::East => Self::All,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::All => "ALL",
            Self::Down => "DOWN",
            Self::Up => "UP",
            Self::North => "NORTH",
            Self::South => "SOUTH",
            Self::West => "WEST",
            Self::East => "EAST",
        }
    }
}

/// Superdense Energy Cell state (`12,800,000 AE`, `3,200 AE/t`, `2 FE = 1 AE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnergyCell {
    stored_ae: u64,
    capacity_ae: u64,
    max_rate_ae: u64,
}

impl Default for EnergyCell {
    fn default() -> Self {
        Self::new_superdense()
    }
}

impl EnergyCell {
    pub const fn new_superdense() -> Self {
        Self {
            stored_ae: 0,
            capacity_ae: MEGA_ENERGY_CELL_MAX_AE,
            max_rate_ae: MEGA_ENERGY_CELL_MAX_RATE_AE,
        }
    }

    pub const fn stored_ae(&self) -> u64 {
        self.stored_ae
    }

    pub const fn stored_fe(&self) -> u64 {
        self.stored_ae * FE_PER_AE
    }

    pub const fn capacity_ae(&self) -> u64 {
        self.capacity_ae
    }

    pub const fn capacity_fe(&self) -> u64 {
        self.capacity_ae * FE_PER_AE
    }

    pub fn insert_ae(&mut self, amount: u64) -> u64 {
        let room = self.capacity_ae.saturating_sub(self.stored_ae);
        let moved = amount.min(room).min(self.max_rate_ae);
        self.stored_ae += moved;
        moved
    }

    pub fn extract_ae(&mut self, amount: u64) -> u64 {
        let moved = amount.min(self.stored_ae).min(self.max_rate_ae);
        self.stored_ae -= moved;
        moved
    }

    /// Blockstate fullness level `0..=4` matching AE2 `EnergyCellBlock`.
    pub fn fullness(&self) -> u8 {
        if self.capacity_ae == 0 || self.stored_ae == 0 {
            return 0;
        }
        let ratio = (self.stored_ae * 5) / self.capacity_ae;
        ratio.min(4) as u8
    }

    /// Compute fullness directly from a Horizon FE buffer reading.
    pub fn fullness_from_fe(fe: u32) -> u8 {
        let mut cell = Self::new_superdense();
        cell.stored_ae = (u64::from(fe) / FE_PER_AE).min(cell.capacity_ae);
        cell.fullness()
    }
}

/// One step in a `CompressionChain`, ordered from smallest (base) to largest (compressed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressionVariant {
    pub item_id: String,
    /// How many of the *previous* variant are combined to make 1 of this variant (1 for base).
    pub factor_from_prev: u32,
}

/// Ordered compression chain matching `CompressionChain.java`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressionChain {
    variants: Vec<CompressionVariant>,
}

impl CompressionChain {
    pub fn new(variants: Vec<CompressionVariant>) -> Self {
        Self { variants }
    }

    pub fn single(item_id: &str) -> Self {
        Self {
            variants: vec![CompressionVariant {
                item_id: item_id.to_string(),
                factor_from_prev: 1,
            }],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.variants.is_empty()
    }

    pub fn len(&self) -> usize {
        self.variants.len()
    }

    pub fn variants(&self) -> &[CompressionVariant] {
        &self.variants
    }

    pub fn index_of(&self, item_id: &str) -> Option<usize> {
        self.variants.iter().position(|v| v.item_id == item_id)
    }

    pub fn contains(&self, item_id: &str) -> bool {
        self.index_of(item_id).is_some()
    }

    /// Unit factor: how many base units (index 0) equal 1 of `item_id`.
    pub fn unit_factor(&self, item_id: &str) -> u128 {
        let Some(target) = self.index_of(item_id) else {
            return 1;
        };
        let mut factor: u128 = 1;
        for v in &self.variants[1..=target] {
            factor = factor.saturating_mul(u128::from(v.factor_from_prev));
        }
        factor
    }

    /// Unit factor at a specific tier index.
    pub fn factor_at(&self, index: usize) -> u128 {
        let mut factor: u128 = 1;
        let end = index.min(self.variants.len().saturating_sub(1));
        for v in self.variants.iter().take(end + 1).skip(1) {
            factor = factor.saturating_mul(u128::from(v.factor_from_prev));
        }
        factor
    }

    /// Decompose `unit_count` (in base units) into visible stacks up to `cutoff`.
    /// Tiers strictly below `cutoff` show their remainder; the `cutoff` tier holds the rest
    /// (clamped to `COMPRESSION_STACK_LIMIT` per stack).
    pub fn decompose(&self, unit_count: u128, cutoff: usize) -> Vec<(String, u128)> {
        if self.variants.is_empty() || unit_count == 0 {
            return Vec::new();
        }
        let max_idx = self.variants.len() - 1;
        let eff_cutoff = cutoff.min(max_idx);
        let mut out = Vec::new();
        let mut remaining = unit_count;

        for i in 0..eff_cutoff {
            let next_factor = u128::from(self.variants[i + 1].factor_from_prev.max(1));
            let qty = remaining % next_factor;
            remaining /= next_factor;
            if qty > 0 {
                out.push((self.variants[i].item_id.clone(), qty.min(COMPRESSION_STACK_LIMIT)));
            }
        }
        if remaining > 0 {
            out.push((
                self.variants[eff_cutoff].item_id.clone(),
                remaining.min(COMPRESSION_STACK_LIMIT),
            ));
        }
        out
    }

    /// Compute the base units strictly below the `cutoff` tier (trace units).
    pub fn trace_units(&self, unit_count: u128, cutoff: usize) -> u128 {
        let factor = self.factor_at(cutoff);
        if factor <= 1 {
            0
        } else {
            unit_count % factor
        }
    }

    /// Derive decompression recipe pairs `(input_item, input_count, output_item, output_count)`
    /// for each adjacent tier step up to `cutoff`.
    pub fn decompression_pairs(&self, cutoff: usize) -> Vec<(String, u32, String, u32)> {
        if self.variants.len() < 2 {
            return Vec::new();
        }
        let eff = cutoff.min(self.variants.len() - 1);
        let mut out = Vec::new();
        for i in 0..eff {
            out.push((
                self.variants[i + 1].item_id.clone(),
                1,
                self.variants[i].item_id.clone(),
                self.variants[i + 1].factor_from_prev,
            ));
        }
        out
    }

    /// Format a human-readable summary of the chain.
    pub fn format_summary(&self) -> String {
        self.variants
            .iter()
            .enumerate()
            .map(|(i, v)| {
                if i == 0 {
                    v.item_id.clone()
                } else {
                    format!("--({}x)--> {}", v.factor_from_prev, v.item_id)
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Built-in compression registry matching vanilla 2x2 / 3x3 recipes plus
/// `data/megacells/data_maps/item/compression_overrides.json`.
#[derive(Debug, Clone)]
pub struct CompressionRegistry {
    chains: Vec<CompressionChain>,
}

impl Default for CompressionRegistry {
    fn default() -> Self {
        Self::with_defaults()
    }
}

impl CompressionRegistry {
    pub fn with_defaults() -> Self {
        let c = |steps: &[(&str, u32)]| -> CompressionChain {
            CompressionChain::new(
                steps
                    .iter()
                    .map(|(id, f)| CompressionVariant {
                        item_id: (*id).to_string(),
                        factor_from_prev: *f,
                    })
                    .collect(),
            )
        };
        Self {
            chains: vec![
                // Metal nugget -> ingot -> block chains
                c(&[
                    ("minecraft:iron_nugget", 1),
                    ("minecraft:iron_ingot", 9),
                    ("minecraft:iron_block", 9),
                ]),
                c(&[
                    ("minecraft:gold_nugget", 1),
                    ("minecraft:gold_ingot", 9),
                    ("minecraft:gold_block", 9),
                ]),
                c(&[("minecraft:copper_ingot", 1), ("minecraft:copper_block", 9)]),
                c(&[("minecraft:netherite_ingot", 1), ("minecraft:netherite_block", 9)]),
                c(&[("minecraft:raw_iron", 1), ("minecraft:raw_iron_block", 9)]),
                c(&[("minecraft:raw_gold", 1), ("minecraft:raw_gold_block", 9)]),
                c(&[("minecraft:raw_copper", 1), ("minecraft:raw_copper_block", 9)]),
                // MEGA Cells alloy chains
                c(&[("megacells:sky_steel_ingot", 1), ("megacells:sky_steel_block", 9)]),
                c(&[("megacells:sky_bronze_ingot", 1), ("megacells:sky_bronze_block", 9)]),
                c(&[("megacells:sky_osmium_ingot", 1), ("megacells:sky_osmium_block", 9)]),
                // Gem/mineral chains
                c(&[("minecraft:diamond", 1), ("minecraft:diamond_block", 9)]),
                c(&[("minecraft:emerald", 1), ("minecraft:emerald_block", 9)]),
                c(&[("minecraft:lapis_lazuli", 1), ("minecraft:lapis_block", 9)]),
                c(&[("minecraft:redstone", 1), ("minecraft:redstone_block", 9)]),
                c(&[("minecraft:coal", 1), ("minecraft:coal_block", 9)]),
                c(&[("minecraft:slime_ball", 1), ("minecraft:slime_block", 9)]),
                c(&[("minecraft:bone_meal", 1), ("minecraft:bone_block", 9)]),
                c(&[("minecraft:wheat", 1), ("minecraft:hay_block", 9)]),
                c(&[("minecraft:dried_kelp", 1), ("minecraft:dried_kelp_block", 9)]),
                // Exact overrides from data/megacells/data_maps/item/compression_overrides.json
                c(&[("minecraft:amethyst_shard", 1), ("minecraft:amethyst_block", 4)]),
                c(&[("minecraft:clay_ball", 1), ("minecraft:clay", 4)]),
                c(&[("minecraft:glowstone_dust", 1), ("minecraft:glowstone", 4)]),
                c(&[("minecraft:honeycomb", 1), ("minecraft:honeycomb_block", 4)]),
                c(&[
                    ("minecraft:ice", 1),
                    ("minecraft:packed_ice", 9),
                    ("minecraft:blue_ice", 9),
                ]),
                c(&[("minecraft:magma_cream", 1), ("minecraft:magma_block", 4)]),
                c(&[("minecraft:melon_slice", 1), ("minecraft:melon", 9)]),
                c(&[("minecraft:pointed_dripstone", 1), ("minecraft:dripstone_block", 4)]),
                c(&[("minecraft:quartz", 1), ("minecraft:quartz_block", 4)]),
                c(&[("minecraft:snowball", 1), ("minecraft:snow_block", 4)]),
                c(&[("minecraft:string", 1), ("minecraft:white_wool", 4)]),
            ],
        }
    }

    /// Look up the compression chain containing `item_id`, or a single-item chain if none exists.
    pub fn chain_for(&self, item_id: &str) -> CompressionChain {
        if item_id.ends_with("_seeds") {
            // Mirrors `#c:seeds -> NONE` in compression_overrides.json
            return CompressionChain::single(item_id);
        }
        self.chains
            .iter()
            .find(|c| c.contains(item_id))
            .cloned()
            .unwrap_or_else(|| CompressionChain::single(item_id))
    }

    pub fn chain_count(&self) -> usize {
        self.chains.len()
    }
}

/// Pure-Rust Bulk Item Cell matching `BulkCellInventory.java`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkCell {
    pub filter_item: Option<String>,
    pub stored_item: Option<String>,
    pub unit_count: u128,
    pub compression_enabled: bool,
    pub compression_cutoff: usize,
}

impl Default for BulkCell {
    fn default() -> Self {
        Self {
            filter_item: None,
            stored_item: None,
            unit_count: 0,
            compression_enabled: true,
            compression_cutoff: 0,
        }
    }
}

impl BulkCell {
    pub fn status(&self) -> CellState {
        if self.stored_item.is_none() || self.unit_count == 0 {
            CellState::Empty
        } else {
            CellState::NotEmpty
        }
    }

    /// Effective item governing chain lookup (`stored_item` takes precedence over `filter_item`).
    pub fn anchor_item(&self) -> Option<&str> {
        self.stored_item.as_deref().or(self.filter_item.as_deref())
    }

    /// Set the partition filter. Returns `Err` if the cell currently stores an incompatible item.
    pub fn set_filter(&mut self, item_id: Option<String>, registry: &CompressionRegistry) -> Result<(), &'static str> {
        if let (Some(filter), Some(stored)) = (&item_id, &self.stored_item) {
            if self.unit_count > 0 {
                let chain = registry.chain_for(filter);
                if stored != filter && !chain.contains(stored) {
                    return Err("mismatched_filter");
                }
            }
        }
        self.filter_item = item_id;
        if let Some(anchor) = self.anchor_item() {
            let chain = registry.chain_for(anchor);
            self.compression_cutoff = self.compression_cutoff.min(chain.len().saturating_sub(1));
        } else {
            self.compression_cutoff = 0;
        }
        Ok(())
    }

    /// Insert `amount` of `item_id`. Returns the amount actually accepted.
    pub fn insert(&mut self, item_id: &str, amount: u128, registry: &CompressionRegistry) -> u128 {
        if amount == 0 {
            return 0;
        }
        // Check filter compatibility
        if let Some(filter) = &self.filter_item {
            if self.compression_enabled {
                let chain = registry.chain_for(filter);
                if !chain.contains(item_id) {
                    return 0;
                }
            } else if filter != item_id {
                return 0;
            }
        }
        // Check existing stored item compatibility
        if let Some(stored) = &self.stored_item {
            if self.unit_count > 0 {
                if self.compression_enabled {
                    let chain = registry.chain_for(stored);
                    if !chain.contains(item_id) {
                        return 0;
                    }
                } else if stored != item_id {
                    return 0;
                }
            }
        }

        let chain = if self.compression_enabled {
            registry.chain_for(item_id)
        } else {
            CompressionChain::single(item_id)
        };
        let factor = chain.unit_factor(item_id);
        let add_units = amount.saturating_mul(factor);

        if self.stored_item.is_none() || self.unit_count == 0 {
            self.stored_item = Some(chain.variants[0].item_id.clone());
            self.compression_cutoff = chain.len().saturating_sub(1);
        }

        let new_total = self.unit_count.checked_add(add_units);
        match new_total {
            Some(total) => {
                self.unit_count = total;
                amount
            }
            None => {
                let room_units = u128::MAX - self.unit_count;
                let accepted = room_units / factor.max(1);
                self.unit_count += accepted * factor.max(1);
                accepted
            }
        }
    }

    /// Extract up to `amount` of `item_id` (in any tier of the active chain when compression is on).
    pub fn extract(&mut self, item_id: &str, amount: u128, registry: &CompressionRegistry) -> u128 {
        if amount == 0 || self.unit_count == 0 {
            return 0;
        }
        let Some(stored) = self.stored_item.as_deref() else {
            return 0;
        };
        let chain = if self.compression_enabled {
            registry.chain_for(stored)
        } else {
            CompressionChain::single(stored)
        };
        if !chain.contains(item_id) {
            return 0;
        }
        let factor = chain.unit_factor(item_id).max(1);
        let available = self.unit_count / factor;
        let take = amount.min(available);
        self.unit_count -= take * factor;
        if self.unit_count == 0 {
            self.stored_item = None;
        }
        take
    }

    /// Adjust compression cutoff step, clamping to `[0, chain.len() - 1]`.
    pub fn set_cutoff(&mut self, step: usize, registry: &CompressionRegistry) -> usize {
        let max_step = self
            .anchor_item()
            .map(|a| registry.chain_for(a).len().saturating_sub(1))
            .unwrap_or(0);
        self.compression_cutoff = step.min(max_step);
        self.compression_cutoff
    }

    /// Cycle compression cutoff forward by 1 step wrapping around.
    pub fn cycle_cutoff(&mut self, registry: &CompressionRegistry) -> usize {
        let len = self
            .anchor_item()
            .map(|a| registry.chain_for(a).len())
            .unwrap_or(1)
            .max(1);
        self.compression_cutoff = (self.compression_cutoff + 1) % len;
        self.compression_cutoff
    }

    /// Deterministic compact text serialization for Horizon `custom_data` NBT storage.
    /// Format: `v1|<filter>|<stored>|<unit_count>|<comp:0/1>|<cutoff>`
    pub fn encode(&self) -> String {
        format!(
            "v1|{}|{}|{}|{}|{}",
            self.filter_item.as_deref().unwrap_or(""),
            self.stored_item.as_deref().unwrap_or(""),
            self.unit_count,
            if self.compression_enabled { 1 } else { 0 },
            self.compression_cutoff
        )
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let parts: Vec<&str> = raw.split('|').collect();
        if parts.len() != 6 || parts[0] != "v1" {
            return None;
        }
        let filter_item = (!parts[1].is_empty()).then(|| parts[1].to_string());
        let stored_item = (!parts[2].is_empty()).then(|| parts[2].to_string());
        let unit_count = parts[3].parse::<u128>().ok()?;
        let compression_enabled = parts[4] != "0";
        let compression_cutoff = parts[5].parse::<usize>().ok()?;
        Some(Self {
            filter_item,
            stored_item,
            unit_count,
            compression_enabled,
            compression_cutoff,
        })
    }
}

/// Pure-Rust Radioactive Chemical Cell matching `RadioactiveCellInventory.java`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RadioactiveCell {
    pub filter_chemical: Option<String>,
    pub stored_chemical: Option<String>,
    pub amount_mb: u64,
}

impl RadioactiveCell {
    pub fn status(&self) -> CellState {
        if self.amount_mb == 0 {
            CellState::Empty
        } else if self.amount_mb >= RADIOACTIVE_CELL_MAX_MB {
            CellState::Full
        } else if self.amount_mb >= RADIOACTIVE_CELL_MAX_MB / 2 {
            CellState::TypesFull
        } else {
            CellState::NotEmpty
        }
    }

    pub fn is_spent_waste(chemical_id: &str) -> bool {
        SPENT_NUCLEAR_WASTE_IDS.contains(&chemical_id)
    }

    pub fn insert(&mut self, chemical_id: &str, amount_mb: u64, cfg: &MegaConfig) -> u64 {
        if amount_mb == 0 {
            return 0;
        }
        if !cfg.spent_nuclear_waste_allowed && Self::is_spent_waste(chemical_id) {
            return 0;
        }
        if let Some(filter) = &self.filter_chemical {
            if filter != chemical_id {
                return 0;
            }
        }
        if let Some(stored) = &self.stored_chemical {
            if self.amount_mb > 0 && stored != chemical_id {
                return 0;
            }
        }
        let room = RADIOACTIVE_CELL_MAX_MB.saturating_sub(self.amount_mb);
        let moved = amount_mb.min(room);
        if moved > 0 {
            self.stored_chemical = Some(chemical_id.to_string());
            self.amount_mb += moved;
        }
        moved
    }

    pub fn extract(&mut self, chemical_id: &str, amount_mb: u64) -> u64 {
        if amount_mb == 0 || self.amount_mb == 0 {
            return 0;
        }
        if self.stored_chemical.as_deref() != Some(chemical_id) {
            return 0;
        }
        let moved = amount_mb.min(self.amount_mb);
        self.amount_mb -= moved;
        if self.amount_mb == 0 {
            self.stored_chemical = None;
        }
        moved
    }
}

/// Pure-Rust tiered standard item storage cell enforcing AE2 byte & type accounting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardCell {
    pub tier: CellTier,
    pub max_types: usize,
    /// Ordered entries `(item_id, count)` for deterministic serialization & testing.
    pub entries: Vec<(String, u64)>,
}

impl StandardCell {
    pub fn new_item(tier: CellTier) -> Self {
        Self {
            tier,
            max_types: ITEM_CELL_MAX_TYPES,
            entries: Vec::new(),
        }
    }

    pub fn new_fluid(tier: CellTier) -> Self {
        Self {
            tier,
            max_types: FLUID_CELL_MAX_TYPES,
            entries: Vec::new(),
        }
    }

    pub fn total_bytes(&self) -> u64 {
        self.tier.bytes()
    }

    pub fn bytes_per_type(&self) -> u64 {
        self.tier.bytes_per_type()
    }

    pub fn used_types(&self) -> usize {
        self.entries.len()
    }

    pub fn total_items(&self) -> u64 {
        self.entries.iter().map(|(_, c)| *c).sum()
    }

    /// Bytes consumed for a given item count: `ceil(count / ITEMS_PER_BYTE)`.
    pub fn data_bytes_for(count: u64) -> u64 {
        count.div_ceil(ITEMS_PER_BYTE)
    }

    pub fn used_bytes(&self) -> u64 {
        self.entries
            .iter()
            .map(|(_, c)| self.bytes_per_type() + Self::data_bytes_for(*c))
            .sum()
    }

    pub fn free_bytes(&self) -> u64 {
        self.total_bytes().saturating_sub(self.used_bytes())
    }

    pub fn status(&self) -> CellState {
        if self.entries.is_empty() {
            CellState::Empty
        } else if self.free_bytes() == 0 {
            CellState::Full
        } else if self.used_types() >= self.max_types {
            CellState::TypesFull
        } else {
            CellState::NotEmpty
        }
    }

    /// Insert up to `amount` of `item_id`, respecting `bytes`, `bytes_per_type`, and `max_types`.
    pub fn insert(&mut self, item_id: &str, amount: u64) -> u64 {
        if amount == 0 {
            return 0;
        }
        let free = self.free_bytes();
        if let Some(idx) = self.entries.iter().position(|(id, _)| id == item_id) {
            let cur = self.entries[idx].1;
            let cur_bytes = Self::data_bytes_for(cur);
            let max_total_bytes = cur_bytes + free;
            let max_items = max_total_bytes.saturating_mul(ITEMS_PER_BYTE);
            let room = max_items.saturating_sub(cur);
            let moved = amount.min(room);
            self.entries[idx].1 += moved;
            moved
        } else {
            if self.entries.len() >= self.max_types || free < self.bytes_per_type() {
                return 0;
            }
            let data_free = free - self.bytes_per_type();
            let max_items = data_free.saturating_mul(ITEMS_PER_BYTE);
            let moved = amount.min(max_items);
            if moved > 0 {
                self.entries.push((item_id.to_string(), moved));
            }
            moved
        }
    }

    /// Extract up to `amount` of `item_id`.
    pub fn extract(&mut self, item_id: &str, amount: u64) -> u64 {
        if amount == 0 {
            return 0;
        }
        let Some(idx) = self.entries.iter().position(|(id, _)| id == item_id) else {
            return 0;
        };
        let moved = amount.min(self.entries[idx].1);
        self.entries[idx].1 -= moved;
        if self.entries[idx].1 == 0 {
            self.entries.remove(idx);
        }
        moved
    }

    /// Deterministic compact serialization for Horizon `custom_data` NBT storage.
    pub fn encode(&self) -> String {
        let items: Vec<String> = self
            .entries
            .iter()
            .map(|(id, c)| format!("{id}={c}"))
            .collect();
        format!(
            "s1|{}|{}|{}",
            self.tier.prefix(),
            self.max_types,
            items.join(",")
        )
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let parts: Vec<&str> = raw.splitn(4, '|').collect();
        if parts.len() != 4 || parts[0] != "s1" {
            return None;
        }
        let tier = match parts[1] {
            "1m" => CellTier::M1,
            "4m" => CellTier::M4,
            "16m" => CellTier::M16,
            "64m" => CellTier::M64,
            "256m" => CellTier::M256,
            _ => return None,
        };
        let max_types = parts[2].parse::<usize>().ok()?;
        let mut entries = Vec::new();
        if !parts[3].is_empty() {
            for pair in parts[3].split(',') {
                let (id, count_s) = pair.split_once('=')?;
                let count = count_s.parse::<u64>().ok()?;
                if count > 0 {
                    entries.push((id.to_string(), count));
                }
            }
        }
        Some(Self {
            tier,
            max_types,
            entries,
        })
    }
}

/// In-world lava transform recipe matching `data/megacells/recipe/transform/*.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LavaTransformRecipe {
    pub id: &'static str,
    pub result_id: &'static str,
    pub result_count: u8,
    pub base_ingot_desc: &'static str,
}

pub const LAVA_TRANSFORMS: &[LavaTransformRecipe] = &[
    LavaTransformRecipe {
        id: "megacells:transform/sky_steel_ingot",
        result_id: "megacells:sky_steel_ingot",
        result_count: 2,
        base_ingot_desc: "iron_ingot + charged_certus_quartz + sky_stone_block",
    },
    LavaTransformRecipe {
        id: "megacells:transform/sky_bronze_ingot",
        result_id: "megacells:sky_bronze_ingot",
        result_count: 2,
        base_ingot_desc: "copper_ingot + charged_certus_quartz + sky_stone_block",
    },
    LavaTransformRecipe {
        id: "megacells:transform/sky_osmium_ingot",
        result_id: "megacells:sky_osmium_ingot",
        result_count: 2,
        base_ingot_desc: "osmium_ingot + charged_certus_quartz + sky_stone_block",
    },
];

/// Parsed `/megacells` command variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MegaCommand {
    Info,
    Cell,
    Cells,
    Energy,
    Blocks,
    Compress { item_id: String },
    Cutoff { step: i32 },
    Store { amount: i32 },
}

impl MegaCommand {
    pub const USAGES: &'static [&'static str] = &[
        "megacells",
        "megacells info",
        "megacells cell",
        "megacells cells",
        "megacells energy",
        "megacells blocks",
        "megacells compress <item:id>",
        "megacells cutoff <step:integer>",
        "megacells store <amount:integer>",
    ];

    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().strip_prefix('/').unwrap_or(raw.trim());
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.is_empty() || parts[0] != "megacells" {
            return None;
        }
        match parts.get(1).copied() {
            None | Some("info") => Some(Self::Info),
            Some("cell") => Some(Self::Cell),
            Some("cells") => Some(Self::Cells),
            Some("energy") => Some(Self::Energy),
            Some("blocks") => Some(Self::Blocks),
            Some("compress") => {
                let item_id = parts.get(2)?.to_string();
                is_valid_id(&item_id).then_some(Self::Compress { item_id })
            }
            Some("cutoff") => {
                let step = parts.get(2)?.parse::<i32>().ok()?;
                Some(Self::Cutoff { step })
            }
            Some("store") => {
                let amount = parts.get(2)?.parse::<i32>().ok()?;
                Some(Self::Store { amount })
            }
            _ => None,
        }
    }
}

/// Format a large unsigned integer with thin ASCII commas (`12800000` -> `12,800,000`).
pub fn format_commas(n: u128) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}
