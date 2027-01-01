//! Pure domain rules for Mama's MerryMaking (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Clean-room Rust implementation matching the observed behavior and numeric constants of
//! `merrymaking-1.21.1-17`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "merrymaking";

/// Deterministic SplitMix64 PRNG for reproducible loot, spin, and spawn decisions.
#[derive(Debug, Clone, Copy)]
pub struct Rng(pub u64);

impl Rng {
    /// Create a new RNG from a seed.
    pub const fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// Next raw 64-bit value.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform float in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u64 << 24) as f32)
    }

    /// Uniform integer in `0..bound`.
    pub fn next_usize(&mut self, bound: usize) -> usize {
        debug_assert!(bound > 0);
        (self.next_u64() as usize) % bound
    }
}

/// Runtime config matching `MerryMakingConfig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// Allow eligible mobs to spawn wearing holiday sweaters and hats.
    pub mob_wear_christmas_armor: bool,
    /// Allow eligible mobs wearing holiday armor to drop it (5% chance).
    pub mob_drop_christmas_armor: bool,
    /// Allow Christmas Creepers to spawn naturally in non-mushroom biomes.
    pub christmas_creeper_spawn: bool,
    /// Show all armor variants in creative tab.
    pub show_all_armors_in_tab: bool,
    /// Allow falling snow / weather to turn roof stairs into snowy stairs.
    pub change_stairs_with_snowfall: bool,
    /// Optional forced `(month, day)` override for Christmas Tree present spawning.
    pub date_override: Option<(u32, u32)>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mob_wear_christmas_armor: true,
            mob_drop_christmas_armor: true,
            christmas_creeper_spawn: true,
            show_all_armors_in_tab: true,
            change_stairs_with_snowfall: true,
            date_override: None,
        }
    }
}

impl Config {
    /// Toggle a named config flag, returning the new boolean value if the key is known.
    pub fn set_flag(&mut self, key: &str, value: bool) -> Option<bool> {
        match key {
            "mob_wear_christmas_armor" => {
                self.mob_wear_christmas_armor = value;
                Some(value)
            }
            "mob_drop_christmas_armor" => {
                self.mob_drop_christmas_armor = value;
                Some(value)
            }
            "christmas_creeper_spawn" => {
                self.christmas_creeper_spawn = value;
                Some(value)
            }
            "show_all_armors_in_tab" => {
                self.show_all_armors_in_tab = value;
                Some(value)
            }
            "change_stairs_with_snowfall" => {
                self.change_stairs_with_snowfall = value;
                Some(value)
            }
            _ => None,
        }
    }

    /// Look up a named config flag.
    pub fn get_flag(&self, key: &str) -> Option<bool> {
        match key {
            "mob_wear_christmas_armor" => Some(self.mob_wear_christmas_armor),
            "mob_drop_christmas_armor" => Some(self.mob_drop_christmas_armor),
            "christmas_creeper_spawn" => Some(self.christmas_creeper_spawn),
            "show_all_armors_in_tab" => Some(self.show_all_armors_in_tab),
            "change_stairs_with_snowfall" => Some(self.change_stairs_with_snowfall),
            _ => None,
        }
    }
}

/// Validate a Horizon resource path / identifier token.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

// ---------------------------------------------------------------------------
// Global Loot Modifiers (all 30 rules from data/merrymaking/loot_modifiers/)
// ---------------------------------------------------------------------------

/// One global loot modifier rule matching `merrymaking:add_item`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LootModifierRule {
    pub source_table: &'static str,
    pub item: &'static str,
    pub chance: f32,
}

/// All 30 global loot modifiers from Mama's MerryMaking 1.21.1-17.
pub const LOOT_MODIFIERS: &[LootModifierRule] = &[
    // Entity & block drops
    LootModifierRule { source_table: "minecraft:entities/pig", item: "merrymaking:ham", chance: 0.55 },
    LootModifierRule { source_table: "minecraft:blocks/spruce_leaves", item: "merrymaking:tiny_spruce", chance: 0.35 },
    // Diamond upgrade template (5 structure chests)
    LootModifierRule { source_table: "minecraft:chests/ancient_city", item: "merrymaking:diamond_upgrade_smithing_template", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/woodland_mansion", item: "merrymaking:diamond_upgrade_smithing_template", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/pillager_outpost", item: "merrymaking:diamond_upgrade_smithing_template", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/ruined_portal", item: "merrymaking:diamond_upgrade_smithing_template", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/underwater_ruin_big", item: "merrymaking:diamond_upgrade_smithing_template", chance: 0.35 },
    // Iron upgrade template (5 structure chests)
    LootModifierRule { source_table: "minecraft:chests/simple_dungeon", item: "merrymaking:iron_upgrade_smithing_template", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/abandoned_mineshaft", item: "merrymaking:iron_upgrade_smithing_template", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/desert_pyramid", item: "merrymaking:iron_upgrade_smithing_template", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/shipwreck_supply", item: "merrymaking:iron_upgrade_smithing_template", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/jungle_temple", item: "merrymaking:iron_upgrade_smithing_template", chance: 0.35 },
    // Christmas Music Disc 1 (6 structure chests)
    LootModifierRule { source_table: "minecraft:chests/simple_dungeon", item: "merrymaking:christmas_music_disc_1", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/igloo_chest", item: "merrymaking:christmas_music_disc_1", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/abandoned_mineshaft", item: "merrymaking:christmas_music_disc_1", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/desert_pyramid", item: "merrymaking:christmas_music_disc_1", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/shipwreck_supply", item: "merrymaking:christmas_music_disc_1", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/jungle_temple", item: "merrymaking:christmas_music_disc_1", chance: 0.35 },
    // Christmas Music Disc 2 (6 structure chests)
    LootModifierRule { source_table: "minecraft:chests/simple_dungeon", item: "merrymaking:christmas_music_disc_2", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/igloo_chest", item: "merrymaking:christmas_music_disc_2", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/abandoned_mineshaft", item: "merrymaking:christmas_music_disc_2", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/desert_pyramid", item: "merrymaking:christmas_music_disc_2", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/shipwreck_supply", item: "merrymaking:christmas_music_disc_2", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/jungle_temple", item: "merrymaking:christmas_music_disc_2", chance: 0.35 },
    // Present (6 structure chests)
    LootModifierRule { source_table: "minecraft:chests/simple_dungeon", item: "merrymaking:present", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/igloo_chest", item: "merrymaking:present", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/abandoned_mineshaft", item: "merrymaking:present", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/desert_pyramid", item: "merrymaking:present", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/shipwreck_supply", item: "merrymaking:present", chance: 0.35 },
    LootModifierRule { source_table: "minecraft:chests/jungle_temple", item: "merrymaking:present", chance: 0.35 },
];

/// Evaluate all loot modifiers for `table_id` using caller-provided uniform `[0.0, 1.0)` rolls.
pub fn roll_loot_modifiers(table_id: &str, mut roll: impl FnMut() -> f32) -> Vec<&'static str> {
    let mut out = Vec::new();
    for rule in LOOT_MODIFIERS {
        if rule.source_table == table_id && roll() < rule.chance {
            out.push(rule.item);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Present Block loot (20-slot table from PresentBlock.playerDestroy)
// ---------------------------------------------------------------------------

/// Compute the item and stack size dropped when breaking a `merrymaking:present`.
/// `roll_20` is clamped modulo 20; `qty_1_to_5` is clamped to `1..=5`.
pub fn present_drop(roll_20: usize, qty_1_to_5: u32) -> (&'static str, u32) {
    let qty = qty_1_to_5.clamp(1, 5);
    match roll_20 % 20 {
        0 => ("minecraft:nether_star", 1),
        1 => ("minecraft:small_dripleaf", qty),
        2 => ("minecraft:heart_of_the_sea", 1),
        3 => ("minecraft:prismarine_crystals", qty),
        4 => ("minecraft:diamond_block", 1),
        5 => ("minecraft:amethyst_shard", qty),
        6 => ("minecraft:pointed_dripstone", qty),
        7 => ("minecraft:golden_apple", qty),
        8 => ("minecraft:diamond", qty),
        9 => ("minecraft:gold_ingot", qty),
        10 => ("minecraft:emerald", qty),
        11 => ("minecraft:iron_ingot", qty),
        12 => ("minecraft:redstone_block", qty),
        13 => ("minecraft:lapis_lazuli", qty),
        14 => ("minecraft:candle", qty),
        15 => ("minecraft:honey_bottle", qty),
        16 => ("merrymaking:fruitcake", qty),
        17 => ("minecraft:nautilus_shell", qty),
        18 => ("minecraft:lightning_rod", qty),
        _ => ("minecraft:ender_eye", qty),
    }
}

/// Convenience helper rolling a present drop from `Rng`.
/// Matches Java `PresentBlock.inclusiveBoundedRandom(rng, 1, 5)` -> `1..=4`.
pub fn roll_present_drop(rng: &mut Rng) -> (&'static str, u32) {
    let slot = rng.next_usize(20);
    let qty = (rng.next_usize(4) as u32) + 1;
    present_drop(slot, qty)
}

// ---------------------------------------------------------------------------
// Christmas Tree & Topper state machine
// ---------------------------------------------------------------------------

/// Block state fields for `christmas_tree_spruce` / `christmas_tree_snowy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TreeState {
    /// 0 = none, 1 = red/multi ornaments, 2 = white ornaments, 3 = reserved.
    pub deco: u8,
    /// Garland draped on the tree.
    pub garland: bool,
    /// 0 = none, 1 = white lights, 2 = multi lights, 3 = reserved.
    pub lights: u8,
    /// Whether lights are illuminated.
    pub lit: bool,
    /// 0 = bottom, 1 = middle, 2 = top.
    pub section: u8,
}

/// Outcome of right-clicking a Christmas tree with an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeInteraction {
    pub state: TreeState,
    pub consume_held: bool,
    pub refund_item: Option<&'static str>,
    pub place_topper: Option<u8>,
}

/// Apply an item interaction to a Christmas tree state.
pub fn apply_tree_item(state: TreeState, item_id: &str) -> Option<TreeInteraction> {
    match item_id {
        "merrymaking:tree_lights_white" => {
            if state.lights == 1 {
                return None;
            }
            let refund = match state.lights {
                2 => Some("merrymaking:tree_lights_multi"),
                _ => None,
            };
            Some(TreeInteraction {
                state: TreeState { lights: 1, lit: true, ..state },
                consume_held: true,
                refund_item: refund,
                place_topper: None,
            })
        }
        "merrymaking:tree_lights_multi" => {
            if state.lights == 2 {
                return None;
            }
            let refund = match state.lights {
                1 => Some("merrymaking:tree_lights_white"),
                _ => None,
            };
            Some(TreeInteraction {
                state: TreeState { lights: 2, lit: true, ..state },
                consume_held: true,
                refund_item: refund,
                place_topper: None,
            })
        }
        "merrymaking:ornaments" => {
            if state.deco == 1 {
                return None;
            }
            let refund = match state.deco {
                2 => Some("merrymaking:ornaments_white"),
                _ => None,
            };
            Some(TreeInteraction {
                state: TreeState { deco: 1, ..state },
                consume_held: true,
                refund_item: refund,
                place_topper: None,
            })
        }
        "merrymaking:ornaments_white" => {
            if state.deco == 2 {
                return None;
            }
            let refund = match state.deco {
                1 => Some("merrymaking:ornaments"),
                _ => None,
            };
            Some(TreeInteraction {
                state: TreeState { deco: 2, ..state },
                consume_held: true,
                refund_item: refund,
                place_topper: None,
            })
        }
        "merrymaking:tree_garland" => {
            if state.garland {
                return None;
            }
            Some(TreeInteraction {
                state: TreeState { garland: true, ..state },
                consume_held: true,
                refund_item: None,
                place_topper: None,
            })
        }
        "merrymaking:star" => Some(TreeInteraction {
            state,
            consume_held: true,
            refund_item: None,
            place_topper: Some(1),
        }),
        "merrymaking:bow" => Some(TreeInteraction {
            state,
            consume_held: true,
            refund_item: None,
            place_topper: Some(2),
        }),
        _ => None,
    }
}

/// ChristmasTreeBlockEntity spawns presents on December 25 once per tree.
pub const fn should_spawn_presents(month: u32, day: u32, already_spawned: bool) -> bool {
    !already_spawned && month == 12 && day == 25
}

/// The 24 relative offsets in the 5x5 ring around the base of a Christmas tree.
pub fn present_offsets() -> Vec<[i32; 3]> {
    let mut out = Vec::with_capacity(24);
    for dx in -2..=2 {
        for dz in -2..=2 {
            if dx == 0 && dz == 0 {
                continue;
            }
            out.push([dx, 0, dz]);
        }
    }
    out
}

/// Light level emitted by a Christmas tree state.
pub const fn tree_light_level(state: TreeState) -> u8 {
    if state.lit && state.lights > 0 { 12 } else { 0 }
}

/// Resolve placing a tree item onto a `christmas_tree_stand`.
pub const fn tree_block_for_stand_item(item_id: &str) -> Option<&'static str> {
    if eq_bytes(item_id, "merrymaking:christmas_tree") {
        Some("merrymaking:christmas_tree_spruce")
    } else if eq_bytes(item_id, "merrymaking:snowy_christmas_tree") {
        Some("merrymaking:christmas_tree_snowy")
    } else {
        None
    }
}

/// Const string equality helper.
const fn eq_bytes(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut i = 0;
    while i < ab.len() {
        if ab[i] != bb[i] {
            return false;
        }
        i += 1;
    }
    true
}

// ---------------------------------------------------------------------------
// Hanukkah Menorah, Kwanzaa Kinara/Mkeka, Dreidel, Fireplace, Mantel
// ---------------------------------------------------------------------------

/// Menorah (0..=9 candles) and Kinara (0..=7 candles) state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CandelabraState {
    pub candles: u8,
    pub lit_candles: u8,
    pub lit: bool,
    pub max_candles: u8,
}

impl CandelabraState {
    pub const fn menorah(candles: u8, lit_candles: u8, lit: bool) -> Self {
        Self { candles, lit_candles, lit, max_candles: 9 }
    }

    pub const fn kinara(candles: u8, lit_candles: u8, lit: bool) -> Self {
        Self { candles, lit_candles, lit, max_candles: 7 }
    }

    /// Add one candle if below capacity.
    pub fn add_candle(mut self) -> Option<Self> {
        if self.candles < self.max_candles {
            self.candles += 1;
            Some(self)
        } else {
            None
        }
    }

    /// Light the next unlit candle with flint and steel.
    pub fn light_next(mut self) -> Option<Self> {
        if self.candles == 0 || self.lit_candles >= self.candles {
            return None;
        }
        self.lit_candles += 1;
        self.lit = true;
        Some(self)
    }

    /// Extinguish all candles.
    pub fn extinguish(mut self) -> Option<Self> {
        if !self.lit && self.lit_candles == 0 {
            return None;
        }
        self.lit_candles = 0;
        self.lit = false;
        Some(self)
    }

    /// Emitted light level (`0` or `4..=15` scaled by lit candles).
    pub const fn light_level(self) -> u8 {
        if !self.lit || self.lit_candles == 0 {
            0
        } else {
            let v = 3 + self.lit_candles as u16 * 12 / (self.max_candles as u16);
            if v > 15 { 15 } else { v as u8 }
        }
    }
}

/// The 4 faces of a Hanukkah dreidel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DreidelFace {
    Nun,
    Gimel,
    Hei,
    Shin,
}

impl DreidelFace {
    /// Label and traditional rule text.
    pub const fn describe(self) -> (&'static str, &'static str) {
        match self {
            DreidelFace::Nun => ("Nun", "Nothing happens"),
            DreidelFace::Gimel => ("Gimel", "Take the whole pot!"),
            DreidelFace::Hei => ("Hei", "Take half the pot"),
            DreidelFace::Shin => ("Shin", "Put one in the pot"),
        }
    }
}

/// Spin a fair 4-sided dreidel.
pub fn spin_dreidel(rng: &mut Rng) -> DreidelFace {
    match rng.next_usize(4) {
        0 => DreidelFace::Nun,
        1 => DreidelFace::Gimel,
        2 => DreidelFace::Hei,
        _ => DreidelFace::Shin,
    }
}

/// Fireplace log interaction result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FireplaceAction {
    Ignite,
    Extinguish { return_bucket: bool },
}

/// Resolve right-clicking `merrymaking:fireplace_logs`.
pub fn fireplace_action(lit: bool, item_id: &str) -> Option<FireplaceAction> {
    if !lit && item_id == "minecraft:flint_and_steel" {
        Some(FireplaceAction::Ignite)
    } else if lit && item_id == "minecraft:water_bucket" {
        Some(FireplaceAction::Extinguish { return_bucket: true })
    } else if lit && item_id.is_empty() {
        Some(FireplaceAction::Extinguish { return_bucket: false })
    } else {
        None
    }
}

/// Resolve mantel decoration item -> `type` state property value.
pub fn mantel_deco_type_for_item(item_id: &str) -> Option<&'static str> {
    match item_id {
        "merrymaking:garland_horizontal" => Some("garland"),
        "merrymaking:garland_horizontal_lights" => Some("garland_white"),
        "merrymaking:garland_horizontal_multi" => Some("garland_multi"),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Edible blocks & serving trays
// ---------------------------------------------------------------------------

/// Step result for edible cakes, pies, and dinners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BiteOutcome {
    pub nutrition: i32,
    pub saturation: f32,
    pub next_bites: Option<u8>,
    pub replacement_block: Option<&'static str>,
}

/// Take a bite from `fruitcake` or `sweet_potato_pie` (8 bites: 0..=7).
pub fn eat_cake_or_pie(current_bites: u8) -> BiteOutcome {
    let next = if current_bites < 7 {
        Some(current_bites + 1)
    } else {
        None
    };
    BiteOutcome {
        nutrition: 8,
        saturation: 0.8,
        next_bites: next,
        replacement_block: None,
    }
}

/// Take a bite from `ham_dinner` or `stuffed_poultry_dinner` (7 bites: 0..=6 -> quartz platter).
pub fn eat_dinner(current_bites: u8) -> BiteOutcome {
    if current_bites < 6 {
        BiteOutcome {
            nutrition: 8,
            saturation: 0.8,
            next_bites: Some(current_bites + 1),
            replacement_block: None,
        }
    } else {
        BiteOutcome {
            nutrition: 8,
            saturation: 0.8,
            next_bites: None,
            replacement_block: Some("merrymaking:quartz_platter"),
        }
    }
}

/// Exact 8-step cookie sequence from `CookieTrayBlock`.
pub const COOKIE_TRAY_ITEMS: [&str; 8] = [
    "merrymaking:mitten_christmas_cookie",
    "merrymaking:gingerbread_cookie",
    "merrymaking:stocking_christmas_cookie",
    "merrymaking:tree_christmas_cookie",
    "merrymaking:gingerbread_cookie",
    "merrymaking:tree_christmas_cookie",
    "merrymaking:stocking_christmas_cookie",
    "merrymaking:mitten_christmas_cookie",
];

/// Exact 8-step harvest sequence from `HarvestTrayBlock` (vanilla fallbacks when Herbs & Harvest is absent).
pub const HARVEST_TRAY_ITEMS: [&str; 8] = [
    "minecraft:wheat",
    "minecraft:sweet_berries",
    "minecraft:potato", // herbsandharvest:sweet_potato fallback
    "minecraft:wheat",  // herbsandharvest:corn fallback
    "minecraft:beetroot",
    "minecraft:apple",
    "minecraft:potato",
    "minecraft:carrot",
];

/// Take one item from a serving tray (`cookie_tray` or `harvest_tray`).
pub fn take_tray_item(is_cookie_tray: bool, current_bites: u8) -> (&'static str, Option<u8>, Option<&'static str>) {
    let table = if is_cookie_tray { &COOKIE_TRAY_ITEMS } else { &HARVEST_TRAY_ITEMS };
    let idx = (current_bites as usize).min(table.len() - 1);
    let item = table[idx];
    if idx + 1 < table.len() {
        (item, Some((idx + 1) as u8), None)
    } else {
        (item, None, Some("merrymaking:empty_tray"))
    }
}

// ---------------------------------------------------------------------------
// Snowfall stair conversion (all 14 roof_*_stairs -> snowy_*_stairs)
// ---------------------------------------------------------------------------

/// Exact 14 roof-to-snowy stair pairs from `SnowyStairsBlock`.
pub const ROOF_TO_SNOWY_STAIRS: &[(&str, &str)] = &[
    ("merrymaking:roof_acacia_stairs", "merrymaking:snowy_acacia_stairs"),
    ("merrymaking:roof_bamboo_stairs", "merrymaking:snowy_bamboo_stairs"),
    ("merrymaking:roof_birch_stairs", "merrymaking:snowy_birch_stairs"),
    ("merrymaking:roof_cherry_stairs", "merrymaking:snowy_cherry_stairs"),
    ("merrymaking:roof_crimson_stairs", "merrymaking:snowy_crimson_stairs"),
    ("merrymaking:roof_dark_oak_stairs", "merrymaking:snowy_dark_oak_stairs"),
    ("merrymaking:roof_deepslate_brick_stairs", "merrymaking:snowy_deepslate_brick_stairs"),
    ("merrymaking:roof_jungle_stairs", "merrymaking:snowy_jungle_stairs"),
    ("merrymaking:roof_mangrove_stairs", "merrymaking:snowy_mangrove_stairs"),
    ("merrymaking:roof_oak_stairs", "merrymaking:snowy_oak_stairs"),
    ("merrymaking:roof_polished_blackstone_brick_stairs", "merrymaking:snowy_polished_blackstone_brick_stairs"),
    ("merrymaking:roof_spruce_stairs", "merrymaking:snowy_spruce_stairs"),
    ("merrymaking:roof_stone_brick_stairs", "merrymaking:snowy_stone_brick_stairs"),
    ("merrymaking:roof_warped_stairs", "merrymaking:snowy_warped_stairs"),
];

/// Map a roof stair block ID to its snowy counterpart.
pub fn snowy_stair_for_roof(block_id: &str) -> Option<&'static str> {
    ROOF_TO_SNOWY_STAIRS
        .iter()
        .find(|(roof, _)| *roof == block_id)
        .map(|(_, snowy)| *snowy)
}

// ---------------------------------------------------------------------------
// Holiday mob armor (MMEntityEvents.onEntitySpawn)
// ---------------------------------------------------------------------------

/// The 7 mobs eligible to spawn wearing holiday sweaters and hats.
pub const HOLIDAY_ARMOR_MOBS: &[&str] = &[
    "minecraft:zombie",
    "minecraft:skeleton",
    "minecraft:stray",
    "minecraft:wither_skeleton",
    "minecraft:piglin",
    "minecraft:piglin_brute",
    "minecraft:zombified_piglin",
];

/// Holiday armor loadout assigned on mob spawn.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HolidayArmorPlan {
    pub head: Option<&'static str>,
    pub chest: Option<&'static str>,
    pub head_drop_chance: f32,
    pub chest_drop_chance: f32,
}

/// Whether an entity type is eligible to wear holiday armor.
pub fn is_holiday_armor_mob(entity_type: &str) -> bool {
    HOLIDAY_ARMOR_MOBS.contains(&entity_type)
}

/// Decide what holiday armor a newly spawned mob wears.
/// Matches `MMEntityEvents.onEntitySpawn` probabilities (fixing upstream's accidental `LEGS` slot for a hat).
pub fn plan_mob_armor(entity_type: &str, cfg: &Config, rng: &mut Rng) -> HolidayArmorPlan {
    if !cfg.mob_wear_christmas_armor || !is_holiday_armor_mob(entity_type) {
        return HolidayArmorPlan::default();
    }
    let hat_pick = rng.next_usize(2);
    let sweater_pick = rng.next_usize(2);
    let hat_item = if hat_pick == 0 {
        "merrymaking:red_santa_hat_leather"
    } else {
        "merrymaking:reindeer_ears_leather"
    };
    let sweater_item = if sweater_pick == 0 {
        "merrymaking:red_ugly_christmas_sweater_leather"
    } else {
        "merrymaking:green_ugly_christmas_sweater_leather"
    };

    let head = if rng.next_usize(10) == 0 { Some(hat_item) } else { None };
    let chest_roll = rng.next_usize(4);
    let (head, chest) = match chest_roll {
        1 => (head, Some(sweater_item)),
        2 => (Some(hat_item), Some(sweater_item)),
        _ => (head, None),
    };
    let drop_chance = if cfg.mob_drop_christmas_armor { 0.05 } else { 0.0 };
    HolidayArmorPlan {
        head,
        chest,
        head_drop_chance: if head.is_some() { drop_chance } else { 0.0 },
        chest_drop_chance: if chest.is_some() { drop_chance } else { 0.0 },
    }
}

// ---------------------------------------------------------------------------
// Christmas Creeper & Drink rules
// ---------------------------------------------------------------------------

/// Whether a Christmas Creeper is allowed to spawn in `biome_id`.
pub fn allow_christmas_creeper_spawn(cfg: &Config, biome_id: &str) -> bool {
    cfg.christmas_creeper_spawn && biome_id != "minecraft:mushroom_fields"
}

/// Explosion radii `(primary, optional_secondary)` matching `ChristmasCreeperEntity.explodeCreeper`.
pub const fn christmas_creeper_explosion_radii(base_radius: f32, powered: bool) -> (f32, Option<f32>) {
    if powered {
        let mult = 2.0;
        (base_radius * mult, Some(base_radius + 3.0 * mult))
    } else {
        (base_radius, None)
    }
}

/// Drinks that clear `minecraft:poison` and return an empty `merrymaking:mug`.
pub fn is_curing_drink(item_id: &str) -> bool {
    matches!(
        item_id,
        "merrymaking:hot_cocoa" | "merrymaking:egg_nog" | "merrymaking:peppermint_cocoa"
    )
}

/// The 3-block vertical sequence when a `tiny_spruce` matures.
pub const TINY_SPRUCE_STACK: [&str; 3] = [
    "merrymaking:small_spruce_bottom",
    "merrymaking:small_spruce_middle",
    "merrymaking:small_spruce_top",
];
