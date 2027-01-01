//! Pure domain rules for Sophisticated Storage (`sophisticatedstorage`).
//!
//! Zero Horizon types — fully unit-tested in `tests/logic/`.
//! Numeric defaults match `sophisticatedstorage-1.21.1-1.6.10.2206.jar` (`Config$Server`,
//! `ModItems`, `PackingTapeItem`, `StorageToolItem$Mode`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "sophisticatedstorage";

/// Default controller connection radius (`Config$Server.controllerRange`).
pub const CONTROLLER_RANGE_DEFAULT: i32 = 15;
pub const CONTROLLER_RANGE_MIN: i32 = 4;
pub const CONTROLLER_RANGE_MAX: i32 = 64;

/// Maximum stack upgrade omega multiplier (`i32::MAX / 64` from en_us tooltip `×33,554,431`).
pub const STACK_OMEGA_MULTIPLIER: i64 = 33_554_431;

/// Packing tape durabilities from `ModItems` (`new PackingTapeItem(8, false)` / `(32, true)`).
pub const PACKING_TAPE_DURABILITY: u32 = 8;
pub const SUPER_PACKING_TAPE_DURABILITY: u32 = 32;

/// Number of data slots displayed per page when a storage exceeds vanilla 9x6 (54 slots).
pub const PAGE_DATA_SLOTS: usize = 45;

/// Hopper upgrade cadence and throughput defaults (`Config$Server`).
pub const HOPPER_COOLDOWN_TICKS: u32 = 8;
pub const HOPPER_ITEMS_PER_OP: u32 = 1;
pub const HOPPER_FILTER_SLOTS: usize = 2;

pub const ADVANCED_HOPPER_COOLDOWN_TICKS: u32 = 2;
pub const ADVANCED_HOPPER_ITEMS_PER_OP: u32 = 4;
pub const ADVANCED_HOPPER_FILTER_SLOTS: usize = 4;

/// Validate a namespaced or path identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/'))
}

/// Strip `sophisticatedstorage:` prefix if present.
pub fn strip_mod_prefix(id: &str) -> &str {
    id.strip_prefix("sophisticatedstorage:").unwrap_or(id)
}

/// All 11 wood variants used for `storage_connector` blocks.
pub const WOOD_VARIANTS: [&str; 11] = [
    "acacia",
    "bamboo",
    "birch",
    "cherry",
    "crimson",
    "dark_oak",
    "jungle",
    "mangrove",
    "oak",
    "spruce",
    "warped",
];

/// Storage material tier in ascending progression order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StorageTier {
    Wood,
    Copper,
    Iron,
    Gold,
    Diamond,
    Netherite,
}

impl StorageTier {
    pub const ALL: [StorageTier; 6] = [
        StorageTier::Wood,
        StorageTier::Copper,
        StorageTier::Iron,
        StorageTier::Gold,
        StorageTier::Diamond,
        StorageTier::Netherite,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            StorageTier::Wood => "wood",
            StorageTier::Copper => "copper",
            StorageTier::Iron => "iron",
            StorageTier::Gold => "gold",
            StorageTier::Diamond => "diamond",
            StorageTier::Netherite => "netherite",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "wood" | "basic" | "wooden" => Some(StorageTier::Wood),
            "copper" => Some(StorageTier::Copper),
            "iron" => Some(StorageTier::Iron),
            "gold" => Some(StorageTier::Gold),
            "diamond" => Some(StorageTier::Diamond),
            "netherite" => Some(StorageTier::Netherite),
            _ => None,
        }
    }

    /// Standard slot count for barrel/chest/shulker (`Config$Server`).
    pub const fn inventory_slots(self) -> usize {
        match self {
            StorageTier::Wood => 27,
            StorageTier::Copper => 45,
            StorageTier::Iron => 54,
            StorageTier::Gold => 81,
            StorageTier::Diamond => 108,
            StorageTier::Netherite => 132,
        }
    }

    /// Upgrade slot count for this tier (`Config$Server`).
    pub const fn upgrade_slots(self) -> usize {
        match self {
            StorageTier::Wood => 1,
            StorageTier::Copper => 1,
            StorageTier::Iron => 2,
            StorageTier::Gold => 3,
            StorageTier::Diamond => 4,
            StorageTier::Netherite => 5,
        }
    }

    /// Base stack multiplier for Limited Barrels I–IV (`Config$Server`).
    pub const fn limited_base_multiplier(self, variant: u8) -> i64 {
        match (variant, self) {
            (1, StorageTier::Wood) => 32,
            (1, StorageTier::Copper) => 53,
            (1, StorageTier::Iron) => 64,
            (1, StorageTier::Gold) => 96,
            (1, StorageTier::Diamond) => 128,
            (1, StorageTier::Netherite) => 160,

            (2, StorageTier::Wood) => 16,
            (2, StorageTier::Copper) => 27,
            (2, StorageTier::Iron) => 32,
            (2, StorageTier::Gold) => 48,
            (2, StorageTier::Diamond) => 64,
            (2, StorageTier::Netherite) => 80,

            (3, StorageTier::Wood) => 10,
            (3, StorageTier::Copper) => 17,
            (3, StorageTier::Iron) => 20,
            (3, StorageTier::Gold) => 30,
            (3, StorageTier::Diamond) => 40,
            (3, StorageTier::Netherite) => 50,

            (4, StorageTier::Wood) => 8,
            (4, StorageTier::Copper) => 13,
            (4, StorageTier::Iron) => 16,
            (4, StorageTier::Gold) => 24,
            (4, StorageTier::Diamond) => 32,
            (4, StorageTier::Netherite) => 40,

            _ => 1,
        }
    }

    pub const fn is_fireproof(self) -> bool {
        matches!(self, StorageTier::Netherite)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            StorageTier::Wood => "Wood",
            StorageTier::Copper => "Copper",
            StorageTier::Iron => "Iron",
            StorageTier::Gold => "Gold",
            StorageTier::Diamond => "Diamond",
            StorageTier::Netherite => "Netherite",
        }
    }
}

/// Kind of Sophisticated Storage container block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StorageKind {
    Barrel,
    Chest,
    ShulkerBox,
    /// Limited barrel with 1..=4 bulk slots.
    LimitedBarrel(u8),
}

impl StorageKind {
    pub const fn is_limited(self) -> bool {
        matches!(self, StorageKind::LimitedBarrel(_))
    }

    pub const fn is_shulker(self) -> bool {
        matches!(self, StorageKind::ShulkerBox)
    }

    pub const fn limited_slots(self) -> Option<usize> {
        match self {
            StorageKind::LimitedBarrel(n) => Some(n as usize),
            _ => None,
        }
    }
}

/// Full specification derived from a storage block id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StorageSpec {
    pub kind: StorageKind,
    pub tier: StorageTier,
}

impl StorageSpec {
    pub const fn slot_count(self) -> usize {
        match self.kind {
            StorageKind::LimitedBarrel(n) => n as usize,
            StorageKind::Barrel | StorageKind::Chest | StorageKind::ShulkerBox => {
                self.tier.inventory_slots()
            }
        }
    }

    pub const fn upgrade_slots(self) -> usize {
        self.tier.upgrade_slots()
    }

    pub const fn base_stack_multiplier(self) -> i64 {
        match self.kind {
            StorageKind::LimitedBarrel(n) => self.tier.limited_base_multiplier(n),
            _ => 1,
        }
    }

    /// Number of vanilla 9x6 pages needed to view this container.
    /// Containers with <= 54 slots fit on a single exact-height chest menu.
    pub const fn page_count(self) -> usize {
        let slots = self.slot_count();
        if slots <= 54 {
            1
        } else {
            slots.div_ceil(PAGE_DATA_SLOTS)
        }
    }

    /// Row count for the vanilla chest menu showing this storage.
    pub const fn menu_rows(self) -> usize {
        let slots = self.slot_count();
        if slots <= 9 {
            1
        } else if slots <= 18 {
            2
        } else if slots <= 27 {
            3
        } else if slots <= 36 {
            4
        } else if slots <= 45 {
            5
        } else {
            6
        }
    }

    /// Canonical namespaced block ID for this `(kind, tier)` pair.
    pub fn block_id(self) -> &'static str {
        match (self.kind, self.tier) {
            (StorageKind::Barrel, StorageTier::Wood) => "sophisticatedstorage:barrel",
            (StorageKind::Barrel, StorageTier::Copper) => "sophisticatedstorage:copper_barrel",
            (StorageKind::Barrel, StorageTier::Iron) => "sophisticatedstorage:iron_barrel",
            (StorageKind::Barrel, StorageTier::Gold) => "sophisticatedstorage:gold_barrel",
            (StorageKind::Barrel, StorageTier::Diamond) => "sophisticatedstorage:diamond_barrel",
            (StorageKind::Barrel, StorageTier::Netherite) => "sophisticatedstorage:netherite_barrel",

            (StorageKind::Chest, StorageTier::Wood) => "sophisticatedstorage:chest",
            (StorageKind::Chest, StorageTier::Copper) => "sophisticatedstorage:copper_chest",
            (StorageKind::Chest, StorageTier::Iron) => "sophisticatedstorage:iron_chest",
            (StorageKind::Chest, StorageTier::Gold) => "sophisticatedstorage:gold_chest",
            (StorageKind::Chest, StorageTier::Diamond) => "sophisticatedstorage:diamond_chest",
            (StorageKind::Chest, StorageTier::Netherite) => "sophisticatedstorage:netherite_chest",

            (StorageKind::ShulkerBox, StorageTier::Wood) => "sophisticatedstorage:shulker_box",
            (StorageKind::ShulkerBox, StorageTier::Copper) => "sophisticatedstorage:copper_shulker_box",
            (StorageKind::ShulkerBox, StorageTier::Iron) => "sophisticatedstorage:iron_shulker_box",
            (StorageKind::ShulkerBox, StorageTier::Gold) => "sophisticatedstorage:gold_shulker_box",
            (StorageKind::ShulkerBox, StorageTier::Diamond) => "sophisticatedstorage:diamond_shulker_box",
            (StorageKind::ShulkerBox, StorageTier::Netherite) => "sophisticatedstorage:netherite_shulker_box",

            (StorageKind::LimitedBarrel(1), StorageTier::Wood) => "sophisticatedstorage:limited_barrel_1",
            (StorageKind::LimitedBarrel(1), StorageTier::Copper) => "sophisticatedstorage:limited_copper_barrel_1",
            (StorageKind::LimitedBarrel(1), StorageTier::Iron) => "sophisticatedstorage:limited_iron_barrel_1",
            (StorageKind::LimitedBarrel(1), StorageTier::Gold) => "sophisticatedstorage:limited_gold_barrel_1",
            (StorageKind::LimitedBarrel(1), StorageTier::Diamond) => "sophisticatedstorage:limited_diamond_barrel_1",
            (StorageKind::LimitedBarrel(1), StorageTier::Netherite) => "sophisticatedstorage:limited_netherite_barrel_1",

            (StorageKind::LimitedBarrel(2), StorageTier::Wood) => "sophisticatedstorage:limited_barrel_2",
            (StorageKind::LimitedBarrel(2), StorageTier::Copper) => "sophisticatedstorage:limited_copper_barrel_2",
            (StorageKind::LimitedBarrel(2), StorageTier::Iron) => "sophisticatedstorage:limited_iron_barrel_2",
            (StorageKind::LimitedBarrel(2), StorageTier::Gold) => "sophisticatedstorage:limited_gold_barrel_2",
            (StorageKind::LimitedBarrel(2), StorageTier::Diamond) => "sophisticatedstorage:limited_diamond_barrel_2",
            (StorageKind::LimitedBarrel(2), StorageTier::Netherite) => "sophisticatedstorage:limited_netherite_barrel_2",

            (StorageKind::LimitedBarrel(3), StorageTier::Wood) => "sophisticatedstorage:limited_barrel_3",
            (StorageKind::LimitedBarrel(3), StorageTier::Copper) => "sophisticatedstorage:limited_copper_barrel_3",
            (StorageKind::LimitedBarrel(3), StorageTier::Iron) => "sophisticatedstorage:limited_iron_barrel_3",
            (StorageKind::LimitedBarrel(3), StorageTier::Gold) => "sophisticatedstorage:limited_gold_barrel_3",
            (StorageKind::LimitedBarrel(3), StorageTier::Diamond) => "sophisticatedstorage:limited_diamond_barrel_3",
            (StorageKind::LimitedBarrel(3), StorageTier::Netherite) => "sophisticatedstorage:limited_netherite_barrel_3",

            (StorageKind::LimitedBarrel(4), StorageTier::Wood) => "sophisticatedstorage:limited_barrel_4",
            (StorageKind::LimitedBarrel(4), StorageTier::Copper) => "sophisticatedstorage:limited_copper_barrel_4",
            (StorageKind::LimitedBarrel(4), StorageTier::Iron) => "sophisticatedstorage:limited_iron_barrel_4",
            (StorageKind::LimitedBarrel(4), StorageTier::Gold) => "sophisticatedstorage:limited_gold_barrel_4",
            (StorageKind::LimitedBarrel(4), StorageTier::Diamond) => "sophisticatedstorage:limited_diamond_barrel_4",
            (StorageKind::LimitedBarrel(4), StorageTier::Netherite) => "sophisticatedstorage:limited_netherite_barrel_4",

            _ => "sophisticatedstorage:barrel",
        }
    }
}

/// Look up a `StorageSpec` from a block id (with or without `sophisticatedstorage:`).
pub fn storage_spec(block_id: &str) -> Option<StorageSpec> {
    let p = strip_mod_prefix(block_id);
    if let Some(rest) = p.strip_prefix("limited_") {
        let (mid, num) = rest.rsplit_once('_')?;
        let variant: u8 = num.parse().ok()?;
        if !(1..=4).contains(&variant) {
            return None;
        }
        let tier = match mid {
            "barrel" => StorageTier::Wood,
            "copper_barrel" => StorageTier::Copper,
            "iron_barrel" => StorageTier::Iron,
            "gold_barrel" => StorageTier::Gold,
            "diamond_barrel" => StorageTier::Diamond,
            "netherite_barrel" => StorageTier::Netherite,
            _ => return None,
        };
        return Some(StorageSpec {
            kind: StorageKind::LimitedBarrel(variant),
            tier,
        });
    }
    match p {
        "barrel" => Some(StorageSpec { kind: StorageKind::Barrel, tier: StorageTier::Wood }),
        "copper_barrel" => Some(StorageSpec { kind: StorageKind::Barrel, tier: StorageTier::Copper }),
        "iron_barrel" => Some(StorageSpec { kind: StorageKind::Barrel, tier: StorageTier::Iron }),
        "gold_barrel" => Some(StorageSpec { kind: StorageKind::Barrel, tier: StorageTier::Gold }),
        "diamond_barrel" => Some(StorageSpec { kind: StorageKind::Barrel, tier: StorageTier::Diamond }),
        "netherite_barrel" => Some(StorageSpec { kind: StorageKind::Barrel, tier: StorageTier::Netherite }),

        "chest" => Some(StorageSpec { kind: StorageKind::Chest, tier: StorageTier::Wood }),
        "copper_chest" => Some(StorageSpec { kind: StorageKind::Chest, tier: StorageTier::Copper }),
        "iron_chest" => Some(StorageSpec { kind: StorageKind::Chest, tier: StorageTier::Iron }),
        "gold_chest" => Some(StorageSpec { kind: StorageKind::Chest, tier: StorageTier::Gold }),
        "diamond_chest" => Some(StorageSpec { kind: StorageKind::Chest, tier: StorageTier::Diamond }),
        "netherite_chest" => Some(StorageSpec { kind: StorageKind::Chest, tier: StorageTier::Netherite }),

        "shulker_box" => Some(StorageSpec { kind: StorageKind::ShulkerBox, tier: StorageTier::Wood }),
        "copper_shulker_box" => Some(StorageSpec { kind: StorageKind::ShulkerBox, tier: StorageTier::Copper }),
        "iron_shulker_box" => Some(StorageSpec { kind: StorageKind::ShulkerBox, tier: StorageTier::Iron }),
        "gold_shulker_box" => Some(StorageSpec { kind: StorageKind::ShulkerBox, tier: StorageTier::Gold }),
        "diamond_shulker_box" => Some(StorageSpec { kind: StorageKind::ShulkerBox, tier: StorageTier::Diamond }),
        "netherite_shulker_box" => Some(StorageSpec { kind: StorageKind::ShulkerBox, tier: StorageTier::Netherite }),
        _ => None,
    }
}

/// True for any of the 11 wooden `*_storage_connector` blocks.
pub fn is_connector_block(block_id: &str) -> bool {
    let p = strip_mod_prefix(block_id);
    p.strip_suffix("_storage_connector")
        .is_some_and(|w| WOOD_VARIANTS.contains(&w))
}

/// True for controller-network node blocks (`controller`, connectors, link, io, input, output).
pub fn is_network_node(block_id: &str) -> bool {
    let p = strip_mod_prefix(block_id);
    matches!(p, "controller" | "storage_link" | "storage_io" | "storage_input" | "storage_output")
        || is_connector_block(p)
}

/// Map a vanilla block ID to its Basic Tier Upgrade destination (`basic_tier_upgrade`).
pub fn basic_tier_target(vanilla_block_id: &str) -> Option<&'static str> {
    match vanilla_block_id {
        "minecraft:barrel" => Some("sophisticatedstorage:barrel"),
        "minecraft:chest" | "minecraft:trapped_chest" => Some("sophisticatedstorage:chest"),
        id if id == "minecraft:shulker_box" || id.ends_with("_shulker_box") && id.starts_with("minecraft:") => {
            Some("sophisticatedstorage:shulker_box")
        }
        _ => None,
    }
}

/// A tier upgrade item transitioning `(from_tier -> to_tier)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TierUpgrade {
    pub from: Option<StorageTier>,
    pub to: StorageTier,
}

/// Parse one of the 16 tier upgrade items (`basic_tier_upgrade` + 15 material transitions).
pub fn parse_tier_upgrade(item_id: &str) -> Option<TierUpgrade> {
    match strip_mod_prefix(item_id) {
        "basic_tier_upgrade" => Some(TierUpgrade { from: None, to: StorageTier::Wood }),
        "basic_to_copper_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Wood), to: StorageTier::Copper }),
        "basic_to_iron_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Wood), to: StorageTier::Iron }),
        "basic_to_gold_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Wood), to: StorageTier::Gold }),
        "basic_to_diamond_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Wood), to: StorageTier::Diamond }),
        "basic_to_netherite_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Wood), to: StorageTier::Netherite }),
        "copper_to_iron_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Copper), to: StorageTier::Iron }),
        "copper_to_gold_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Copper), to: StorageTier::Gold }),
        "copper_to_diamond_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Copper), to: StorageTier::Diamond }),
        "copper_to_netherite_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Copper), to: StorageTier::Netherite }),
        "iron_to_gold_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Iron), to: StorageTier::Gold }),
        "iron_to_diamond_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Iron), to: StorageTier::Diamond }),
        "iron_to_netherite_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Iron), to: StorageTier::Netherite }),
        "gold_to_diamond_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Gold), to: StorageTier::Diamond }),
        "gold_to_netherite_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Gold), to: StorageTier::Netherite }),
        "diamond_to_netherite_tier_upgrade" => Some(TierUpgrade { from: Some(StorageTier::Diamond), to: StorageTier::Netherite }),
        _ => None,
    }
}

/// Resolve the destination block ID when applying a tier upgrade item to a placed block.
pub fn apply_tier_upgrade(block_id: &str, upgrade_item_id: &str) -> Option<&'static str> {
    let upg = parse_tier_upgrade(upgrade_item_id)?;
    match upg.from {
        None => basic_tier_target(block_id),
        Some(expected_from) => {
            let spec = storage_spec(block_id)?;
            if spec.tier != expected_from {
                return None;
            }
            Some(StorageSpec { kind: spec.kind, tier: upg.to }.block_id())
        }
    }
}

/// All 16 tier upgrade item IDs.
pub const TIER_UPGRADE_ITEMS: [&str; 16] = [
    "sophisticatedstorage:basic_tier_upgrade",
    "sophisticatedstorage:basic_to_copper_tier_upgrade",
    "sophisticatedstorage:basic_to_iron_tier_upgrade",
    "sophisticatedstorage:basic_to_gold_tier_upgrade",
    "sophisticatedstorage:basic_to_diamond_tier_upgrade",
    "sophisticatedstorage:basic_to_netherite_tier_upgrade",
    "sophisticatedstorage:copper_to_iron_tier_upgrade",
    "sophisticatedstorage:copper_to_gold_tier_upgrade",
    "sophisticatedstorage:copper_to_diamond_tier_upgrade",
    "sophisticatedstorage:copper_to_netherite_tier_upgrade",
    "sophisticatedstorage:iron_to_gold_tier_upgrade",
    "sophisticatedstorage:iron_to_diamond_tier_upgrade",
    "sophisticatedstorage:iron_to_netherite_tier_upgrade",
    "sophisticatedstorage:gold_to_diamond_tier_upgrade",
    "sophisticatedstorage:gold_to_netherite_tier_upgrade",
    "sophisticatedstorage:diamond_to_netherite_tier_upgrade",
];

/// Stack multiplier or divisor upgrade.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StackModifier {
    Multiply(i64),
    Divide(i64),
}

impl StackModifier {
    pub const TIER_1: Self = Self::Multiply(2);
    pub const TIER_1_PLUS: Self = Self::Multiply(3);
    pub const TIER_2: Self = Self::Multiply(4);
    pub const TIER_3: Self = Self::Multiply(8);
    pub const TIER_4: Self = Self::Multiply(16);
    pub const TIER_5: Self = Self::Multiply(32);
    pub const OMEGA: Self = Self::Multiply(STACK_OMEGA_MULTIPLIER);
    pub const DOWNGRADE_1: Self = Self::Divide(8);
    pub const DOWNGRADE_2: Self = Self::Divide(16);
    pub const DOWNGRADE_3: Self = Self::Divide(32);
}

/// Parse a stack upgrade or downgrade item ID.
pub fn parse_stack_modifier(item_id: &str) -> Option<StackModifier> {
    match strip_mod_prefix(item_id) {
        "stack_upgrade_tier_1" => Some(StackModifier::TIER_1),
        "stack_upgrade_tier_1_plus" => Some(StackModifier::TIER_1_PLUS),
        "stack_upgrade_tier_2" => Some(StackModifier::TIER_2),
        "stack_upgrade_tier_3" => Some(StackModifier::TIER_3),
        "stack_upgrade_tier_4" => Some(StackModifier::TIER_4),
        "stack_upgrade_tier_5" => Some(StackModifier::TIER_5),
        "stack_upgrade_omega_tier" => Some(StackModifier::OMEGA),
        "stack_downgrade_tier_1" => Some(StackModifier::DOWNGRADE_1),
        "stack_downgrade_tier_2" => Some(StackModifier::DOWNGRADE_2),
        "stack_downgrade_tier_3" => Some(StackModifier::DOWNGRADE_3),
        _ => None,
    }
}

/// Validate a stack upgrade conversion item (`stack_upgrade_tier_X_to_tier_Y_conversion`).
pub fn apply_stack_conversion(current_item_id: &str, conversion_item_id: &str) -> Option<&'static str> {
    let cur = strip_mod_prefix(current_item_id);
    let conv = strip_mod_prefix(conversion_item_id);
    match (cur, conv) {
        ("stack_upgrade_tier_1", "stack_upgrade_tier_1_to_tier_1_plus_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_1_plus"),
        ("stack_upgrade_tier_1", "stack_upgrade_tier_1_to_tier_2_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_2"),
        ("stack_upgrade_tier_1", "stack_upgrade_tier_1_to_tier_3_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_3"),
        ("stack_upgrade_tier_1", "stack_upgrade_tier_1_to_tier_4_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_4"),
        ("stack_upgrade_tier_1", "stack_upgrade_tier_1_to_tier_5_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_5"),

        ("stack_upgrade_tier_1_plus", "stack_upgrade_tier_1_plus_to_tier_2_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_2"),
        ("stack_upgrade_tier_1_plus", "stack_upgrade_tier_1_plus_to_tier_3_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_3"),
        ("stack_upgrade_tier_1_plus", "stack_upgrade_tier_1_plus_to_tier_4_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_4"),
        ("stack_upgrade_tier_1_plus", "stack_upgrade_tier_1_plus_to_tier_5_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_5"),

        ("stack_upgrade_tier_2", "stack_upgrade_tier_2_to_tier_3_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_3"),
        ("stack_upgrade_tier_2", "stack_upgrade_tier_2_to_tier_4_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_4"),
        ("stack_upgrade_tier_2", "stack_upgrade_tier_2_to_tier_5_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_5"),

        ("stack_upgrade_tier_3", "stack_upgrade_tier_3_to_tier_4_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_4"),
        ("stack_upgrade_tier_3", "stack_upgrade_tier_3_to_tier_5_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_5"),

        ("stack_upgrade_tier_4", "stack_upgrade_tier_4_to_tier_5_conversion") => Some("sophisticatedstorage:stack_upgrade_tier_5"),
        _ => None,
    }
}

/// Compute overflow-safe effective slot capacity for an item with vanilla max stack `max_stack`,
/// base container multiplier `base_mult` (1 for normal storages, 8..=160 for limited barrels),
/// and installed stack modifiers. Clamped to `[1, i32::MAX as i64]`.
pub fn effective_slot_capacity(max_stack: i64, base_mult: i64, modifiers: &[StackModifier]) -> i64 {
    let base = max_stack.max(1).saturating_mul(base_mult.max(1));
    let mut cap = base as i128;
    let mut has_omega = false;
    let mut min_divisor: Option<i128> = None;

    for m in modifiers {
        match *m {
            StackModifier::Multiply(k) => {
                if k >= STACK_OMEGA_MULTIPLIER {
                    has_omega = true;
                } else if k > 0 {
                    cap = cap.saturating_mul(k as i128);
                }
            }
            StackModifier::Divide(d) if d > 1 => {
                min_divisor = Some(min_divisor.map_or(d as i128, |prev| prev.max(d as i128)));
            }
            _ => {}
        }
    }

    if has_omega {
        let omega_cap = (max_stack.max(1) as i128).saturating_mul(STACK_OMEGA_MULTIPLIER as i128);
        cap = cap.max(omega_cap);
    }

    if let Some(d) = min_divisor {
        cap = (cap / d).max(1);
    }

    cap.clamp(1, i32::MAX as i128) as i64
}

/// Classification of every functional upgrade item in Sophisticated Storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UpgradeKind {
    Pickup { advanced: bool },
    Filter { advanced: bool },
    Magnet { advanced: bool },
    Feeding { advanced: bool },
    Compacting { advanced: bool },
    Void { advanced: bool },
    Hopper { advanced: bool },
    Cooking { auto: bool, mode: CookingMode },
    Pump,
    XpPump,
    Compression,
    Crafting,
    Stonecutter,
    Jukebox { advanced: bool },
    Alchemy { advanced: bool },
    Infinity { survival: bool },
    Stack(StackModifier),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CookingMode {
    Smelting,
    Smoking,
    Blasting,
}

pub fn parse_upgrade_kind(item_id: &str) -> Option<UpgradeKind> {
    if let Some(m) = parse_stack_modifier(item_id) {
        return Some(UpgradeKind::Stack(m));
    }
    match strip_mod_prefix(item_id) {
        "pickup_upgrade" => Some(UpgradeKind::Pickup { advanced: false }),
        "advanced_pickup_upgrade" => Some(UpgradeKind::Pickup { advanced: true }),
        "filter_upgrade" => Some(UpgradeKind::Filter { advanced: false }),
        "advanced_filter_upgrade" => Some(UpgradeKind::Filter { advanced: true }),
        "magnet_upgrade" => Some(UpgradeKind::Magnet { advanced: false }),
        "advanced_magnet_upgrade" => Some(UpgradeKind::Magnet { advanced: true }),
        "feeding_upgrade" => Some(UpgradeKind::Feeding { advanced: false }),
        "advanced_feeding_upgrade" => Some(UpgradeKind::Feeding { advanced: true }),
        "compacting_upgrade" => Some(UpgradeKind::Compacting { advanced: false }),
        "advanced_compacting_upgrade" => Some(UpgradeKind::Compacting { advanced: true }),
        "void_upgrade" => Some(UpgradeKind::Void { advanced: false }),
        "advanced_void_upgrade" => Some(UpgradeKind::Void { advanced: true }),
        "hopper_upgrade" => Some(UpgradeKind::Hopper { advanced: false }),
        "advanced_hopper_upgrade" => Some(UpgradeKind::Hopper { advanced: true }),
        "smelting_upgrade" => Some(UpgradeKind::Cooking { auto: false, mode: CookingMode::Smelting }),
        "auto_smelting_upgrade" => Some(UpgradeKind::Cooking { auto: true, mode: CookingMode::Smelting }),
        "smoking_upgrade" => Some(UpgradeKind::Cooking { auto: false, mode: CookingMode::Smoking }),
        "auto_smoking_upgrade" => Some(UpgradeKind::Cooking { auto: true, mode: CookingMode::Smoking }),
        "blasting_upgrade" => Some(UpgradeKind::Cooking { auto: false, mode: CookingMode::Blasting }),
        "auto_blasting_upgrade" => Some(UpgradeKind::Cooking { auto: true, mode: CookingMode::Blasting }),
        "pump_upgrade" => Some(UpgradeKind::Pump),
        "advanced_pump_upgrade" => Some(UpgradeKind::Pump),
        "xp_pump_upgrade" => Some(UpgradeKind::XpPump),
        "compression_upgrade" => Some(UpgradeKind::Compression),
        "crafting_upgrade" => Some(UpgradeKind::Crafting),
        "stonecutter_upgrade" => Some(UpgradeKind::Stonecutter),
        "jukebox_upgrade" => Some(UpgradeKind::Jukebox { advanced: false }),
        "advanced_jukebox_upgrade" => Some(UpgradeKind::Jukebox { advanced: true }),
        "alchemy_upgrade" => Some(UpgradeKind::Alchemy { advanced: false }),
        "advanced_alchemy_upgrade" => Some(UpgradeKind::Alchemy { advanced: true }),
        "infinity_upgrade" => Some(UpgradeKind::Infinity { survival: false }),
        "survival_infinity_upgrade" => Some(UpgradeKind::Infinity { survival: true }),
        _ => None,
    }
}

/// Hopper upgrade parameters (`Config$Server`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HopperConfig {
    pub cooldown_ticks: u32,
    pub items_per_op: u32,
    pub filter_slots: usize,
}

pub fn hopper_config(upgrades: &[String]) -> Option<HopperConfig> {
    let mut best: Option<HopperConfig> = None;
    for id in upgrades {
        let cand = match parse_upgrade_kind(id) {
            Some(UpgradeKind::Hopper { advanced: true }) => HopperConfig {
                cooldown_ticks: ADVANCED_HOPPER_COOLDOWN_TICKS,
                items_per_op: ADVANCED_HOPPER_ITEMS_PER_OP,
                filter_slots: ADVANCED_HOPPER_FILTER_SLOTS,
            },
            Some(UpgradeKind::Hopper { advanced: false }) => HopperConfig {
                cooldown_ticks: HOPPER_COOLDOWN_TICKS,
                items_per_op: HOPPER_ITEMS_PER_OP,
                filter_slots: HOPPER_FILTER_SLOTS,
            },
            _ => continue,
        };
        best = Some(match best {
            None => cand,
            Some(prev) if cand.items_per_op > prev.items_per_op => cand,
            Some(prev) => prev,
        });
    }
    best
}

/// True if the installed upgrade list contains a Void or Advanced Void upgrade.
pub fn has_void_upgrade(upgrades: &[String]) -> bool {
    upgrades
        .iter()
        .any(|id| matches!(parse_upgrade_kind(id), Some(UpgradeKind::Void { .. })))
}

/// True if the installed upgrade list contains an Infinity or Survival Infinity upgrade.
pub fn has_infinity_upgrade(upgrades: &[String]) -> bool {
    upgrades
        .iter()
        .any(|id| matches!(parse_upgrade_kind(id), Some(UpgradeKind::Infinity { .. })))
}

/// Extract all `StackModifier`s from an installed upgrade list.
pub fn stack_modifiers_from(upgrades: &[String]) -> Vec<StackModifier> {
    upgrades
        .iter()
        .filter_map(|id| parse_stack_modifier(id))
        .collect()
}

/// Simple allow/block filter rule matching item IDs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemFilter {
    pub is_allow_list: bool,
    pub items: Vec<String>,
}

impl ItemFilter {
    pub fn permits(&self, item_id: &str) -> bool {
        if self.items.is_empty() {
            return true;
        }
        let matched = self.items.iter().any(|x| x == item_id);
        if self.is_allow_list { matched } else { !matched }
    }
}

/// Check whether an item is disallowed inside a Sophisticated Shulker Box (prevents nesting).
pub fn is_disallowed_in_shulker(item_id: &str) -> bool {
    item_id == "minecraft:shulker_box"
        || (item_id.starts_with("minecraft:") && item_id.ends_with("_shulker_box"))
        || storage_spec(item_id).is_some_and(|s| s.kind.is_shulker())
}

/// A reversible compacting recipe entry (e.g. 9 iron_nugget <-> 1 iron_ingot <-> 1 iron_block).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompactRule {
    pub input: &'static str,
    pub output: &'static str,
    pub ratio: u32,
}

/// Deterministic vanilla compacting table for the Compacting / Compression upgrades.
pub const COMPACT_RULES: &[CompactRule] = &[
    CompactRule { input: "minecraft:iron_nugget", output: "minecraft:iron_ingot", ratio: 9 },
    CompactRule { input: "minecraft:iron_ingot", output: "minecraft:iron_block", ratio: 9 },
    CompactRule { input: "minecraft:gold_nugget", output: "minecraft:gold_ingot", ratio: 9 },
    CompactRule { input: "minecraft:gold_ingot", output: "minecraft:gold_block", ratio: 9 },
    CompactRule { input: "minecraft:copper_ingot", output: "minecraft:copper_block", ratio: 9 },
    CompactRule { input: "minecraft:diamond_block", output: "minecraft:diamond_block", ratio: 9 },
    CompactRule { input: "minecraft:emerald_block", output: "minecraft:emerald_block", ratio: 9 },
    CompactRule { input: "minecraft:coal", output: "minecraft:coal_block", ratio: 9 },
    CompactRule { input: "minecraft:redstone", output: "minecraft:redstone_block", ratio: 9 },
    CompactRule { input: "minecraft:lapis_lazuli", output: "minecraft:lapis_block", ratio: 9 },
    CompactRule { input: "minecraft:netherite_ingot", output: "minecraft:netherite_block", ratio: 9 },
    CompactRule { input: "minecraft:raw_iron", output: "minecraft:raw_iron_block", ratio: 9 },
    CompactRule { input: "minecraft:raw_copper", output: "minecraft:raw_copper_block", ratio: 9 },
    CompactRule { input: "minecraft:raw_gold", output: "minecraft:raw_gold_block", ratio: 9 },
    CompactRule { input: "minecraft:wheat", output: "minecraft:hay_block", ratio: 9 },
    CompactRule { input: "minecraft:slime_ball", output: "minecraft:slime_block", ratio: 9 },
    CompactRule { input: "minecraft:honeycomb", output: "minecraft:honeycomb_block", ratio: 4 },
    CompactRule { input: "minecraft:quartz", output: "minecraft:quartz_block", ratio: 4 },
    CompactRule { input: "minecraft:glowstone_dust", output: "minecraft:glowstone", ratio: 4 },
    CompactRule { input: "minecraft:snowball", output: "minecraft:snow_block", ratio: 4 },
    CompactRule { input: "minecraft:clay_ball", output: "minecraft:clay", ratio: 4 },
];

/// Compact `count` of `item_id` using `COMPACT_RULES`, returning `(compacted_id, crafted, remainder)`.
pub fn try_compact(item_id: &str, count: i64) -> Option<(&'static str, i64, i64)> {
    let rule = COMPACT_RULES.iter().find(|r| r.input == item_id)?;
    let r = rule.ratio as i64;
    if count < r {
        return None;
    }
    Some((rule.output, count / r, count % r))
}

/// Uncompact `count` of `item_id` using `COMPACT_RULES`, returning `(output_id, yielded)`.
pub fn try_uncompact(item_id: &str, count: i64) -> Option<(&'static str, i64)> {
    if count <= 0 {
        return None;
    }
    let rule = COMPACT_RULES.iter().find(|r| r.output == item_id)?;
    Some((rule.input, count.saturating_mul(rule.ratio as i64)))
}

/// A single virtual bulk slot in a Limited Barrel (I–IV).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BulkSlot {
    pub item_id: String,
    pub count: i64,
    pub locked: bool,
}

impl BulkSlot {
    pub fn is_empty(&self) -> bool {
        self.count <= 0 && !self.locked
    }

    pub fn accepts(&self, item_id: &str) -> bool {
        if self.item_id.is_empty() {
            !self.locked
        } else {
            self.item_id == item_id
        }
    }

    pub fn encode(&self) -> String {
        let lock_ch = if self.locked { '1' } else { '0' };
        format!("{}|{}|{}", lock_ch, self.count.max(0), self.item_id)
    }

    pub fn decode(s: &str) -> Self {
        let mut parts = s.splitn(3, '|');
        let locked = parts.next() == Some("1");
        let count = parts.next().and_then(|c| c.parse::<i64>().ok()).unwrap_or(0).max(0);
        let item_id = parts.next().unwrap_or("").to_string();
        if item_id.is_empty() {
            Self::default()
        } else {
            Self { item_id, count, locked }
        }
    }
}

/// Result of attempting to deposit items into a Limited Barrel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DepositOutcome {
    pub accepted: i64,
    pub voided: i64,
    pub remainder: i64,
    pub slot_index: Option<usize>,
}

/// Result of attempting to withdraw items from a Limited Barrel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WithdrawOutcome {
    pub item_id: String,
    pub taken: i64,
}

/// Complete virtual state of a Limited Barrel (1..=4 slots).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitedBarrelState {
    pub slots: Vec<BulkSlot>,
    pub base_multiplier: i64,
    pub void_enabled: bool,
    pub infinity_enabled: bool,
    pub modifiers: Vec<StackModifier>,
}

impl LimitedBarrelState {
    pub fn new(spec: StorageSpec) -> Self {
        let count = spec.kind.limited_slots().unwrap_or(1);
        Self {
            slots: vec![BulkSlot::default(); count],
            base_multiplier: spec.base_stack_multiplier(),
            void_enabled: false,
            infinity_enabled: false,
            modifiers: Vec::new(),
        }
    }

    pub fn slot_capacity(&self, max_stack: i64) -> i64 {
        effective_slot_capacity(max_stack, self.base_multiplier, &self.modifiers)
    }

    /// Deposit `amount` of `item_id` (vanilla max stack `max_stack`).
    /// Prefers existing matching slots before assigning an empty slot.
    pub fn deposit(&mut self, item_id: &str, amount: i64, max_stack: i64) -> DepositOutcome {
        if amount <= 0 || item_id.is_empty() {
            return DepositOutcome { accepted: 0, voided: 0, remainder: amount.max(0), slot_index: None };
        }
        let cap = self.slot_capacity(max_stack);
        // 1. Existing matching slot first.
        let target = self
            .slots
            .iter()
            .position(|s| s.item_id == item_id)
            // 2. Otherwise first unlocked empty slot.
            .or_else(|| self.slots.iter().position(|s| s.item_id.is_empty() && !s.locked));

        let Some(idx) = target else {
            return DepositOutcome { accepted: 0, voided: 0, remainder: amount, slot_index: None };
        };

        let slot = &mut self.slots[idx];
        if slot.item_id.is_empty() {
            slot.item_id = item_id.to_string();
        }
        let room = (cap - slot.count).max(0);
        let fit = amount.min(room);
        slot.count = slot.count.saturating_add(fit);
        let leftover = amount - fit;
        if leftover > 0 && self.void_enabled {
            DepositOutcome { accepted: fit, voided: leftover, remainder: 0, slot_index: Some(idx) }
        } else {
            DepositOutcome { accepted: fit, voided: 0, remainder: leftover, slot_index: Some(idx) }
        }
    }

    /// Withdraw up to `requested` items from `slot_idx`.
    /// When `infinity_enabled` is true, returns `requested` without decrementing count.
    pub fn withdraw(&mut self, slot_idx: usize, requested: i64) -> Option<WithdrawOutcome> {
        let slot = self.slots.get_mut(slot_idx)?;
        if requested <= 0 || slot.item_id.is_empty() || slot.count <= 0 {
            return None;
        }
        if self.infinity_enabled {
            return Some(WithdrawOutcome { item_id: slot.item_id.clone(), taken: requested });
        }
        let take = requested.min(slot.count);
        let item_id = slot.item_id.clone();
        slot.count -= take;
        if slot.count == 0 && !slot.locked {
            slot.item_id.clear();
        }
        Some(WithdrawOutcome { item_id, taken: take })
    }

    /// Toggle lock on all populated slots (or unlock empty locked slots).
    pub fn set_locked(&mut self, locked: bool) {
        for s in &mut self.slots {
            if !s.item_id.is_empty() {
                s.locked = locked;
            } else if !locked {
                s.locked = false;
            }
        }
    }

    /// Average fill percentage `0..=100` across slots (assuming 64-stack items).
    pub fn fill_percent(&self, max_stack: i64) -> u8 {
        if self.slots.is_empty() {
            return 0;
        }
        let cap = self.slot_capacity(max_stack).max(1) as f64;
        let sum: f64 = self.slots.iter().map(|s| (s.count as f64 / cap).clamp(0.0, 1.0)).sum();
        ((sum / self.slots.len() as f64) * 100.0).round() as u8
    }

    /// Redstone comparator output `0..=15`.
    pub fn comparator_signal(&self, max_stack: i64) -> u8 {
        let total: i64 = self.slots.iter().map(|s| s.count).sum();
        if total == 0 || self.slots.is_empty() {
            return 0;
        }
        let cap = self.slot_capacity(max_stack).max(1) as f64;
        let ratio: f64 = self
            .slots
            .iter()
            .map(|s| (s.count as f64 / cap).clamp(0.0, 1.0))
            .sum::<f64>()
            / self.slots.len() as f64;
        comparator_from_ratio(ratio, true)
    }

    pub fn encode(&self) -> String {
        self.slots.iter().map(BulkSlot::encode).collect::<Vec<_>>().join(";")
    }

    pub fn decode_into(&mut self, encoded: &str) {
        if encoded.is_empty() {
            return;
        }
        for (idx, chunk) in encoded.split(';').enumerate() {
            if let Some(slot) = self.slots.get_mut(idx) {
                *slot = BulkSlot::decode(chunk);
            }
        }
    }
}

/// Vanilla comparator formula: `0` when empty, else `1 + floor(ratio * 14)`.
pub fn comparator_from_ratio(ratio: f64, non_empty: bool) -> u8 {
    if !non_empty {
        return 0;
    }
    let clamped = ratio.clamp(0.0, 1.0);
    (1.0 + (clamped * 14.0).floor()).min(15.0) as u8
}

/// Exact modes from `net.p3pp3rf1y.sophisticatedstorage.item.StorageToolItem$Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum StorageToolMode {
    #[default]
    Link,
    Lock,
    CountDisplay,
    LockDisplay,
    TierDisplay,
    UpgradesDisplay,
    FillLevelDisplay,
}

impl StorageToolMode {
    pub const ALL: [StorageToolMode; 7] = [
        StorageToolMode::Link,
        StorageToolMode::Lock,
        StorageToolMode::CountDisplay,
        StorageToolMode::LockDisplay,
        StorageToolMode::TierDisplay,
        StorageToolMode::UpgradesDisplay,
        StorageToolMode::FillLevelDisplay,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            StorageToolMode::Link => "link",
            StorageToolMode::Lock => "lock",
            StorageToolMode::CountDisplay => "count_display",
            StorageToolMode::LockDisplay => "lock_display",
            StorageToolMode::TierDisplay => "tier_display",
            StorageToolMode::UpgradesDisplay => "upgrades_display",
            StorageToolMode::FillLevelDisplay => "fill_level_display",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            StorageToolMode::Link => "Linking/Unlinking Controller",
            StorageToolMode::Lock => "Locking/Unlocking",
            StorageToolMode::CountDisplay => "Showing/Hiding Count(s)",
            StorageToolMode::LockDisplay => "Showing/Hiding Lock(s)",
            StorageToolMode::TierDisplay => "Showing/Hiding Tier(s) or Overlay",
            StorageToolMode::UpgradesDisplay => "Showing/Hiding Upgrades",
            StorageToolMode::FillLevelDisplay => "Showing/Hiding Fill Levels",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "link" | "linking" => Some(StorageToolMode::Link),
            "lock" | "locking" => Some(StorageToolMode::Lock),
            "count_display" | "count" => Some(StorageToolMode::CountDisplay),
            "lock_display" => Some(StorageToolMode::LockDisplay),
            "tier_display" | "tier" => Some(StorageToolMode::TierDisplay),
            "upgrades_display" | "upgrades" => Some(StorageToolMode::UpgradesDisplay),
            "fill_level_display" | "fill" | "fill_level" => Some(StorageToolMode::FillLevelDisplay),
            _ => None,
        }
    }

    pub fn cycle(self, forward: bool) -> Self {
        let idx = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        let len = Self::ALL.len();
        let next = if forward { (idx + 1) % len } else { (idx + len - 1) % len };
        Self::ALL[next]
    }
}

/// Persistent lock & display visibility flags stored on each Sophisticated Storage block entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayFlags {
    pub locked: bool,
    pub show_count: bool,
    pub show_lock: bool,
    pub show_tier: bool,
    pub show_upgrades: bool,
    pub show_fill_level: bool,
}

impl Default for DisplayFlags {
    fn default() -> Self {
        Self {
            locked: false,
            show_count: true,
            show_lock: true,
            show_tier: true,
            show_upgrades: false,
            show_fill_level: false,
        }
    }
}

impl DisplayFlags {
    pub fn apply_tool_mode(&mut self, mode: StorageToolMode) -> Option<(&'static str, bool)> {
        match mode {
            StorageToolMode::Link => None,
            StorageToolMode::Lock => {
                self.locked = !self.locked;
                Some(("locked", self.locked))
            }
            StorageToolMode::CountDisplay => {
                self.show_count = !self.show_count;
                Some(("show_count", self.show_count))
            }
            StorageToolMode::LockDisplay => {
                self.show_lock = !self.show_lock;
                Some(("show_lock", self.show_lock))
            }
            StorageToolMode::TierDisplay => {
                self.show_tier = !self.show_tier;
                Some(("show_tier", self.show_tier))
            }
            StorageToolMode::UpgradesDisplay => {
                self.show_upgrades = !self.show_upgrades;
                Some(("show_upgrades", self.show_upgrades))
            }
            StorageToolMode::FillLevelDisplay => {
                self.show_fill_level = !self.show_fill_level;
                Some(("show_fill_level", self.show_fill_level))
            }
        }
    }

    pub fn pack_bits(self) -> u8 {
        (u8::from(self.locked))
            | (u8::from(self.show_count) << 1)
            | (u8::from(self.show_lock) << 2)
            | (u8::from(self.show_tier) << 3)
            | (u8::from(self.show_upgrades) << 4)
            | (u8::from(self.show_fill_level) << 5)
    }

    pub fn unpack_bits(bits: u8) -> Self {
        Self {
            locked: bits & 1 != 0,
            show_count: bits & (1 << 1) != 0,
            show_lock: bits & (1 << 2) != 0,
            show_tier: bits & (1 << 3) != 0,
            show_upgrades: bits & (1 << 4) != 0,
            show_fill_level: bits & (1 << 5) != 0,
        }
    }
}

/// Packing tape remaining-uses calculation.
pub fn packing_tape_max_uses(item_id: &str) -> Option<u32> {
    match strip_mod_prefix(item_id) {
        "packing_tape" => Some(PACKING_TAPE_DURABILITY),
        "super_packing_tape" => Some(SUPER_PACKING_TAPE_DURABILITY),
        _ => None,
    }
}

/// Consume 1 use of packing tape. Returns `Some(new_damage)` if tape remains, `None` if exhausted.
pub fn use_packing_tape(current_damage: u32, max_uses: u32) -> Option<u32> {
    let next = current_damage.saturating_add(1);
    if next >= max_uses { None } else { Some(next) }
}

/// 3D integer position used in controller BFS graph rules.
pub type Pos = [i32; 3];

/// Six cardinal neighbors of `pos`.
pub fn cardinal_neighbors(pos: Pos) -> [Pos; 6] {
    [
        [pos[0] + 1, pos[1], pos[2]],
        [pos[0] - 1, pos[1], pos[2]],
        [pos[0], pos[1] + 1, pos[2]],
        [pos[0], pos[1] - 1, pos[2]],
        [pos[0], pos[1], pos[2] + 1],
        [pos[0], pos[1], pos[2] - 1],
    ]
}

/// True if `p` is within Chebyshev range `<= range` of `origin`.
pub fn in_controller_range(origin: Pos, p: Pos, range: i32) -> bool {
    let r = range.clamp(CONTROLLER_RANGE_MIN, CONTROLLER_RANGE_MAX);
    (origin[0] - p[0]).abs() <= r
        && (origin[1] - p[1]).abs() <= r
        && (origin[2] - p[2]).abs() <= r
}

/// Node category seen by the Controller BFS scanner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkNodeKind {
    Controller,
    Connector,
    Storage,
    Link,
    Io,
}

/// Result of scanning a Storage Controller network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkScan {
    pub storages: Vec<Pos>,
    pub connectors: Vec<Pos>,
    pub links: Vec<Pos>,
    pub io_blocks: Vec<Pos>,
}

/// Deterministic BFS from `origin` across adjacent connectors, storages, IO blocks, and links,
/// plus any explicitly registered `manual_links` inside `range`.
pub fn scan_controller_network(
    origin: Pos,
    range: i32,
    manual_links: &[Pos],
    mut classify: impl FnMut(Pos) -> Option<NetworkNodeKind>,
) -> NetworkScan {
    let mut visited: BTreeSet<Pos> = BTreeSet::new();
    let mut queue: VecDeque<Pos> = VecDeque::new();
    let mut scan = NetworkScan::default();

    visited.insert(origin);
    queue.push_back(origin);
    for &link in manual_links {
        if in_controller_range(origin, link, range) && visited.insert(link) {
            queue.push_back(link);
            if let Some(k) = classify(link) {
                match k {
                    NetworkNodeKind::Storage => scan.storages.push(link),
                    NetworkNodeKind::Connector => scan.connectors.push(link),
                    NetworkNodeKind::Link => scan.links.push(link),
                    NetworkNodeKind::Io => scan.io_blocks.push(link),
                    NetworkNodeKind::Controller => {}
                }
            }
        }
    }

    while let Some(cur) = queue.pop_front() {
        for next in cardinal_neighbors(cur) {
            if !in_controller_range(origin, next, range) || !visited.insert(next) {
                continue;
            }
            let Some(kind) = classify(next) else {
                continue;
            };
            match kind {
                NetworkNodeKind::Storage => {
                    scan.storages.push(next);
                    queue.push_back(next);
                }
                NetworkNodeKind::Connector => {
                    scan.connectors.push(next);
                    queue.push_back(next);
                }
                NetworkNodeKind::Link => {
                    scan.links.push(next);
                    queue.push_back(next);
                }
                NetworkNodeKind::Io => {
                    scan.io_blocks.push(next);
                    queue.push_back(next);
                }
                NetworkNodeKind::Controller => {}
            }
        }
    }

    scan.storages.sort();
    scan.connectors.sort();
    scan.links.sort();
    scan.io_blocks.sort();
    scan
}

/// Priority score for controller deposit routing (lower = higher priority):
/// 0 = existing matching locked slot, 1 = existing matching unlocked slot, 2 = empty unlocked slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DepositPriority {
    LockedMatch = 0,
    UnlockedMatch = 1,
    EmptyUnlocked = 2,
}

/// Summary of items held across a network.
pub fn summarize_counts(entries: &[(String, i64)]) -> BTreeMap<String, i64> {
    let mut map = BTreeMap::new();
    for (id, count) in entries {
        if *count > 0 {
            *map.entry(id.clone()).or_insert(0) += *count;
        }
    }
    map
}

/// Pure paging layout helper for containers > 54 slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoragePage {
    pub page: usize,
    pub total_pages: usize,
    pub start_slot: usize,
    pub end_slot: usize,
}

pub fn storage_page(total_slots: usize, requested_page: usize) -> StoragePage {
    if total_slots <= 54 {
        return StoragePage {
            page: 0,
            total_pages: 1,
            start_slot: 0,
            end_slot: total_slots,
        };
    }
    let total_pages = total_slots.div_ceil(PAGE_DATA_SLOTS);
    let page = requested_page.min(total_pages - 1);
    let start_slot = page * PAGE_DATA_SLOTS;
    let end_slot = (start_slot + PAGE_DATA_SLOTS).min(total_slots);
    StoragePage {
        page,
        total_pages,
        start_slot,
        end_slot,
    }
}

/// Encode a `Pos` as `"x,y,z"` for NBT storage.
pub fn encode_pos(p: Pos) -> String {
    format!("{},{},{}", p[0], p[1], p[2])
}

/// Decode `"x,y,z"` back to `Pos`.
pub fn decode_pos(s: &str) -> Option<Pos> {
    let mut it = s.split(',');
    let x = it.next()?.trim().parse().ok()?;
    let y = it.next()?.trim().parse().ok()?;
    let z = it.next()?.trim().parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some([x, y, z])
}

/// Encode a list of upgrade item IDs as a comma-separated string.
pub fn encode_upgrades(upgrades: &[String]) -> String {
    upgrades.join(",")
}

/// Decode a comma-separated list of upgrade item IDs.
pub fn decode_upgrades(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// All 59 Sophisticated Storage block IDs (matching jar `blockstates/` and `loot_table/blocks/`).
pub const ALL_BLOCKS: [&str; 59] = [
    // 6 barrels
    "sophisticatedstorage:barrel",
    "sophisticatedstorage:copper_barrel",
    "sophisticatedstorage:iron_barrel",
    "sophisticatedstorage:gold_barrel",
    "sophisticatedstorage:diamond_barrel",
    "sophisticatedstorage:netherite_barrel",
    // 6 chests
    "sophisticatedstorage:chest",
    "sophisticatedstorage:copper_chest",
    "sophisticatedstorage:iron_chest",
    "sophisticatedstorage:gold_chest",
    "sophisticatedstorage:diamond_chest",
    "sophisticatedstorage:netherite_chest",
    // 6 shulker boxes
    "sophisticatedstorage:shulker_box",
    "sophisticatedstorage:copper_shulker_box",
    "sophisticatedstorage:iron_shulker_box",
    "sophisticatedstorage:gold_shulker_box",
    "sophisticatedstorage:diamond_shulker_box",
    "sophisticatedstorage:netherite_shulker_box",
    // 24 limited barrels
    "sophisticatedstorage:limited_barrel_1",
    "sophisticatedstorage:limited_barrel_2",
    "sophisticatedstorage:limited_barrel_3",
    "sophisticatedstorage:limited_barrel_4",
    "sophisticatedstorage:limited_copper_barrel_1",
    "sophisticatedstorage:limited_copper_barrel_2",
    "sophisticatedstorage:limited_copper_barrel_3",
    "sophisticatedstorage:limited_copper_barrel_4",
    "sophisticatedstorage:limited_iron_barrel_1",
    "sophisticatedstorage:limited_iron_barrel_2",
    "sophisticatedstorage:limited_iron_barrel_3",
    "sophisticatedstorage:limited_iron_barrel_4",
    "sophisticatedstorage:limited_gold_barrel_1",
    "sophisticatedstorage:limited_gold_barrel_2",
    "sophisticatedstorage:limited_gold_barrel_3",
    "sophisticatedstorage:limited_gold_barrel_4",
    "sophisticatedstorage:limited_diamond_barrel_1",
    "sophisticatedstorage:limited_diamond_barrel_2",
    "sophisticatedstorage:limited_diamond_barrel_3",
    "sophisticatedstorage:limited_diamond_barrel_4",
    "sophisticatedstorage:limited_netherite_barrel_1",
    "sophisticatedstorage:limited_netherite_barrel_2",
    "sophisticatedstorage:limited_netherite_barrel_3",
    "sophisticatedstorage:limited_netherite_barrel_4",
    // 11 storage connectors
    "sophisticatedstorage:acacia_storage_connector",
    "sophisticatedstorage:bamboo_storage_connector",
    "sophisticatedstorage:birch_storage_connector",
    "sophisticatedstorage:cherry_storage_connector",
    "sophisticatedstorage:crimson_storage_connector",
    "sophisticatedstorage:dark_oak_storage_connector",
    "sophisticatedstorage:jungle_storage_connector",
    "sophisticatedstorage:mangrove_storage_connector",
    "sophisticatedstorage:oak_storage_connector",
    "sophisticatedstorage:spruce_storage_connector",
    "sophisticatedstorage:warped_storage_connector",
    // 6 utility/network blocks
    "sophisticatedstorage:controller",
    "sophisticatedstorage:decoration_table",
    "sophisticatedstorage:storage_input",
    "sophisticatedstorage:storage_io",
    "sophisticatedstorage:storage_link",
    "sophisticatedstorage:storage_output",
];
