//! Pure domain rules for Refined Storage - Mekanism Integration.
//!
//! Zero Horizon types live in this module so every rule, calculation, codec, and
//! state machine can be unit-tested independently in `tests/logic/`.

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "refinedstorage_mekanism_integration";

/// Millibuckets per bucket (`Platform.INSTANCE.getBucketAmount()` on NeoForge).
pub const BUCKET_AMOUNT: u64 = 1_000;

/// Processing pattern limit for chemical resources (16 buckets = 16,000 mB).
pub const PROCESSING_PATTERN_LIMIT: u64 = 16 * BUCKET_AMOUNT;

/// Default importer/exporter transfer rate per operation (1 bucket = 1,000 mB).
pub const DEFAULT_TRANSFER_RATE: u64 = BUCKET_AMOUNT;

/// Importer/exporter transfer rate with a stack upgrade (64 buckets = 64,000 mB).
pub const STACK_UPGRADE_TRANSFER_RATE: u64 = 64 * BUCKET_AMOUNT;

/// Primary disassembly byproduct for disks (`ChemicalStorageDiskItem`).
pub const STORAGE_HOUSING_ID: &str = "refinedstorage:storage_housing";

/// Primary disassembly byproduct for storage blocks (`ChemicalStorageBlockBlockItem`).
pub const MACHINE_CASING_ID: &str = "refinedstorage:machine_casing";

/// Custom component / NBT key storing chemical tank data on items and block entities.
pub const STORAGE_COMPONENT_ID: &str = "refinedstorage_mekanism_integration:chemical_storage";

/// Native block entity type ID shared by all 5 chemical storage blocks.
pub const STORAGE_BLOCK_ENTITY_ID: &str =
    "refinedstorage_mekanism_integration:chemical_storage_block";

/// NBT string key inside `STORAGE_COMPONENT_ID` holding the encoded chemical map.
pub const STORAGE_DATA_KEY: &str = "chemicals";

/// NBT string key inside `STORAGE_COMPONENT_ID` holding the variant name.
pub const STORAGE_VARIANT_KEY: &str = "variant";

/// All 5 chemical storage tiers matching `ChemicalStorageVariant`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChemicalStorageVariant {
    /// 64 buckets (64,000 mB), default 2 FE/t.
    SixtyFourB,
    /// 256 buckets (256,000 mB), default 4 FE/t.
    TwoHundredFiftySixB,
    /// 1,024 buckets (1,024,000 mB), default 6 FE/t.
    ThousandTwentyFourB,
    /// 8,192 buckets (8,192,000 mB), default 8 FE/t.
    EightThousandNinetyTwoB,
    /// Infinite capacity, default 16 FE/t.
    Creative,
}

impl ChemicalStorageVariant {
    /// All variants in ascending tier order.
    pub const ALL: [Self; 5] = [
        Self::SixtyFourB,
        Self::TwoHundredFiftySixB,
        Self::ThousandTwentyFourB,
        Self::EightThousandNinetyTwoB,
        Self::Creative,
    ];

    /// Short canonical name matching `ChemicalStorageVariant.getName()`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::SixtyFourB => "64b",
            Self::TwoHundredFiftySixB => "256b",
            Self::ThousandTwentyFourB => "1024b",
            Self::EightThousandNinetyTwoB => "8192b",
            Self::Creative => "creative",
        }
    }

    /// Capacity in buckets, or `None` for Creative (infinite).
    pub const fn capacity_in_buckets(self) -> Option<u64> {
        match self {
            Self::SixtyFourB => Some(64),
            Self::TwoHundredFiftySixB => Some(256),
            Self::ThousandTwentyFourB => Some(1_024),
            Self::EightThousandNinetyTwoB => Some(8_192),
            Self::Creative => None,
        }
    }

    /// Capacity in millibuckets (`capacity_in_buckets * BUCKET_AMOUNT`), or `None` for Creative.
    pub const fn capacity_mb(self) -> Option<u64> {
        match self.capacity_in_buckets() {
            Some(b) => Some(b * BUCKET_AMOUNT),
            None => None,
        }
    }

    /// Default energy usage in FE/t matching `Config$ChemicalStorageBlockEntry`.
    pub const fn default_energy_usage(self) -> u64 {
        match self {
            Self::SixtyFourB => 2,
            Self::TwoHundredFiftySixB => 4,
            Self::ThousandTwentyFourB => 6,
            Self::EightThousandNinetyTwoB => 8,
            Self::Creative => 16,
        }
    }

    /// Full namespaced block ID (`refinedstorage_mekanism_integration:<name>_chemical_storage_block`).
    pub const fn block_id(self) -> &'static str {
        match self {
            Self::SixtyFourB => "refinedstorage_mekanism_integration:64b_chemical_storage_block",
            Self::TwoHundredFiftySixB => "refinedstorage_mekanism_integration:256b_chemical_storage_block",
            Self::ThousandTwentyFourB => "refinedstorage_mekanism_integration:1024b_chemical_storage_block",
            Self::EightThousandNinetyTwoB => "refinedstorage_mekanism_integration:8192b_chemical_storage_block",
            Self::Creative => "refinedstorage_mekanism_integration:creative_chemical_storage_block",
        }
    }

    /// Full namespaced disk item ID (`refinedstorage_mekanism_integration:<name>_chemical_storage_disk`).
    pub const fn disk_id(self) -> &'static str {
        match self {
            Self::SixtyFourB => "refinedstorage_mekanism_integration:64b_chemical_storage_disk",
            Self::TwoHundredFiftySixB => "refinedstorage_mekanism_integration:256b_chemical_storage_disk",
            Self::ThousandTwentyFourB => "refinedstorage_mekanism_integration:1024b_chemical_storage_disk",
            Self::EightThousandNinetyTwoB => "refinedstorage_mekanism_integration:8192b_chemical_storage_disk",
            Self::Creative => "refinedstorage_mekanism_integration:creative_chemical_storage_disk",
        }
    }

    /// Full namespaced storage part item ID, or `None` for Creative.
    pub const fn part_id(self) -> Option<&'static str> {
        match self {
            Self::SixtyFourB => Some("refinedstorage_mekanism_integration:64b_chemical_storage_part"),
            Self::TwoHundredFiftySixB => Some("refinedstorage_mekanism_integration:256b_chemical_storage_part"),
            Self::ThousandTwentyFourB => Some("refinedstorage_mekanism_integration:1024b_chemical_storage_part"),
            Self::EightThousandNinetyTwoB => Some("refinedstorage_mekanism_integration:8192b_chemical_storage_part"),
            Self::Creative => None,
        }
    }

    /// Human-readable display label.
    pub const fn display_name(self, kind: StorageKind) -> &'static str {
        match (self, kind) {
            (Self::SixtyFourB, StorageKind::Block) => "64B Chemical Storage Block",
            (Self::TwoHundredFiftySixB, StorageKind::Block) => "256B Chemical Storage Block",
            (Self::ThousandTwentyFourB, StorageKind::Block) => "1024B Chemical Storage Block",
            (Self::EightThousandNinetyTwoB, StorageKind::Block) => "8192B Chemical Storage Block",
            (Self::Creative, StorageKind::Block) => "Creative Chemical Storage Block",
            (Self::SixtyFourB, StorageKind::Disk) => "64B Chemical Storage Disk",
            (Self::TwoHundredFiftySixB, StorageKind::Disk) => "256B Chemical Storage Disk",
            (Self::ThousandTwentyFourB, StorageKind::Disk) => "1024B Chemical Storage Disk",
            (Self::EightThousandNinetyTwoB, StorageKind::Disk) => "8192B Chemical Storage Disk",
            (Self::Creative, StorageKind::Disk) => "Creative Chemical Storage Disk",
        }
    }

    /// Lower tiers that can upgrade directly into `self` (`StorageContainerUpgradeRecipe`).
    pub const fn upgrade_sources(self) -> &'static [Self] {
        match self {
            Self::SixtyFourB | Self::Creative => &[],
            Self::TwoHundredFiftySixB => &[Self::SixtyFourB],
            Self::ThousandTwentyFourB => &[Self::SixtyFourB, Self::TwoHundredFiftySixB],
            Self::EightThousandNinetyTwoB => &[
                Self::SixtyFourB,
                Self::TwoHundredFiftySixB,
                Self::ThousandTwentyFourB,
            ],
        }
    }

    /// Parse a variant from either its short name (`"64b"`), prefixed id
    /// (`"refinedstorage_mekanism_integration:64b"`), or any full disk/block/part id.
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().to_ascii_lowercase();
        let path = trimmed
            .strip_prefix("refinedstorage_mekanism_integration:")
            .unwrap_or(&trimmed);
        for v in Self::ALL {
            if path == v.name()
                || path == format!("{}_chemical_storage_block", v.name())
                || path == format!("{}_chemical_storage_disk", v.name())
                || path == format!("{}_chemical_storage_part", v.name())
            {
                return Some(v);
            }
        }
        None
    }

    /// Look up a variant and container kind from an item or block ID.
    pub fn from_container_id(id: &str) -> Option<(Self, StorageKind)> {
        for v in Self::ALL {
            if id == v.disk_id() {
                return Some((v, StorageKind::Disk));
            }
            if id == v.block_id() {
                return Some((v, StorageKind::Block));
            }
        }
        None
    }

    /// Look up a variant from a storage block ID.
    pub fn from_block_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.block_id() == id)
    }

    /// Look up a variant from a storage part item ID.
    pub fn from_part_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.part_id() == Some(id))
    }

    /// Whether `self` can be upgraded to `target`.
    pub fn can_upgrade_to(self, target: Self) -> bool {
        target.upgrade_sources().contains(&self)
    }

    /// Exact disassembly byproducts matching upstream:
    /// - Disk: `(storage_housing, storage_part)` (no part for Creative)
    /// - Block: `(machine_casing, storage_part)` (no part for Creative)
    pub const fn disassembly_byproducts(self, kind: StorageKind) -> (&'static str, Option<&'static str>) {
        let primary = match kind {
            StorageKind::Disk => STORAGE_HOUSING_ID,
            StorageKind::Block => MACHINE_CASING_ID,
        };
        (primary, self.part_id())
    }
}

/// Container form factor (disk item vs placed/item storage block).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageKind {
    /// Chemical storage disk (stored in disk drives or held).
    Disk,
    /// Chemical storage block (placeable world block).
    Block,
}

impl StorageKind {
    /// Short lowercase label (`"disk"` or `"block"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disk => "disk",
            Self::Block => "block",
        }
    }
}

/// Energy usage configuration mirroring `Config$ChemicalStorageBlockEntry`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnergyConfig {
    /// FE/t for the 64B Chemical Storage Block.
    pub usage_64b: u64,
    /// FE/t for the 256B Chemical Storage Block.
    pub usage_256b: u64,
    /// FE/t for the 1024B Chemical Storage Block.
    pub usage_1024b: u64,
    /// FE/t for the 8192B Chemical Storage Block.
    pub usage_8192b: u64,
    /// FE/t for the Creative Chemical Storage Block.
    pub usage_creative: u64,
}

impl Default for EnergyConfig {
    fn default() -> Self {
        Self {
            usage_64b: ChemicalStorageVariant::SixtyFourB.default_energy_usage(),
            usage_256b: ChemicalStorageVariant::TwoHundredFiftySixB.default_energy_usage(),
            usage_1024b: ChemicalStorageVariant::ThousandTwentyFourB.default_energy_usage(),
            usage_8192b: ChemicalStorageVariant::EightThousandNinetyTwoB.default_energy_usage(),
            usage_creative: ChemicalStorageVariant::Creative.default_energy_usage(),
        }
    }
}

impl EnergyConfig {
    /// Returns configured FE/t usage for `variant`.
    pub const fn usage_for(self, variant: ChemicalStorageVariant) -> u64 {
        match variant {
            ChemicalStorageVariant::SixtyFourB => self.usage_64b,
            ChemicalStorageVariant::TwoHundredFiftySixB => self.usage_256b,
            ChemicalStorageVariant::ThousandTwentyFourB => self.usage_1024b,
            ChemicalStorageVariant::EightThousandNinetyTwoB => self.usage_8192b,
            ChemicalStorageVariant::Creative => self.usage_creative,
        }
    }
}

/// Whether a chemical storage operation executes or simulates only (`Action.EXECUTE` vs `Action.SIMULATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferAction {
    /// Mutate the storage.
    Execute,
    /// Compute the result without mutating.
    Simulate,
}

/// Error returned when a storage operation cannot proceed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageError {
    /// Attempted to disassemble a non-empty storage container.
    NotEmpty,
    /// Attempted to upgrade to the same, lower, or Creative tier.
    InvalidUpgradeTarget,
    /// Invalid resource identifier.
    InvalidChemicalId,
}

/// Pure-Rust chemical storage tank supporting finite and Creative (infinite) capacities.
///
/// Uses a `BTreeMap` so iteration and serialization order are strictly deterministic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChemicalStorage {
    variant: ChemicalStorageVariant,
    contents: BTreeMap<String, u64>,
}

impl ChemicalStorage {
    /// Creates an empty storage container of `variant`.
    pub fn new(variant: ChemicalStorageVariant) -> Self {
        Self {
            variant,
            contents: BTreeMap::new(),
        }
    }

    /// Storage tier variant.
    pub const fn variant(&self) -> ChemicalStorageVariant {
        self.variant
    }

    /// Capacity in millibuckets, or `None` for Creative.
    pub const fn capacity_mb(&self) -> Option<u64> {
        self.variant.capacity_mb()
    }

    /// Total millibuckets currently stored (saturating).
    pub fn stored_total(&self) -> u64 {
        self.contents
            .values()
            .copied()
            .fold(0u64, u64::saturating_add)
    }

    /// Remaining millibuckets available, or `None` for Creative.
    pub fn remaining_mb(&self) -> Option<u64> {
        self.capacity_mb()
            .map(|cap| cap.saturating_sub(self.stored_total()))
    }

    /// Number of distinct chemical types stored.
    pub fn chemical_count(&self) -> usize {
        self.contents.len()
    }

    /// Returns true if no chemicals are stored.
    pub fn is_empty(&self) -> bool {
        self.contents.is_empty()
    }

    /// Stored amount of a specific chemical in millibuckets.
    pub fn amount_of(&self, chemical_id: &str) -> u64 {
        self.contents.get(chemical_id).copied().unwrap_or(0)
    }

    /// Sorted snapshot of all stored chemicals `(id, amount_mb)`.
    pub fn entries(&self) -> Vec<(&str, u64)> {
        self.contents
            .iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect()
    }

    /// Fill percentage in `0.0..=100.0` (`0.0` for Creative since capacity is infinite).
    pub fn fill_percent(&self) -> f64 {
        match self.capacity_mb() {
            Some(cap) if cap > 0 => (self.stored_total() as f64 / cap as f64 * 100.0).min(100.0),
            _ => 0.0,
        }
    }

    /// Inserts up to `amount` mB of `chemical_id`, returning the actual amount inserted.
    pub fn insert(&mut self, chemical_id: &str, amount: u64, action: TransferAction) -> u64 {
        if amount == 0 || !is_valid_id(chemical_id) {
            return 0;
        }
        let inserted = match self.remaining_mb() {
            Some(rem) => amount.min(rem),
            None => amount,
        };
        if inserted == 0 {
            return 0;
        }
        if action == TransferAction::Execute {
            let entry = self.contents.entry(chemical_id.to_owned()).or_insert(0);
            *entry = entry.saturating_add(inserted);
        }
        inserted
    }

    /// Extracts up to `amount` mB of `chemical_id`, returning the actual amount extracted.
    ///
    /// For Creative storage, extracting returns up to `amount` while leaving the stored
    /// reference intact (if the chemical is present).
    pub fn extract(&mut self, chemical_id: &str, amount: u64, action: TransferAction) -> u64 {
        if amount == 0 {
            return 0;
        }
        let available = self.amount_of(chemical_id);
        if available == 0 {
            return 0;
        }
        if self.variant == ChemicalStorageVariant::Creative {
            return amount;
        }
        let extracted = amount.min(available);
        if action == TransferAction::Execute {
            let remaining = available - extracted;
            if remaining == 0 {
                self.contents.remove(chemical_id);
            } else {
                self.contents.insert(chemical_id.to_owned(), remaining);
            }
        }
        extracted
    }

    /// Removes all stored chemicals and returns the total millibuckets cleared.
    pub fn clear(&mut self) -> u64 {
        let total = self.stored_total();
        self.contents.clear();
        total
    }

    /// Attempts disassembly following RS rules: only allowed when empty.
    pub fn try_disassemble(
        &self,
        kind: StorageKind,
    ) -> Result<(&'static str, Option<&'static str>), StorageError> {
        if !self.is_empty() {
            return Err(StorageError::NotEmpty);
        }
        Ok(self.variant.disassembly_byproducts(kind))
    }

    /// Upgrades this storage container to a higher tier while preserving all stored chemicals.
    pub fn upgrade_to(&self, target: ChemicalStorageVariant) -> Result<Self, StorageError> {
        if !self.variant.can_upgrade_to(target) {
            return Err(StorageError::InvalidUpgradeTarget);
        }
        Ok(Self {
            variant: target,
            contents: self.contents.clone(),
        })
    }

    /// Deterministic compact encoding for `custom_data` NBT (`"id=amt;id=amt"`).
    pub fn encode_contents(&self) -> String {
        self.contents
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(";")
    }

    /// Decodes a string produced by [`Self::encode_contents`], clamping to capacity.
    pub fn decode_contents(variant: ChemicalStorageVariant, raw: &str) -> Self {
        let mut storage = Self::new(variant);
        if raw.trim().is_empty() {
            return storage;
        }
        for pair in raw.split(';') {
            let Some((id, amt_str)) = pair.split_once('=') else {
                continue;
            };
            let id = id.trim();
            let Ok(amount) = amt_str.trim().parse::<u64>() else {
                continue;
            };
            let _ = storage.insert(id, amount, TransferAction::Execute);
        }
        storage
    }

    /// Concise human-readable status summary.
    pub fn summary(&self, kind: StorageKind) -> String {
        let energy = EnergyConfig::default().usage_for(self.variant);
        let cap_text = match self.capacity_mb() {
            Some(cap) => format!(
                "{} / {} mB ({:.1}%)",
                self.stored_total(),
                cap,
                self.fill_percent()
            ),
            None => format!("{} mB (Infinite)", self.stored_total()),
        };
        let header = format!(
            "{} [{} | {} FE/t]",
            self.variant.display_name(kind),
            cap_text,
            energy
        );
        if self.contents.is_empty() {
            return format!("{header} — empty (disassemblable)");
        }
        let items = self
            .contents
            .iter()
            .map(|(k, v)| format!("{k}: {v} mB"))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{header} — {items}")
    }
}

/// Computes importer/exporter transfer quota matching upstream factory rules.
pub fn transfer_quota(has_stack_upgrade: bool, available_mb: u64) -> u64 {
    let cap = if has_stack_upgrade {
        STACK_UPGRADE_TRANSFER_RATE
    } else {
        DEFAULT_TRANSFER_RATE
    };
    cap.min(available_mb)
}

/// Outcome of matching a crafting grid against chemical storage upgrade rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeCraftMatch {
    /// Whether the upgraded result is a disk or block.
    pub kind: StorageKind,
    /// Original lower-tier variant.
    pub from: ChemicalStorageVariant,
    /// Upgraded target variant.
    pub to: ChemicalStorageVariant,
    /// Preserved storage state at the target tier.
    pub upgraded: ChemicalStorage,
}

/// Matches a crafting grid containing exactly one lower-tier chemical storage container
/// and one higher-tier chemical storage part (`StorageContainerUpgradeRecipe`).
pub fn match_upgrade_craft(
    inputs: &[(&str, Option<&ChemicalStorage>)],
) -> Option<UpgradeCraftMatch> {
    let mut container: Option<(ChemicalStorageVariant, StorageKind, Option<&ChemicalStorage>)> =
        None;
    let mut part: Option<ChemicalStorageVariant> = None;

    for &(id, stored) in inputs {
        if id.is_empty() || id == "minecraft:air" {
            continue;
        }
        if let Some((variant, kind)) = ChemicalStorageVariant::from_container_id(id) {
            if container.is_some() {
                return None;
            }
            container = Some((variant, kind, stored));
        } else if let Some(target_variant) = ChemicalStorageVariant::from_part_id(id) {
            if part.is_some() {
                return None;
            }
            part = Some(target_variant);
        } else {
            return None;
        }
    }

    let (from, kind, stored) = container?;
    let to = part?;
    if !from.can_upgrade_to(to) {
        return None;
    }
    let source_storage = stored
        .cloned()
        .unwrap_or_else(|| ChemicalStorage::new(from));
    let upgraded = source_storage.upgrade_to(to).ok()?;
    Some(UpgradeCraftMatch {
        kind,
        from,
        to,
        upgraded,
    })
}

/// Validates a namespaced or bare resource identifier (lowercase ASCII, digits, `_`, `-`, `.`, `:`, `/`).
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/'))
}

/// Formats an overview of all 5 chemical storage tiers and transfer constants.
pub fn format_all_tiers(cfg: EnergyConfig) -> String {
    let mut lines = Vec::with_capacity(ChemicalStorageVariant::ALL.len() + 2);
    lines.push("Refined Storage - Mekanism Integration (1.2.0):".to_owned());
    for v in ChemicalStorageVariant::ALL {
        let cap = match v.capacity_in_buckets() {
            Some(b) => format!("{b}B ({} mB)", b * BUCKET_AMOUNT),
            None => "Infinite".to_owned(),
        };
        lines.push(format!(
            "  - {} | {} | {} FE/t",
            v.name(),
            cap,
            cfg.usage_for(v)
        ));
    }
    lines.push(format!(
        "Transfer rates: {} mB/op default, {} mB/op with Stack Upgrade (pattern limit: {} mB).",
        DEFAULT_TRANSFER_RATE, STACK_UPGRADE_TRANSFER_RATE, PROCESSING_PATTERN_LIMIT
    ));
    lines.join("\n")
}

/// Formats detailed info for a single tier.
pub fn format_tier_info(variant: ChemicalStorageVariant, cfg: EnergyConfig) -> String {
    let cap = match variant.capacity_in_buckets() {
        Some(b) => format!("{b}B ({} mB)", b * BUCKET_AMOUNT),
        None => "Infinite".to_owned(),
    };
    let part = variant.part_id().unwrap_or("none");
    let sources: Vec<&str> = variant.upgrade_sources().iter().map(|v| v.name()).collect();
    let upgrade_line = if sources.is_empty() {
        "none".to_owned()
    } else {
        sources.join(", ")
    };
    format!(
        "Tier {}: capacity={}, energy={} FE/t, block={}, disk={}, part={}, upgrades_from=[{}]",
        variant.name(),
        cap,
        cfg.usage_for(variant),
        variant.block_id(),
        variant.disk_id(),
        part,
        upgrade_line
    )
}
