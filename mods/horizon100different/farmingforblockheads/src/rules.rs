//! Pure domain rules for Farming for Blockheads (zero Horizon types; unit-tested in tests/logic).
//!
//! All constants, state transitions, and market definitions match the upstream NeoForge
//! 1.21.1-21.1.14 implementation (`FarmingForBlockheadsConfigData`, `FertilizerItem`,
//! `FarmlandHandler`, `ModLootModifiers`, `ChickenNestBlockEntity`, `FeedingTroughBlockEntity`,
//! `MarketBlock`, and the vanilla/FFB market presets & listings).

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "farmingforblockheads";

// --- Block IDs ---
pub const BLOCK_MARKET: &str = "farmingforblockheads:market";
pub const BLOCK_CHICKEN_NEST: &str = "farmingforblockheads:chicken_nest";
pub const BLOCK_FEEDING_TROUGH: &str = "farmingforblockheads:feeding_trough";
pub const BLOCK_FARMLAND_RICH: &str = "farmingforblockheads:fertilized_farmland_rich";
pub const BLOCK_FARMLAND_HEALTHY: &str = "farmingforblockheads:fertilized_farmland_healthy";
pub const BLOCK_FARMLAND_STABLE: &str = "farmingforblockheads:fertilized_farmland_stable";
pub const BLOCK_FARMLAND_RICH_STABLE: &str = "farmingforblockheads:fertilized_farmland_rich_stable";
pub const BLOCK_FARMLAND_HEALTHY_STABLE: &str =
    "farmingforblockheads:fertilized_farmland_healthy_stable";

// --- Item IDs ---
pub const ITEM_RED_FERTILIZER: &str = "farmingforblockheads:red_fertilizer";
pub const ITEM_GREEN_FERTILIZER: &str = "farmingforblockheads:green_fertilizer";
pub const ITEM_YELLOW_FERTILIZER: &str = "farmingforblockheads:yellow_fertilizer";

// --- Vanilla IDs ---
pub const BLOCK_VANILLA_FARMLAND: &str = "minecraft:farmland";
pub const ITEM_EMERALD: &str = "minecraft:emerald";
pub const ITEM_DIAMOND: &str = "minecraft:diamond";

// --- Default Config Constants (FarmingForBlockheadsConfigData) ---
pub const DEFAULT_FEEDING_TROUGH_RANGE: i32 = 8;
pub const DEFAULT_FEEDING_TROUGH_MAX_ANIMALS: usize = 24;
pub const DEFAULT_CHICKEN_NEST_RANGE: i32 = 8;
pub const DEFAULT_FERTILIZER_BONUS_CROP_CHANCE: f64 = 1.0;
pub const DEFAULT_FERTILIZER_BONUS_GROWTH_CHANCE: f64 = 1.0;
pub const DEFAULT_FERTILIZER_REGRESSION_CHANCE: f64 = 0.0;

// --- Block Entity Tick Intervals ---
pub const CHICKEN_NEST_TICK_INTERVAL: i32 = 20;
pub const FEEDING_TROUGH_TICK_INTERVAL: i32 = 100;
pub const MAX_SLOT_STACK: u32 = 64;

/// Default merchant names from `FarmingForBlockheadsConfig.DEFAULT_MERCHANT_NAMES`.
pub const DEFAULT_MERCHANT_NAMES: [&str; 3] = [
    "Swap-O-Matic",
    "Emerald Muncher",
    "Weathered Salesperson",
];

/// Validate a Horizon identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Deterministic merchant name picker.
pub fn pick_merchant_name(seed: u64) -> &'static str {
    DEFAULT_MERCHANT_NAMES[(seed as usize) % DEFAULT_MERCHANT_NAMES.len()]
}

/// Spawn animation kind matching `MerchantEntity.SpawnAnimationType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MerchantSpawnKind {
    Falling,
    Digging,
    Magic,
}

/// Choose merchant spawn animation from environment flags (matches `MarketBlock.setPlacedBy`).
pub fn choose_merchant_spawn_kind(can_see_sky: bool, ground_below_is_solid: bool) -> MerchantSpawnKind {
    if can_see_sky {
        MerchantSpawnKind::Falling
    } else if ground_below_is_solid {
        MerchantSpawnKind::Digging
    } else {
        MerchantSpawnKind::Magic
    }
}

/// Offset behind the market block where the merchant stands.
pub fn facing_back_offset(facing: &str) -> [i32; 3] {
    match facing {
        "north" => [0, 0, 1],
        "south" => [0, 0, -1],
        "west" => [1, 0, 0],
        "east" => [-1, 0, 0],
        _ => [0, 0, 1],
    }
}

/// Map a player's yaw angle in degrees to a horizontal cardinal facing direction.
pub fn yaw_to_facing(yaw_deg: f32) -> &'static str {
    let wrapped = yaw_deg.rem_euclid(360.0);
    if !(45.0..315.0).contains(&wrapped) {
        "south"
    } else if wrapped < 135.0 {
        "west"
    } else if wrapped < 225.0 {
        "north"
    } else {
        "east"
    }
}

/// Whether `block_id` is water (for stable farmland hydration checks).
pub fn is_water_block_id(block_id: &str) -> bool {
    block_id == "minecraft:water"
}

// =============================================================================
// Fertilizer & Farmland Trait Lattice
// =============================================================================

/// Fertilizer trait enum matching `FertilizerItem.FertilizerType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FertilizerType {
    /// Red fertilizer: bonus crop growth stage on `CropGrowPost`.
    Healthy,
    /// Green fertilizer: bonus non-seed drop on mature crop harvest.
    Rich,
    /// Yellow fertilizer: immune to trampling and drying back into dirt.
    Stable,
}

impl FertilizerType {
    pub fn from_item_id(item_id: &str) -> Option<Self> {
        match item_id {
            ITEM_RED_FERTILIZER => Some(Self::Healthy),
            ITEM_GREEN_FERTILIZER => Some(Self::Rich),
            ITEM_YELLOW_FERTILIZER => Some(Self::Stable),
            _ => None,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Healthy => "Healthy (Red)",
            Self::Rich => "Rich (Green)",
            Self::Stable => "Stable (Yellow)",
        }
    }
}

/// Farmland trait bitset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FarmlandTraits {
    pub healthy: bool,
    pub rich: bool,
    pub stable: bool,
}

impl FarmlandTraits {
    /// Decode traits from a farmland block id (`None` if not vanilla or fertilized farmland).
    pub fn from_block_id(block_id: &str) -> Option<Self> {
        match block_id {
            BLOCK_VANILLA_FARMLAND => Some(Self::default()),
            BLOCK_FARMLAND_HEALTHY => Some(Self { healthy: true, ..Self::default() }),
            BLOCK_FARMLAND_RICH => Some(Self { rich: true, ..Self::default() }),
            BLOCK_FARMLAND_STABLE => Some(Self { stable: true, ..Self::default() }),
            BLOCK_FARMLAND_HEALTHY_STABLE => Some(Self { healthy: true, stable: true, rich: false }),
            BLOCK_FARMLAND_RICH_STABLE => Some(Self { rich: true, stable: true, healthy: false }),
            _ => None,
        }
    }

    /// Map a trait combination to its target block id.
    ///
    /// Exact upstream rule: `HEALTHY` and `RICH` cannot coexist (returns `None`).
    pub fn to_block_id(self) -> Option<&'static str> {
        match (self.stable, self.rich, self.healthy) {
            (true, false, false) => Some(BLOCK_FARMLAND_STABLE),
            (false, true, false) => Some(BLOCK_FARMLAND_RICH),
            (false, false, true) => Some(BLOCK_FARMLAND_HEALTHY),
            (true, true, false) => Some(BLOCK_FARMLAND_RICH_STABLE),
            (true, false, true) => Some(BLOCK_FARMLAND_HEALTHY_STABLE),
            _ => None,
        }
    }

    /// Apply a fertilizer to this trait set, returning the resulting block id if it changed.
    pub fn apply(mut self, fertilizer: FertilizerType) -> Option<&'static str> {
        match fertilizer {
            FertilizerType::Healthy => self.healthy = true,
            FertilizerType::Rich => self.rich = true,
            FertilizerType::Stable => self.stable = true,
        }
        self.to_block_id()
    }
}

/// Apply `fertilizer` to `block_id`. Returns `Some(new_block_id)` only if valid and changed.
pub fn apply_fertilizer(block_id: &str, fertilizer: FertilizerType) -> Option<&'static str> {
    let traits = FarmlandTraits::from_block_id(block_id)?;
    let target = traits.apply(fertilizer)?;
    if target == block_id {
        None
    } else {
        Some(target)
    }
}

pub fn is_fertilized_farmland(block_id: &str) -> bool {
    matches!(
        block_id,
        BLOCK_FARMLAND_RICH
            | BLOCK_FARMLAND_HEALTHY
            | BLOCK_FARMLAND_STABLE
            | BLOCK_FARMLAND_RICH_STABLE
            | BLOCK_FARMLAND_HEALTHY_STABLE
    )
}

pub fn is_healthy_farmland(block_id: &str) -> bool {
    matches!(block_id, BLOCK_FARMLAND_HEALTHY | BLOCK_FARMLAND_HEALTHY_STABLE)
}

pub fn is_rich_farmland(block_id: &str) -> bool {
    matches!(block_id, BLOCK_FARMLAND_RICH | BLOCK_FARMLAND_RICH_STABLE)
}

pub fn is_stable_farmland(block_id: &str) -> bool {
    matches!(
        block_id,
        BLOCK_FARMLAND_STABLE | BLOCK_FARMLAND_RICH_STABLE | BLOCK_FARMLAND_HEALTHY_STABLE
    )
}

/// Exact upstream rule from `ModLootModifiers.isProbablySeed`.
pub fn is_probably_seed(item_id: &str) -> bool {
    let path = item_id.split(':').nth(1).unwrap_or(item_id);
    path.contains("seed")
}

/// Return index of the first non-seed drop to duplicate on `rich_farmland`.
pub fn select_rich_bonus_drop(drop_item_ids: &[&str]) -> Option<usize> {
    drop_item_ids.iter().position(|id| !is_probably_seed(id))
}

/// Roll a probability in `[0.0, 1.0]` with upstream semantics (`roll <= chance`, 0 never triggers).
pub fn should_trigger_chance(roll_unit: f64, chance: f64) -> bool {
    if chance <= 0.0 {
        return false;
    }
    if chance >= 1.0 {
        return true;
    }
    roll_unit <= chance
}

/// Compute the moisture value (0..=7) to keep when upgrading/regressing farmland.
pub fn clamp_moisture(m: i32) -> i32 {
    m.clamp(0, 7)
}

/// Advance a crop age property string (`"0"`..`"7"`) by one step if below max age.
pub fn next_crop_age(current_age: i32, max_age: i32) -> Option<i32> {
    if current_age < max_age {
        Some(current_age + 1)
    } else {
        None
    }
}

/// Return the default max age for vanilla farmland crops (matches MC 26.4.1 `CropBlock.getMaxAge`).
pub fn vanilla_crop_max_age(block_id: &str) -> Option<i32> {
    match block_id {
        "minecraft:wheat" | "minecraft:carrots" | "minecraft:potatoes" | "minecraft:pumpkin_stem"
        | "minecraft:melon_stem" => Some(7),
        "minecraft:beetroots" | "minecraft:nether_wart" => Some(3),
        "minecraft:torchflower_crop" => Some(2),
        "minecraft:pitcher_crop" => Some(4),
        _ => None,
    }
}

// =============================================================================
// Chicken Nest & Feeding Trough Pure Slot / Range Logic
// =============================================================================

/// Whether an item ID counts as a collectible egg for the Chicken Nest.
pub fn is_egg_item(item_id: &str) -> bool {
    matches!(
        item_id,
        "minecraft:egg" | "minecraft:brown_egg" | "minecraft:blue_egg" | "minecraft:turtle_egg"
    ) || item_id.ends_with("_egg")
}

/// Single-slot container buffer used by both `ChickenNest` and `FeedingTrough`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SingleSlotBuffer {
    pub item_id: Option<String>,
    pub count: u32,
}

impl SingleSlotBuffer {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.item_id.is_none() || self.count == 0
    }

    /// Insert up to `amount` of `item_id` (stack cap 64). Returns how many were accepted.
    pub fn insert(&mut self, item_id: &str, amount: u32) -> u32 {
        if amount == 0 {
            return 0;
        }
        match &self.item_id {
            None => {
                let take = amount.min(MAX_SLOT_STACK);
                self.item_id = Some(item_id.to_string());
                self.count = take;
                take
            }
            Some(existing) if existing == item_id && self.count < MAX_SLOT_STACK => {
                let take = amount.min(MAX_SLOT_STACK - self.count);
                self.count += take;
                take
            }
            _ => 0,
        }
    }

    /// Extract up to `amount` items. Returns `(item_id, extracted_count)`.
    pub fn extract(&mut self, amount: u32) -> Option<(String, u32)> {
        if self.is_empty() || amount == 0 {
            return None;
        }
        let take = amount.min(self.count);
        let id = self.item_id.clone()?;
        self.count -= take;
        if self.count == 0 {
            self.item_id = None;
        }
        Some((id, take))
    }
}

/// Compute AABB `[min, max]` centered on `pos` with symmetric radius `range` (matches upstream).
pub fn block_aabb(pos: [i32; 3], range: i32) -> ([f64; 3], [f64; 3]) {
    let r = f64::from(range);
    let min = [f64::from(pos[0]) - r, f64::from(pos[1]) - r, f64::from(pos[2]) - r];
    let max = [f64::from(pos[0]) + r, f64::from(pos[1]) + r, f64::from(pos[2]) + r];
    (min, max)
}

/// Return vanilla breeding foods for an animal entity ID.
pub fn animal_breeding_foods(entity_id: &str) -> &'static [&'static str] {
    match entity_id {
        "minecraft:cow" | "minecraft:mooshroom" | "minecraft:sheep" | "minecraft:goat" => {
            &["minecraft:wheat"]
        }
        "minecraft:pig" => &[
            "minecraft:carrot",
            "minecraft:potato",
            "minecraft:beetroot",
        ],
        "minecraft:chicken" => &[
            "minecraft:wheat_seeds",
            "minecraft:melon_seeds",
            "minecraft:pumpkin_seeds",
            "minecraft:beetroot_seeds",
            "minecraft:torchflower_seeds",
            "minecraft:pitcher_pod",
        ],
        "minecraft:rabbit" => &[
            "minecraft:carrot",
            "minecraft:golden_carrot",
            "minecraft:dandelion",
        ],
        "minecraft:horse" | "minecraft:donkey" => &[
            "minecraft:golden_apple",
            "minecraft:enchanted_golden_apple",
            "minecraft:golden_carrot",
        ],
        "minecraft:llama" | "minecraft:trader_llama" => &["minecraft:hay_block"],
        "minecraft:turtle" => &["minecraft:seagrass"],
        "minecraft:fox" => &["minecraft:sweet_berries", "minecraft:glow_berries"],
        "minecraft:panda" => &["minecraft:bamboo"],
        "minecraft:camel" => &["minecraft:cactus"],
        "minecraft:sniffer" => &["minecraft:torchflower_seeds"],
        "minecraft:armadillo" => &["minecraft:spider_eye"],
        "minecraft:frog" => &["minecraft:slime_ball"],
        "minecraft:bee" => &[
            "minecraft:dandelion",
            "minecraft:poppy",
            "minecraft:blue_orchid",
            "minecraft:allium",
            "minecraft:azure_bluet",
            "minecraft:red_tulip",
            "minecraft:orange_tulip",
            "minecraft:white_tulip",
            "minecraft:pink_tulip",
            "minecraft:oxeye_daisy",
            "minecraft:cornflower",
            "minecraft:lily_of_the_valley",
            "minecraft:wither_rose",
            "minecraft:torchflower",
            "minecraft:pitcher_plant",
            "minecraft:pink_petals",
            "minecraft:flowering_azalea",
            "minecraft:sunflower",
            "minecraft:lilac",
            "minecraft:rose_bush",
            "minecraft:peony",
        ],
        "minecraft:hoglin" => &["minecraft:crimson_fungus"],
        "minecraft:strider" => &["minecraft:warped_fungus"],
        "minecraft:wolf" => &[
            "minecraft:beef",
            "minecraft:cooked_beef",
            "minecraft:porkchop",
            "minecraft:cooked_porkchop",
            "minecraft:chicken",
            "minecraft:cooked_chicken",
            "minecraft:mutton",
            "minecraft:cooked_mutton",
            "minecraft:rabbit",
            "minecraft:cooked_rabbit",
            "minecraft:rotten_flesh",
        ],
        "minecraft:cat" | "minecraft:ocelot" => &["minecraft:cod", "minecraft:salmon"],
        "minecraft:axolotl" => &["minecraft:tropical_fish_bucket"],
        _ => &[],
    }
}

/// Whether `item_id` can breed `entity_id`.
pub fn is_food_for_animal(entity_id: &str, item_id: &str) -> bool {
    animal_breeding_foods(entity_id).contains(&item_id)
}

/// All supported breeding animal entity IDs.
pub const BREEDING_ANIMALS: &[&str] = &[
    "minecraft:cow",
    "minecraft:mooshroom",
    "minecraft:sheep",
    "minecraft:goat",
    "minecraft:pig",
    "minecraft:chicken",
    "minecraft:rabbit",
    "minecraft:horse",
    "minecraft:donkey",
    "minecraft:llama",
    "minecraft:trader_llama",
    "minecraft:turtle",
    "minecraft:fox",
    "minecraft:panda",
    "minecraft:camel",
    "minecraft:sniffer",
    "minecraft:armadillo",
    "minecraft:frog",
    "minecraft:bee",
    "minecraft:hoglin",
    "minecraft:strider",
    "minecraft:wolf",
    "minecraft:cat",
    "minecraft:ocelot",
    "minecraft:axolotl",
];

/// Whether `item_id` is accepted as breeding food for any known animal.
pub fn is_any_breeding_food(item_id: &str) -> bool {
    BREEDING_ANIMALS
        .iter()
        .any(|entity| animal_breeding_foods(entity).contains(&item_id))
}

/// Check if a species group can trigger a breeding pair (exact upstream rules).
pub fn can_breed_pair(
    species_count: usize,
    max_animals: usize,
    breedable_adults: usize,
    food_count: u32,
) -> bool {
    food_count >= 2 && species_count < max_animals && breedable_adults >= 2
}

// =============================================================================
// Market Catalog (Categories, Presets, Listings, Purchasing)
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MarketCategory {
    Seeds,
    Saplings,
    Flowers,
    Other,
}

impl MarketCategory {
    pub fn id(self) -> &'static str {
        match self {
            Self::Seeds => "farmingforblockheads:seeds",
            Self::Saplings => "farmingforblockheads:saplings",
            Self::Flowers => "farmingforblockheads:flowers",
            Self::Other => "farmingforblockheads:other",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Seeds => "seeds",
            Self::Saplings => "saplings",
            Self::Flowers => "flowers",
            Self::Other => "other",
        }
    }

    pub fn sort_index(self) -> i32 {
        match self {
            Self::Seeds => 10,
            Self::Saplings => 20,
            Self::Flowers => 30,
            Self::Other => 40,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "seeds" | "farmingforblockheads:seeds" => Some(Self::Seeds),
            "saplings" | "farmingforblockheads:saplings" => Some(Self::Saplings),
            "flowers" | "farmingforblockheads:flowers" => Some(Self::Flowers),
            "other" | "farmingforblockheads:other" => Some(Self::Other),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarketPreset {
    pub id: &'static str,
    pub payment_item: &'static str,
    pub payment_count: u32,
    pub enabled_by_default: bool,
}

pub const MARKET_PRESETS: &[MarketPreset] = &[
    MarketPreset { id: "minecraft:seeds", payment_item: ITEM_EMERALD, payment_count: 1, enabled_by_default: true },
    MarketPreset { id: "minecraft:saplings", payment_item: ITEM_EMERALD, payment_count: 1, enabled_by_default: true },
    MarketPreset { id: "minecraft:bone_meal", payment_item: ITEM_EMERALD, payment_count: 1, enabled_by_default: true },
    MarketPreset { id: "minecraft:seed_crops", payment_item: ITEM_DIAMOND, payment_count: 1, enabled_by_default: false },
    MarketPreset { id: "minecraft:crops", payment_item: ITEM_DIAMOND, payment_count: 1, enabled_by_default: false },
    MarketPreset { id: "minecraft:exotic_saplings", payment_item: ITEM_EMERALD, payment_count: 4, enabled_by_default: false },
    MarketPreset { id: "minecraft:flowers", payment_item: ITEM_EMERALD, payment_count: 1, enabled_by_default: false },
    MarketPreset { id: "minecraft:mushrooms", payment_item: ITEM_EMERALD, payment_count: 1, enabled_by_default: false },
    MarketPreset { id: "minecraft:soil", payment_item: ITEM_EMERALD, payment_count: 1, enabled_by_default: false },
    MarketPreset { id: "minecraft:animal_eggs", payment_item: ITEM_DIAMOND, payment_count: 1, enabled_by_default: false },
    MarketPreset { id: "farmingforblockheads:fertilizer", payment_item: ITEM_EMERALD, payment_count: 1, enabled_by_default: false },
];

pub fn find_preset(id: &str) -> Option<&'static MarketPreset> {
    MARKET_PRESETS.iter().find(|p| p.id == id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarketListing {
    pub item: &'static str,
    pub count: u32,
    pub category: MarketCategory,
    pub preset_id: &'static str,
}

impl MarketListing {
    pub fn preset(&self) -> &'static MarketPreset {
        find_preset(self.preset_id).expect("every listing references a valid preset")
    }

    pub fn enabled_by_default(&self) -> bool {
        self.preset().enabled_by_default
    }

    pub fn payment_item(&self) -> &'static str {
        self.preset().payment_item
    }

    pub fn payment_count(&self) -> u32 {
        self.preset().payment_count
    }

    pub fn short_name(&self) -> &'static str {
        self.item.split(':').nth(1).unwrap_or(self.item)
    }
}

/// Complete clean-room vanilla + Farming for Blockheads market catalog (68 listings).
pub const MARKET_LISTINGS: &[MarketListing] = &[
    // --- Default enabled: Seeds (3) ---
    MarketListing { item: "minecraft:wheat_seeds", count: 1, category: MarketCategory::Seeds, preset_id: "minecraft:seeds" },
    MarketListing { item: "minecraft:beetroot_seeds", count: 1, category: MarketCategory::Seeds, preset_id: "minecraft:seeds" },
    MarketListing { item: "minecraft:melon_seeds", count: 1, category: MarketCategory::Seeds, preset_id: "minecraft:seeds" },
    MarketListing { item: "minecraft:pumpkin_seeds", count: 1, category: MarketCategory::Seeds, preset_id: "minecraft:seeds" },
    // --- Default enabled: Saplings (7) ---
    MarketListing { item: "minecraft:oak_sapling", count: 1, category: MarketCategory::Saplings, preset_id: "minecraft:saplings" },
    MarketListing { item: "minecraft:spruce_sapling", count: 1, category: MarketCategory::Saplings, preset_id: "minecraft:saplings" },
    MarketListing { item: "minecraft:birch_sapling", count: 1, category: MarketCategory::Saplings, preset_id: "minecraft:saplings" },
    MarketListing { item: "minecraft:jungle_sapling", count: 1, category: MarketCategory::Saplings, preset_id: "minecraft:saplings" },
    MarketListing { item: "minecraft:acacia_sapling", count: 1, category: MarketCategory::Saplings, preset_id: "minecraft:saplings" },
    MarketListing { item: "minecraft:dark_oak_sapling", count: 1, category: MarketCategory::Saplings, preset_id: "minecraft:saplings" },
    MarketListing { item: "minecraft:cherry_sapling", count: 1, category: MarketCategory::Saplings, preset_id: "minecraft:saplings" },
    // --- Default enabled: Bone meal (1) ---
    MarketListing { item: "minecraft:bone_meal", count: 1, category: MarketCategory::Other, preset_id: "minecraft:bone_meal" },
    // --- Optional: Seed Crops (2) ---
    MarketListing { item: "minecraft:carrot", count: 1, category: MarketCategory::Seeds, preset_id: "minecraft:seed_crops" },
    MarketListing { item: "minecraft:potato", count: 1, category: MarketCategory::Seeds, preset_id: "minecraft:seed_crops" },
    // --- Optional: Crops (6) ---
    MarketListing { item: "minecraft:bamboo", count: 1, category: MarketCategory::Other, preset_id: "minecraft:crops" },
    MarketListing { item: "minecraft:cactus", count: 1, category: MarketCategory::Other, preset_id: "minecraft:crops" },
    MarketListing { item: "minecraft:kelp", count: 1, category: MarketCategory::Other, preset_id: "minecraft:crops" },
    MarketListing { item: "minecraft:nether_wart", count: 1, category: MarketCategory::Other, preset_id: "minecraft:crops" },
    MarketListing { item: "minecraft:sugar_cane", count: 1, category: MarketCategory::Other, preset_id: "minecraft:crops" },
    MarketListing { item: "minecraft:sweet_berries", count: 1, category: MarketCategory::Other, preset_id: "minecraft:crops" },
    // --- Optional: Exotic Saplings (3) ---
    MarketListing { item: "minecraft:azalea", count: 1, category: MarketCategory::Saplings, preset_id: "minecraft:exotic_saplings" },
    MarketListing { item: "minecraft:flowering_azalea", count: 1, category: MarketCategory::Saplings, preset_id: "minecraft:exotic_saplings" },
    MarketListing { item: "minecraft:mangrove_propagule", count: 1, category: MarketCategory::Saplings, preset_id: "minecraft:exotic_saplings" },
    // --- Optional: Flowers (12) ---
    MarketListing { item: "minecraft:allium", count: 1, category: MarketCategory::Flowers, preset_id: "minecraft:flowers" },
    MarketListing { item: "minecraft:azure_bluet", count: 1, category: MarketCategory::Flowers, preset_id: "minecraft:flowers" },
    MarketListing { item: "minecraft:blue_orchid", count: 1, category: MarketCategory::Flowers, preset_id: "minecraft:flowers" },
    MarketListing { item: "minecraft:cornflower", count: 1, category: MarketCategory::Flowers, preset_id: "minecraft:flowers" },
    MarketListing { item: "minecraft:dandelion", count: 1, category: MarketCategory::Flowers, preset_id: "minecraft:flowers" },
    MarketListing { item: "minecraft:lily_of_the_valley", count: 1, category: MarketCategory::Flowers, preset_id: "minecraft:flowers" },
    MarketListing { item: "minecraft:orange_tulip", count: 1, category: MarketCategory::Flowers, preset_id: "minecraft:flowers" },
    MarketListing { item: "minecraft:oxeye_daisy", count: 1, category: MarketCategory::Flowers, preset_id: "minecraft:flowers" },
    MarketListing { item: "minecraft:pink_tulip", count: 1, category: MarketCategory::Flowers, preset_id: "minecraft:flowers" },
    MarketListing { item: "minecraft:poppy", count: 1, category: MarketCategory::Flowers, preset_id: "minecraft:flowers" },
    MarketListing { item: "minecraft:red_tulip", count: 1, category: MarketCategory::Flowers, preset_id: "minecraft:flowers" },
    MarketListing { item: "minecraft:white_tulip", count: 1, category: MarketCategory::Flowers, preset_id: "minecraft:flowers" },
    // --- Optional: Mushrooms (4) ---
    MarketListing { item: "minecraft:brown_mushroom", count: 1, category: MarketCategory::Other, preset_id: "minecraft:mushrooms" },
    MarketListing { item: "minecraft:red_mushroom", count: 1, category: MarketCategory::Other, preset_id: "minecraft:mushrooms" },
    MarketListing { item: "minecraft:crimson_fungus", count: 1, category: MarketCategory::Other, preset_id: "minecraft:mushrooms" },
    MarketListing { item: "minecraft:warped_fungus", count: 1, category: MarketCategory::Other, preset_id: "minecraft:mushrooms" },
    // --- Optional: Soil (6) ---
    MarketListing { item: "minecraft:grass_block", count: 1, category: MarketCategory::Other, preset_id: "minecraft:soil" },
    MarketListing { item: "minecraft:mycelium", count: 1, category: MarketCategory::Other, preset_id: "minecraft:soil" },
    MarketListing { item: "minecraft:podzol", count: 1, category: MarketCategory::Other, preset_id: "minecraft:soil" },
    MarketListing { item: "minecraft:soul_sand", count: 1, category: MarketCategory::Other, preset_id: "minecraft:soil" },
    MarketListing { item: "minecraft:crimson_nylium", count: 1, category: MarketCategory::Other, preset_id: "minecraft:soil" },
    MarketListing { item: "minecraft:warped_nylium", count: 1, category: MarketCategory::Other, preset_id: "minecraft:soil" },
    // --- Optional: Animal Spawn Eggs (20) ---
    MarketListing { item: "minecraft:bee_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:cat_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:chicken_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:cow_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:dolphin_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:donkey_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:fox_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:horse_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:llama_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:mooshroom_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:mule_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:ocelot_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:panda_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:pig_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:polar_bear_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:rabbit_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:sheep_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:squid_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:turtle_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    MarketListing { item: "minecraft:wolf_spawn_egg", count: 1, category: MarketCategory::Other, preset_id: "minecraft:animal_eggs" },
    // --- Optional: Farming for Blockheads Fertilizers (3) ---
    MarketListing { item: ITEM_GREEN_FERTILIZER, count: 1, category: MarketCategory::Other, preset_id: "farmingforblockheads:fertilizer" },
    MarketListing { item: ITEM_RED_FERTILIZER, count: 1, category: MarketCategory::Other, preset_id: "farmingforblockheads:fertilizer" },
    MarketListing { item: ITEM_YELLOW_FERTILIZER, count: 1, category: MarketCategory::Other, preset_id: "farmingforblockheads:fertilizer" },
];

/// Filter market listings by optional category, search query, and whether optional presets are included.
pub fn filter_listings(
    category: Option<MarketCategory>,
    query: &str,
    include_optional: bool,
) -> Vec<&'static MarketListing> {
    let q = query.trim().to_ascii_lowercase();
    let mut out: Vec<&'static MarketListing> = MARKET_LISTINGS
        .iter()
        .filter(|l| include_optional || l.enabled_by_default())
        .filter(|l| category.is_none_or(|c| l.category == c))
        .filter(|l| q.is_empty() || l.item.to_ascii_lowercase().contains(&q))
        .collect();
    out.sort_by_key(|l| (l.category.sort_index(), l.item));
    out
}

/// Find a listing by full ID (`minecraft:oak_sapling`) or short path (`oak_sapling`).
pub fn find_listing(item_id: &str) -> Option<&'static MarketListing> {
    let needle = item_id.trim().to_ascii_lowercase();
    MARKET_LISTINGS
        .iter()
        .find(|l| l.item == needle || l.short_name() == needle)
}

/// Result of planning a market purchase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchasePlan {
    pub payment_item: &'static str,
    pub total_cost: u32,
    pub output_item: &'static str,
    pub total_output: u32,
}

/// Errors that refuse a market purchase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PurchaseError {
    ZeroQuantity,
    DisabledPreset(&'static str),
    QuantityTooLarge,
    InsufficientFunds { needed: u32, have: u32, item: &'static str },
}

/// Validate and compute exact payment & output counts for purchasing `quantity` batches.
pub fn plan_purchase(
    listing: &MarketListing,
    quantity: u32,
    available_payment: u32,
    include_optional: bool,
) -> Result<PurchasePlan, PurchaseError> {
    if quantity == 0 {
        return Err(PurchaseError::ZeroQuantity);
    }
    if !include_optional && !listing.enabled_by_default() {
        return Err(PurchaseError::DisabledPreset(listing.preset_id));
    }
    let total_cost = listing
        .payment_count()
        .checked_mul(quantity)
        .ok_or(PurchaseError::QuantityTooLarge)?;
    let total_output = listing
        .count
        .checked_mul(quantity)
        .ok_or(PurchaseError::QuantityTooLarge)?;
    if total_output > 256 {
        return Err(PurchaseError::QuantityTooLarge);
    }
    if available_payment < total_cost {
        return Err(PurchaseError::InsufficientFunds {
            needed: total_cost,
            have: available_payment,
            item: listing.payment_item(),
        });
    }
    Ok(PurchasePlan {
        payment_item: listing.payment_item(),
        total_cost,
        output_item: listing.item,
        total_output,
    })
}
