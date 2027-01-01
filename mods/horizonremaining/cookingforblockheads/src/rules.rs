//! Pure domain rules for Cooking for Blockheads (`cookingforblockheads`).
//!
//! Zero Horizon types — unit-tested directly in `tests/logic/`.
//! Constants and mechanics match ATM10A `cookingforblockheads-neoforge-1.21.1-21.1.24`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "cookingforblockheads";

/// All 16 vanilla dye colors in standard order.
pub const DYE_COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

// --- Exact machine constants extracted from CFB 21.1.24 ---

pub const TOASTER_SLOTS: usize = 2;
pub const TOASTER_TOAST_TICKS: i32 = 1200;
pub const TOASTER_UPDATE_INTERVAL: i32 = 20;

pub const MILK_JAR_CAPACITY_MB: i32 = 32_000;
pub const SINK_CAPACITY_MB: i32 = 16_000;
pub const BUCKET_MB: i32 = 1_000;
pub const BOTTLE_MB: i32 = 250;
pub const COW_JAR_UPDATE_INTERVAL: i32 = 20;

pub const OVEN_TOTAL_SLOTS: usize = 20;
pub const OVEN_INPUT_START: usize = 0;
pub const OVEN_INPUT_END: usize = 3;
pub const OVEN_FUEL_SLOT: usize = 3;
pub const OVEN_OUTPUT_START: usize = 4;
pub const OVEN_OUTPUT_END: usize = 7;
pub const OVEN_PROC_START: usize = 7;
pub const OVEN_PROC_END: usize = 16;
pub const OVEN_TOOLS_START: usize = 16;
pub const OVEN_TOOLS_END: usize = 20;
pub const OVEN_COOK_TIME: i32 = 200;
pub const OVEN_ENERGY_CAPACITY: i32 = 10_000;
pub const OVEN_ENERGY_PER_TICK: i32 = 10;

pub const FRIDGE_SLOTS: usize = 27;
pub const COUNTER_SLOTS: usize = 27;
pub const LARGE_COUNTER_SLOTS: usize = 54;
pub const CABINET_SLOTS: usize = 27;
pub const LARGE_CABINET_SLOTS: usize = 54;
pub const FRUIT_BASKET_SLOTS: usize = 27;
pub const SPICE_RACK_SLOTS: usize = 9;
pub const TOOL_RACK_SLOTS: usize = 2;

/// Maximum blocks scanned in a single kitchen multiblock BFS.
pub const MAX_MULTIBLOCK_BLOCKS: usize = 256;

/// All standalone (non-block) item paths.
pub const STANDALONE_ITEMS: [&str; 6] = [
    "no_filter_edition",
    "recipe_book",
    "crafting_book",
    "heating_unit",
    "ice_unit",
    "preservation_chamber",
];

/// Validate a namespaced or path identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Strip `cookingforblockheads:` prefix if present.
pub fn strip_mod_ns(id: &str) -> &str {
    id.strip_prefix("cookingforblockheads:").unwrap_or(id)
}

/// Configuration defaults matching `CookingForBlockheadsConfigData`.
#[derive(Debug, Clone, PartialEq)]
pub struct KitchenConfig {
    pub cow_jar_enabled: bool,
    pub cow_jar_milk_per_tick: i32,
    pub compressed_cow_jar_milk_multiplier: f64,
    pub sink_requires_water: bool,
    pub large_counters: bool,
    pub disallow_oven_automation: bool,
    pub oven_fuel_time_multiplier: f64,
    pub oven_cook_time_multiplier: f64,
    pub oven_requires_cooking_oil: bool,
    pub show_ingredient_icon: bool,
    pub allow_very_toasted_bread: bool,
}

impl Default for KitchenConfig {
    fn default() -> Self {
        Self {
            cow_jar_enabled: true,
            cow_jar_milk_per_tick: 1,
            compressed_cow_jar_milk_multiplier: 9.0,
            sink_requires_water: false,
            large_counters: false,
            disallow_oven_automation: false,
            oven_fuel_time_multiplier: 0.33,
            oven_cook_time_multiplier: 1.0,
            oven_requires_cooking_oil: false,
            show_ingredient_icon: true,
            allow_very_toasted_bread: true,
        }
    }
}

impl KitchenConfig {
    /// Scaled cook duration for one oven slot.
    pub fn oven_cook_ticks(&self) -> i32 {
        ((OVEN_COOK_TIME as f64) * self.oven_cook_time_multiplier)
            .round()
            .max(1.0) as i32
    }

    /// Scaled fuel burn duration in the oven.
    pub fn scaled_fuel_ticks(&self, vanilla_burn_ticks: i32) -> i32 {
        if vanilla_burn_ticks <= 0 {
            return 0;
        }
        ((vanilla_burn_ticks as f64) * self.oven_fuel_time_multiplier)
            .round()
            .max(1.0) as i32
    }

    /// Slot count for a counter or cabinet under this config.
    pub fn counter_slots(&self) -> usize {
        if self.large_counters {
            LARGE_COUNTER_SLOTS
        } else {
            COUNTER_SLOTS
        }
    }
}

/// Functional role of a block inside a kitchen multiblock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KitchenRole {
    CookingTable,
    Oven,
    Fridge,
    Sink,
    Counter,
    Cabinet,
    Connector,
    KitchenFloor,
    ToolRack,
    SpiceRack,
    FruitBasket,
    CuttingBoard,
    Toaster,
    MilkJar,
    CowJar,
}

impl KitchenRole {
    /// Whether this block can store/provide items for kitchen crafting.
    pub fn is_item_provider(self) -> bool {
        matches!(
            self,
            Self::Fridge
                | Self::Counter
                | Self::Cabinet
                | Self::Sink
                | Self::ToolRack
                | Self::SpiceRack
                | Self::FruitBasket
                | Self::CuttingBoard
                | Self::MilkJar
                | Self::CowJar
        )
    }

    /// Whether this block is an oven/toaster processor.
    pub fn is_processor(self) -> bool {
        matches!(self, Self::Oven | Self::Toaster)
    }

    /// Storage slot count for container blocks (0 for non-containers).
    pub fn storage_slots(self, cfg: &KitchenConfig) -> usize {
        match self {
            Self::Fridge => FRIDGE_SLOTS,
            Self::Counter | Self::Cabinet => cfg.counter_slots(),
            Self::FruitBasket => FRUIT_BASKET_SLOTS,
            Self::SpiceRack => SPICE_RACK_SLOTS,
            Self::ToolRack => TOOL_RACK_SLOTS,
            Self::Oven => OVEN_TOTAL_SLOTS,
            Self::Toaster => TOASTER_SLOTS,
            _ => 0,
        }
    }

    /// Base family name used for dyeing/undyeing.
    pub fn dye_family(self) -> Option<&'static str> {
        match self {
            Self::CookingTable => Some("cooking_table"),
            Self::Counter => Some("counter"),
            Self::Cabinet => Some("cabinet"),
            Self::Connector => Some("connector"),
            Self::Sink => Some("sink"),
            Self::Fridge => Some("fridge"),
            Self::Oven => Some("oven"),
            Self::KitchenFloor => Some("kitchen_floor"),
            _ => None,
        }
    }

    /// Whether the family also has an undyed default variant.
    pub fn has_undyed_variant(self) -> bool {
        matches!(
            self,
            Self::CookingTable | Self::Counter | Self::Cabinet | Self::Connector | Self::Sink
        )
    }

    /// Human-readable display label.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::CookingTable => "Cooking Table",
            Self::Oven => "Oven",
            Self::Fridge => "Fridge",
            Self::Sink => "Sink",
            Self::Counter => "Counter",
            Self::Cabinet => "Cabinet",
            Self::Connector => "Kitchen Corner",
            Self::KitchenFloor => "Kitchen Floor",
            Self::ToolRack => "Tool Rack",
            Self::SpiceRack => "Spice Rack",
            Self::FruitBasket => "Fruit Basket",
            Self::CuttingBoard => "Cutting Board",
            Self::Toaster => "Toaster",
            Self::MilkJar => "Milk Jar",
            Self::CowJar => "Cow in a Jar",
        }
    }
}

/// Split a possibly-dyed CFB block ID into `(Option<color>, base_family)`.
pub fn split_block_color(block_id: &str) -> (Option<&'static str>, &str) {
    let path = strip_mod_ns(block_id);
    for color in DYE_COLORS {
        if let Some(rest) = path.strip_prefix(color).and_then(|s| s.strip_prefix('_')) {
            return (Some(color), rest);
        }
    }
    (None, path)
}

/// Classify a block ID into its `KitchenRole` if it belongs to Cooking for Blockheads.
pub fn kitchen_role(block_id: &str) -> Option<KitchenRole> {
    if !block_id.starts_with("cookingforblockheads:") && block_id.contains(':') {
        return None;
    }
    let (_, base) = split_block_color(block_id);
    match base {
        "cooking_table" => Some(KitchenRole::CookingTable),
        "oven" => Some(KitchenRole::Oven),
        "fridge" => Some(KitchenRole::Fridge),
        "sink" => Some(KitchenRole::Sink),
        "counter" => Some(KitchenRole::Counter),
        "cabinet" => Some(KitchenRole::Cabinet),
        "connector" => Some(KitchenRole::Connector),
        "kitchen_floor" => Some(KitchenRole::KitchenFloor),
        "tool_rack" => Some(KitchenRole::ToolRack),
        "spice_rack" => Some(KitchenRole::SpiceRack),
        "fruit_basket" => Some(KitchenRole::FruitBasket),
        "cutting_board" => Some(KitchenRole::CuttingBoard),
        "toaster" => Some(KitchenRole::Toaster),
        "milk_jar" => Some(KitchenRole::MilkJar),
        "cow_jar" => Some(KitchenRole::CowJar),
        _ => None,
    }
}

/// Extract the dye color name from a vanilla dye item ID (e.g. `minecraft:red_dye` -> `red`).
pub fn dye_color_from_item(item_id: &str) -> Option<&'static str> {
    let path = item_id.strip_prefix("minecraft:").unwrap_or(item_id);
    let color = path.strip_suffix("_dye")?;
    DYE_COLORS.iter().copied().find(|&c| c == color)
}

/// Compute the recolored block ID when applying `dye_item` to `block_id`.
/// Returns `None` if not dyeable, not a dye, or already that color.
pub fn recolor_block(block_id: &str, dye_item: &str) -> Option<String> {
    let role = kitchen_role(block_id)?;
    let family = role.dye_family()?;
    let target_color = dye_color_from_item(dye_item)?;
    let (current_color, _) = split_block_color(block_id);
    if current_color == Some(target_color) {
        return None;
    }
    Some(format!("{MOD_ID}:{target_color}_{family}"))
}

/// Wash a dyed CFB block item at a sink back to its undyed default (if one exists).
pub fn clean_dyed_item(item_id: &str) -> Option<String> {
    if !item_id.starts_with("cookingforblockheads:") {
        return None;
    }
    let role = kitchen_role(item_id)?;
    if !role.has_undyed_variant() {
        return None;
    }
    let (color, base) = split_block_color(item_id);
    color?;
    Some(format!("{MOD_ID}:{base}"))
}

/// Upgrade items and which roles can accept them.
pub fn can_install_upgrade(role: KitchenRole, item_id: &str) -> bool {
    match strip_mod_ns(item_id) {
        "heating_unit" => role == KitchenRole::Oven,
        "ice_unit" => role == KitchenRole::Fridge,
        "preservation_chamber" => matches!(
            role,
            KitchenRole::Fridge
                | KitchenRole::Counter
                | KitchenRole::Cabinet
                | KitchenRole::FruitBasket
                | KitchenRole::SpiceRack
        ),
        _ => false,
    }
}

/// All 140 block IDs owned by the mod (without namespace prefix).
pub fn all_block_paths() -> Vec<String> {
    let mut out = Vec::with_capacity(140);
    for base in [
        "tool_rack",
        "spice_rack",
        "fruit_basket",
        "cutting_board",
        "toaster",
        "milk_jar",
        "cow_jar",
    ] {
        out.push(base.to_string());
    }
    for base in ["cooking_table", "counter", "cabinet", "connector", "sink"] {
        out.push(base.to_string());
        for c in DYE_COLORS {
            out.push(format!("{c}_{base}"));
        }
    }
    for base in ["fridge", "oven", "kitchen_floor"] {
        for c in DYE_COLORS {
            out.push(format!("{c}_{base}"));
        }
    }
    out
}

/// 6-neighbor cardinal offsets.
const CARDINAL_OFFSETS: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

/// Result of a kitchen multiblock BFS scan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KitchenMultiblock {
    pub blocks: Vec<([i32; 3], KitchenRole)>,
    pub has_cooking_table: bool,
    pub has_sink: bool,
    pub has_milk_source: bool,
    pub has_oven: bool,
    pub has_toaster: bool,
    pub has_cutting_board: bool,
    pub has_double_fridge: bool,
    pub providers: usize,
    pub processors: usize,
    pub storage_slots: usize,
}

impl KitchenMultiblock {
    /// Count blocks matching a specific role.
    pub fn count(&self, role: KitchenRole) -> usize {
        self.blocks.iter().filter(|(_, r)| *r == role).count()
    }

    /// Collect positions of all blocks with a given role.
    pub fn positions_of(&self, role: KitchenRole) -> Vec<[i32; 3]> {
        self.blocks
            .iter()
            .filter_map(|(pos, r)| (*r == role).then_some(*pos))
            .collect()
    }
}

/// Discover all kitchen blocks connected to `start` via 6-neighbor cardinal adjacency.
pub fn discover_kitchen<F>(start: [i32; 3], cfg: &KitchenConfig, mut role_at: F) -> KitchenMultiblock
where
    F: FnMut([i32; 3]) -> Option<KitchenRole>,
{
    let mut result = KitchenMultiblock::default();
    let Some(start_role) = role_at(start) else {
        return result;
    };

    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    let mut fridges = BTreeSet::new();
    visited.insert(start);
    queue.push_back((start, start_role));

    while let Some((pos, role)) = queue.pop_front() {
        result.blocks.push((pos, role));
        match role {
            KitchenRole::CookingTable => result.has_cooking_table = true,
            KitchenRole::Sink => result.has_sink = true,
            KitchenRole::MilkJar | KitchenRole::CowJar => result.has_milk_source = true,
            KitchenRole::Oven => result.has_oven = true,
            KitchenRole::Toaster => result.has_toaster = true,
            KitchenRole::CuttingBoard => result.has_cutting_board = true,
            KitchenRole::Fridge => {
                fridges.insert(pos);
            }
            _ => {}
        }
        if role.is_item_provider() {
            result.providers += 1;
        }
        if role.is_processor() {
            result.processors += 1;
        }
        result.storage_slots += role.storage_slots(cfg);

        if result.blocks.len() >= MAX_MULTIBLOCK_BLOCKS {
            break;
        }
        for [dx, dy, dz] in CARDINAL_OFFSETS {
            let next = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
            if visited.contains(&next) {
                continue;
            }
            if let Some(next_role) = role_at(next) {
                visited.insert(next);
                queue.push_back((next, next_role));
            }
        }
    }

    result.has_double_fridge = fridges
        .iter()
        .any(|p| fridges.contains(&[p[0], p[1] + 1, p[2]]));
    result
}

// --- Toaster state machine ---

/// Event emitted by ticking the toaster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToasterEvent {
    None,
    Popped(Vec<String>),
}

/// Pure state for the 2-slot toaster (`TOAST_TICKS = 1200`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToasterState {
    pub slots: [Option<String>; TOASTER_SLOTS],
    pub active: bool,
    pub toast_ticks: i32,
}

/// Look up what the toaster turns an item into.
pub fn toast_result(item_id: &str, allow_very_toasted_bread: bool) -> Option<&'static str> {
    match item_id {
        "minecraft:bread" => Some("minecraft:bread"),
        "cookingforblockheads:toast" if allow_very_toasted_bread => Some("minecraft:charcoal"),
        _ => None,
    }
}

impl ToasterState {
    /// Number of occupied slots (0..=2).
    pub fn count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    /// True if all slots are empty.
    pub fn is_empty(&self) -> bool {
        self.count() == 0
    }

    /// Insert one toastable item into the first open slot.
    pub fn insert(&mut self, item_id: &str, allow_very_toasted_bread: bool) -> bool {
        if toast_result(item_id, allow_very_toasted_bread).is_none() {
            return false;
        }
        for slot in &mut self.slots {
            if slot.is_none() {
                *slot = Some(item_id.to_string());
                return true;
            }
        }
        false
    }

    /// Start toasting if at least one slot has an item and not currently active.
    pub fn start(&mut self) -> bool {
        if self.active || self.is_empty() {
            return false;
        }
        self.active = true;
        self.toast_ticks = TOASTER_TOAST_TICKS;
        true
    }

    /// Pop all items out of the toaster immediately and reset timer.
    pub fn pop_all(&mut self) -> Vec<String> {
        self.active = false;
        self.toast_ticks = 0;
        let mut out = Vec::new();
        for slot in &mut self.slots {
            if let Some(item) = slot.take() {
                out.push(item);
            }
        }
        out
    }

    /// Advance toaster by one server tick.
    pub fn tick(&mut self, allow_very_toasted_bread: bool) -> ToasterEvent {
        if !self.active {
            return ToasterEvent::None;
        }
        self.toast_ticks -= 1;
        if self.toast_ticks > 0 {
            return ToasterEvent::None;
        }
        self.active = false;
        self.toast_ticks = 0;
        let mut popped = Vec::new();
        for slot in &mut self.slots {
            if let Some(item) = slot.take() {
                let result = toast_result(&item, allow_very_toasted_bread)
                    .unwrap_or("minecraft:bread")
                    .to_string();
                popped.push(result);
            }
        }
        ToasterEvent::Popped(popped)
    }
}

// --- Milk Jar & Cow Jar state machine ---

/// Pure fluid tank state for Milk Jar and Cow in a Jar (`32,000` mB capacity).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MilkJarState {
    pub milk_mb: i32,
    pub compressed_cow: bool,
}

impl MilkJarState {
    /// Fill from a milk bucket (`+1000` mB) if space permits.
    pub fn fill_bucket(&mut self) -> bool {
        if self.milk_mb + BUCKET_MB > MILK_JAR_CAPACITY_MB {
            return false;
        }
        self.milk_mb += BUCKET_MB;
        true
    }

    /// Drain into an empty bucket (`-1000` mB) if at least one bucket is stored.
    pub fn drain_bucket(&mut self) -> bool {
        if self.milk_mb < BUCKET_MB {
            return false;
        }
        self.milk_mb -= BUCKET_MB;
        true
    }

    /// Drain an arbitrary amount (e.g. for a kitchen recipe).
    pub fn drain_mb(&mut self, amount: i32) -> bool {
        if amount < 0 || self.milk_mb < amount {
            return false;
        }
        self.milk_mb -= amount;
        true
    }

    /// Advance a Cow in a Jar by one tick.
    pub fn tick_cow_jar(&mut self, cfg: &KitchenConfig) -> i32 {
        if !cfg.cow_jar_enabled || cfg.cow_jar_milk_per_tick <= 0 {
            return 0;
        }
        let rate = if self.compressed_cow {
            ((cfg.cow_jar_milk_per_tick as f64) * cfg.compressed_cow_jar_milk_multiplier)
                .round()
                .max(1.0) as i32
        } else {
            cfg.cow_jar_milk_per_tick
        };
        let before = self.milk_mb;
        self.milk_mb = (self.milk_mb + rate).min(MILK_JAR_CAPACITY_MB);
        self.milk_mb - before
    }

    /// How many full milk buckets the jar currently holds.
    pub fn buckets(&self) -> i32 {
        self.milk_mb / BUCKET_MB
    }
}

/// Returns true when a falling anvil hits a cow above a milk jar (Cow in a Jar ritual).
pub fn is_cow_jar_conversion(
    cfg: &KitchenConfig,
    entity_type: &str,
    damage_source: &str,
    block_below: &str,
) -> bool {
    if !cfg.cow_jar_enabled {
        return false;
    }
    let is_cow = matches!(entity_type, "minecraft:cow" | "minecraft:mooshroom");
    let is_anvil = damage_source == "anvil" || damage_source == "minecraft:anvil";
    let is_milk_jar = block_below == "cookingforblockheads:milk_jar";
    is_cow && is_anvil && is_milk_jar
}

// --- Sink logic ---

/// Pure fluid state for the Sink (`16,000` mB buffer when `sink_requires_water = true`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SinkState {
    pub water_mb: i32,
}

impl SinkState {
    /// Can this sink dispense `amount` mB right now?
    pub fn can_drain(&self, cfg: &KitchenConfig, amount: i32) -> bool {
        if !cfg.sink_requires_water {
            return true;
        }
        self.water_mb >= amount
    }

    /// Drain `amount` mB (no-op success when infinite water is enabled).
    pub fn drain(&mut self, cfg: &KitchenConfig, amount: i32) -> bool {
        if !cfg.sink_requires_water {
            return true;
        }
        if self.water_mb < amount {
            return false;
        }
        self.water_mb -= amount;
        true
    }

    /// Refill the internal tank (e.g. from water bucket or adjacent water source).
    pub fn fill(&mut self, amount: i32) -> i32 {
        let before = self.water_mb;
        self.water_mb = (self.water_mb + amount.max(0)).min(SINK_CAPACITY_MB);
        self.water_mb - before
    }
}

// --- Oven state machine (9 parallel processing slots) ---

/// One item stack (pure Rust, zero Horizon types).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stack {
    pub id: String,
    pub count: u32,
}

impl Stack {
    pub fn new(id: impl Into<String>, count: u32) -> Self {
        Self {
            id: id.into(),
            count,
        }
    }
}

/// Vanilla burn duration in ticks for common smelting fuels.
pub fn vanilla_fuel_ticks(item_id: &str) -> i32 {
    match item_id {
        "minecraft:lava_bucket" => 20_000,
        "minecraft:coal_block" => 16_000,
        "minecraft:dried_kelp_block" => 4_000,
        "minecraft:blaze_rod" => 2_400,
        "minecraft:coal" | "minecraft:charcoal" => 1_600,
        "minecraft:oak_planks"
        | "minecraft:spruce_planks"
        | "minecraft:birch_planks"
        | "minecraft:jungle_planks"
        | "minecraft:acacia_planks"
        | "minecraft:dark_oak_planks"
        | "minecraft:mangrove_planks"
        | "minecraft:cherry_planks"
        | "minecraft:bamboo_planks"
        | "minecraft:oak_log"
        | "minecraft:spruce_log"
        | "minecraft:birch_log"
        | "minecraft:jungle_log"
        | "minecraft:acacia_log"
        | "minecraft:dark_oak_log"
        | "minecraft:mangrove_log"
        | "minecraft:cherry_log"
        | "minecraft:crafting_table"
        | "minecraft:chest" => 300,
        "minecraft:stick" | "minecraft:bamboo" => 100,
        _ => 0,
    }
}

/// Smelting recipe lookup for foods and CFB recipe book.
pub fn oven_smelt_result(item_id: &str) -> Option<&'static str> {
    match item_id {
        "minecraft:beef" => Some("minecraft:cooked_beef"),
        "minecraft:porkchop" => Some("minecraft:cooked_porkchop"),
        "minecraft:chicken" => Some("minecraft:cooked_chicken"),
        "minecraft:mutton" => Some("minecraft:cooked_mutton"),
        "minecraft:rabbit" => Some("minecraft:cooked_rabbit"),
        "minecraft:cod" => Some("minecraft:cooked_cod"),
        "minecraft:salmon" => Some("minecraft:cooked_salmon"),
        "minecraft:potato" => Some("minecraft:baked_potato"),
        "minecraft:kelp" => Some("minecraft:dried_kelp"),
        "minecraft:chorus_fruit" => Some("minecraft:popped_chorus_fruit"),
        "minecraft:book" | "cookingforblockheads:no_filter_edition" => {
            Some("cookingforblockheads:recipe_book")
        }
        _ => None,
    }
}

/// Pure state for the Cooking for Blockheads Oven (20 slots, 9 parallel cooking slots).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OvenState {
    pub input: [Option<Stack>; 3],
    pub fuel: Option<Stack>,
    pub output: [Option<Stack>; 3],
    pub processing: [Option<Stack>; 9],
    pub cook_time: [i32; 9],
    pub burn_time: i32,
    pub burn_time_max: i32,
    pub energy: i32,
    pub has_power_upgrade: bool,
}

impl Default for OvenState {
    fn default() -> Self {
        Self {
            input: Default::default(),
            fuel: None,
            output: Default::default(),
            processing: Default::default(),
            cook_time: [0; 9],
            burn_time: 0,
            burn_time_max: 0,
            energy: 0,
            has_power_upgrade: false,
        }
    }
}

impl OvenState {
    /// True if any processing slot holds an item.
    pub fn has_work(&self) -> bool {
        self.processing.iter().any(|s| s.is_some())
            || self
                .input
                .iter()
                .flatten()
                .any(|s| oven_smelt_result(&s.id).is_some())
    }

    /// True if the oven is currently actively lit/burning.
    pub fn is_burning(&self) -> bool {
        self.burn_time > 0
    }

    /// Insert a cookable item into the input buffer (returns remaining uninserted count).
    pub fn insert_input(&mut self, item_id: &str, count: u32) -> u32 {
        if oven_smelt_result(item_id).is_none() {
            return count;
        }
        insert_into_slots(&mut self.input, item_id, count)
    }

    /// Insert fuel into the single fuel slot (returns remaining uninserted count).
    pub fn insert_fuel(&mut self, item_id: &str, count: u32) -> u32 {
        if vanilla_fuel_ticks(item_id) <= 0 {
            return count;
        }
        let mut slot = [self.fuel.take()];
        let rem = insert_into_slots(&mut slot, item_id, count);
        self.fuel = slot[0].take();
        rem
    }

    /// Add energy to the Heating Unit buffer (capped at `10,000`).
    pub fn add_energy(&mut self, amount: i32) -> i32 {
        if !self.has_power_upgrade || amount <= 0 {
            return 0;
        }
        let before = self.energy;
        self.energy = (self.energy + amount).min(OVEN_ENERGY_CAPACITY);
        self.energy - before
    }

    /// Extract all completed output stacks.
    pub fn take_outputs(&mut self) -> Vec<Stack> {
        let mut out = Vec::new();
        for slot in &mut self.output {
            if let Some(st) = slot.take() {
                out.push(st);
            }
        }
        out
    }

    /// Advance the oven by one server tick. Returns items newly finished this tick.
    pub fn tick(&mut self, cfg: &KitchenConfig) -> Vec<Stack> {
        let mut completed = Vec::new();
        let target_cook = cfg.oven_cook_ticks();

        // 1. Pull cookable items from input slots into all open processing slots.
        for inp in &mut self.input {
            let Some(st) = inp.as_mut() else { continue };
            if oven_smelt_result(&st.id).is_none() {
                continue;
            }
            while st.count > 0 {
                let Some(free) = self.processing.iter().position(|p| p.is_none()) else {
                    break;
                };
                self.processing[free] = Some(Stack::new(st.id.clone(), 1));
                self.cook_time[free] = 0;
                st.count -= 1;
            }
            if st.count == 0 {
                *inp = None;
            }
        }

        let active_work = self.processing.iter().any(|s| s.is_some());

        // 2. Consume existing burn time or ignite fuel / use Heating Unit energy.
        let mut powered_this_tick = false;
        if self.burn_time > 0 {
            self.burn_time -= 1;
            if self.burn_time == 0 && self.burn_time_max == 1 && active_work && self.has_power_upgrade {
                if self.energy >= OVEN_ENERGY_PER_TICK {
                    self.energy -= OVEN_ENERGY_PER_TICK;
                    self.burn_time = 1;
                    powered_this_tick = true;
                } else {
                    self.burn_time_max = 0;
                }
            }
        } else if active_work {
            if self.has_power_upgrade && self.energy >= OVEN_ENERGY_PER_TICK {
                self.energy -= OVEN_ENERGY_PER_TICK;
                self.burn_time = 1;
                self.burn_time_max = 1;
                powered_this_tick = true;
            } else if let Some(fuel_stack) = self.fuel.as_mut() {
                let raw = vanilla_fuel_ticks(&fuel_stack.id);
                if raw > 0 {
                    let scaled = cfg.scaled_fuel_ticks(raw);
                    self.burn_time = scaled;
                    self.burn_time_max = scaled;
                    let is_lava_bucket = fuel_stack.id == "minecraft:lava_bucket";
                    fuel_stack.count -= 1;
                    if fuel_stack.count == 0 {
                        self.fuel = is_lava_bucket.then(|| Stack::new("minecraft:bucket", 1));
                    }
                }
            }
        }

        // 3. Progress all occupied processing slots in parallel when burning.
        let cooking = self.burn_time > 0 || powered_this_tick;
        for i in 0..9 {
            let Some(proc_stack) = self.processing[i].as_ref() else {
                self.cook_time[i] = 0;
                continue;
            };
            if cooking {
                self.cook_time[i] += 1;
                if self.cook_time[i] >= target_cook {
                    let Some(out_id) = oven_smelt_result(&proc_stack.id) else {
                        self.processing[i] = None;
                        self.cook_time[i] = 0;
                        continue;
                    };
                    if can_insert_into_slots(&self.output, out_id, 1) {
                        let _ = insert_into_slots(&mut self.output, out_id, 1);
                        self.processing[i] = None;
                        self.cook_time[i] = 0;
                        completed.push(Stack::new(out_id, 1));
                    } else {
                        self.cook_time[i] = target_cook;
                    }
                }
            } else if self.cook_time[i] > 0 {
                self.cook_time[i] -= 1;
            }
        }

        completed
    }
}

fn can_insert_into_slots(slots: &[Option<Stack>], item_id: &str, count: u32) -> bool {
    let mut left = count;
    for slot in slots {
        match slot {
            None => return true,
            Some(st) if st.id == item_id && st.count < 64 => {
                let room = 64 - st.count;
                if left <= room {
                    return true;
                }
                left -= room;
            }
            _ => {}
        }
    }
    left == 0
}

fn insert_into_slots(slots: &mut [Option<Stack>], item_id: &str, mut count: u32) -> u32 {
    for slot in slots.iter_mut() {
        if count == 0 {
            break;
        }
        if let Some(st) = slot.as_mut()
            && st.id == item_id
            && st.count < 64
        {
            let take = (64 - st.count).min(count);
            st.count += take;
            count -= take;
        }
    }
    for slot in slots.iter_mut() {
        if count == 0 {
            break;
        }
        if slot.is_none() {
            let take = 64.min(count);
            *slot = Some(Stack::new(item_id, take));
            count -= take;
        }
    }
    count
}

// --- Recipe Book Editions, Sorting, and Kitchen Crafting Matcher ---

/// The three Cooking for Blockheads book editions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookEdition {
    NoFilter,
    Recipe,
    Crafting,
}

impl BookEdition {
    pub fn from_item(item_id: &str) -> Option<Self> {
        match strip_mod_ns(item_id) {
            "no_filter_edition" => Some(Self::NoFilter),
            "recipe_book" => Some(Self::Recipe),
            "crafting_book" => Some(Self::Crafting),
            _ => None,
        }
    }

    pub fn allows_direct_craft(self) -> bool {
        self == Self::Crafting
    }

    pub fn filters_by_inventory(self) -> bool {
        matches!(self, Self::Recipe | Self::Crafting)
    }
}

/// Sorting modes matching upstream comparator classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortMode {
    #[default]
    Name,
    Hunger,
    Saturation,
    Favorites,
}

impl SortMode {
    pub fn from_arg(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "name" => Some(Self::Name),
            "hunger" | "nutrition" => Some(Self::Hunger),
            "saturation" | "sat" => Some(Self::Saturation),
            "fav" | "favorite" | "favorites" => Some(Self::Favorites),
            _ => None,
        }
    }
}

/// A single ingredient entry in a kitchen recipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ingredient {
    pub item_id: &'static str,
    pub count: u32,
    pub remainder: Option<&'static str>,
}

/// A food/kitchen recipe known by the Cooking Book.
#[derive(Debug, Clone, PartialEq)]
pub struct KitchenRecipe {
    pub id: &'static str,
    pub display_name: &'static str,
    pub output_id: &'static str,
    pub output_count: u32,
    pub nutrition: u32,
    pub saturation: f32,
    pub requires_oven: bool,
    pub ingredients: &'static [Ingredient],
}

/// Clean-room catalog of vanilla food recipes supported by the Cooking Book.
pub static KITCHEN_RECIPES: &[KitchenRecipe] = &[
    KitchenRecipe {
        id: "minecraft:bread",
        display_name: "Bread",
        output_id: "minecraft:bread",
        output_count: 1,
        nutrition: 5,
        saturation: 6.0,
        requires_oven: false,
        ingredients: &[Ingredient { item_id: "minecraft:wheat", count: 3, remainder: None }],
    },
    KitchenRecipe {
        id: "minecraft:cookie",
        display_name: "Cookie",
        output_id: "minecraft:cookie",
        output_count: 8,
        nutrition: 2,
        saturation: 0.4,
        requires_oven: false,
        ingredients: &[
            Ingredient { item_id: "minecraft:wheat", count: 2, remainder: None },
            Ingredient { item_id: "minecraft:cocoa_beans", count: 1, remainder: None },
        ],
    },
    KitchenRecipe {
        id: "minecraft:cake",
        display_name: "Cake",
        output_id: "minecraft:cake",
        output_count: 1,
        nutrition: 14,
        saturation: 2.8,
        requires_oven: false,
        ingredients: &[
            Ingredient { item_id: "minecraft:milk_bucket", count: 3, remainder: Some("minecraft:bucket") },
            Ingredient { item_id: "minecraft:sugar", count: 2, remainder: None },
            Ingredient { item_id: "minecraft:egg", count: 1, remainder: None },
            Ingredient { item_id: "minecraft:wheat", count: 3, remainder: None },
        ],
    },
    KitchenRecipe {
        id: "minecraft:pumpkin_pie",
        display_name: "Pumpkin Pie",
        output_id: "minecraft:pumpkin_pie",
        output_count: 1,
        nutrition: 8,
        saturation: 4.8,
        requires_oven: false,
        ingredients: &[
            Ingredient { item_id: "minecraft:pumpkin", count: 1, remainder: None },
            Ingredient { item_id: "minecraft:sugar", count: 1, remainder: None },
            Ingredient { item_id: "minecraft:egg", count: 1, remainder: None },
        ],
    },
    KitchenRecipe {
        id: "minecraft:mushroom_stew",
        display_name: "Mushroom Stew",
        output_id: "minecraft:mushroom_stew",
        output_count: 1,
        nutrition: 6,
        saturation: 7.2,
        requires_oven: false,
        ingredients: &[
            Ingredient { item_id: "minecraft:brown_mushroom", count: 1, remainder: None },
            Ingredient { item_id: "minecraft:red_mushroom", count: 1, remainder: None },
            Ingredient { item_id: "minecraft:bowl", count: 1, remainder: None },
        ],
    },
    KitchenRecipe {
        id: "minecraft:beetroot_soup",
        display_name: "Beetroot Soup",
        output_id: "minecraft:beetroot_soup",
        output_count: 1,
        nutrition: 6,
        saturation: 7.2,
        requires_oven: false,
        ingredients: &[
            Ingredient { item_id: "minecraft:beetroot", count: 6, remainder: None },
            Ingredient { item_id: "minecraft:bowl", count: 1, remainder: None },
        ],
    },
    KitchenRecipe {
        id: "minecraft:rabbit_stew",
        display_name: "Rabbit Stew",
        output_id: "minecraft:rabbit_stew",
        output_count: 1,
        nutrition: 10,
        saturation: 12.0,
        requires_oven: false,
        ingredients: &[
            Ingredient { item_id: "minecraft:cooked_rabbit", count: 1, remainder: None },
            Ingredient { item_id: "minecraft:carrot", count: 1, remainder: None },
            Ingredient { item_id: "minecraft:baked_potato", count: 1, remainder: None },
            Ingredient { item_id: "minecraft:brown_mushroom", count: 1, remainder: None },
            Ingredient { item_id: "minecraft:bowl", count: 1, remainder: None },
        ],
    },
    KitchenRecipe {
        id: "minecraft:golden_apple",
        display_name: "Golden Apple",
        output_id: "minecraft:golden_apple",
        output_count: 1,
        nutrition: 4,
        saturation: 9.6,
        requires_oven: false,
        ingredients: &[
            Ingredient { item_id: "minecraft:apple", count: 1, remainder: None },
            Ingredient { item_id: "minecraft:gold_ingot", count: 8, remainder: None },
        ],
    },
    KitchenRecipe {
        id: "minecraft:golden_carrot",
        display_name: "Golden Carrot",
        output_id: "minecraft:golden_carrot",
        output_count: 1,
        nutrition: 6,
        saturation: 14.4,
        requires_oven: false,
        ingredients: &[
            Ingredient { item_id: "minecraft:carrot", count: 1, remainder: None },
            Ingredient { item_id: "minecraft:gold_nugget", count: 8, remainder: None },
        ],
    },
    KitchenRecipe {
        id: "minecraft:sugar",
        display_name: "Sugar",
        output_id: "minecraft:sugar",
        output_count: 1,
        nutrition: 0,
        saturation: 0.0,
        requires_oven: false,
        ingredients: &[Ingredient { item_id: "minecraft:sugar_cane", count: 1, remainder: None }],
    },
    KitchenRecipe {
        id: "minecraft:baked_potato",
        display_name: "Baked Potato",
        output_id: "minecraft:baked_potato",
        output_count: 1,
        nutrition: 5,
        saturation: 6.0,
        requires_oven: true,
        ingredients: &[Ingredient { item_id: "minecraft:potato", count: 1, remainder: None }],
    },
    KitchenRecipe {
        id: "minecraft:cooked_beef",
        display_name: "Steak",
        output_id: "minecraft:cooked_beef",
        output_count: 1,
        nutrition: 8,
        saturation: 12.8,
        requires_oven: true,
        ingredients: &[Ingredient { item_id: "minecraft:beef", count: 1, remainder: None }],
    },
    KitchenRecipe {
        id: "minecraft:cooked_porkchop",
        display_name: "Cooked Porkchop",
        output_id: "minecraft:cooked_porkchop",
        output_count: 1,
        nutrition: 8,
        saturation: 12.8,
        requires_oven: true,
        ingredients: &[Ingredient { item_id: "minecraft:porkchop", count: 1, remainder: None }],
    },
    KitchenRecipe {
        id: "minecraft:cooked_chicken",
        display_name: "Cooked Chicken",
        output_id: "minecraft:cooked_chicken",
        output_count: 1,
        nutrition: 6,
        saturation: 7.2,
        requires_oven: true,
        ingredients: &[Ingredient { item_id: "minecraft:chicken", count: 1, remainder: None }],
    },
    KitchenRecipe {
        id: "minecraft:cooked_mutton",
        display_name: "Cooked Mutton",
        output_id: "minecraft:cooked_mutton",
        output_count: 1,
        nutrition: 6,
        saturation: 9.6,
        requires_oven: true,
        ingredients: &[Ingredient { item_id: "minecraft:mutton", count: 1, remainder: None }],
    },
    KitchenRecipe {
        id: "minecraft:cooked_cod",
        display_name: "Cooked Cod",
        output_id: "minecraft:cooked_cod",
        output_count: 1,
        nutrition: 5,
        saturation: 6.0,
        requires_oven: true,
        ingredients: &[Ingredient { item_id: "minecraft:cod", count: 1, remainder: None }],
    },
    KitchenRecipe {
        id: "minecraft:cooked_salmon",
        display_name: "Cooked Salmon",
        output_id: "minecraft:cooked_salmon",
        output_count: 1,
        nutrition: 6,
        saturation: 9.6,
        requires_oven: true,
        ingredients: &[Ingredient { item_id: "minecraft:salmon", count: 1, remainder: None }],
    },
    KitchenRecipe {
        id: "minecraft:dried_kelp",
        display_name: "Dried Kelp",
        output_id: "minecraft:dried_kelp",
        output_count: 1,
        nutrition: 1,
        saturation: 0.6,
        requires_oven: true,
        ingredients: &[Ingredient { item_id: "minecraft:kelp", count: 1, remainder: None }],
    },
];

/// Snapshot of available ingredients (player inventory + connected kitchen + virtual providers).
#[derive(Debug, Clone, Default)]
pub struct KitchenInventory {
    pub counts: BTreeMap<String, u32>,
    pub has_oven: bool,
    pub has_sink_water: bool,
    pub milk_buckets_virtual: u32,
    pub has_ice_unit: bool,
}

impl KitchenInventory {
    pub fn add(&mut self, item_id: impl Into<String>, count: u32) {
        if count == 0 {
            return;
        }
        *self.counts.entry(item_id.into()).or_insert(0) += count;
    }

    pub fn available(&self, item_id: &str) -> u32 {
        let base = self.counts.get(item_id).copied().unwrap_or(0);
        match item_id {
            "minecraft:water_bucket" if self.has_sink_water => base.saturating_add(64),
            "minecraft:milk_bucket" => base.saturating_add(self.milk_buckets_virtual),
            "minecraft:ice" | "minecraft:snowball" if self.has_ice_unit => base.saturating_add(64),
            _ => base,
        }
    }

    /// Check if `recipe` can be made with the currently available items & appliances.
    pub fn can_craft(&self, recipe: &KitchenRecipe) -> bool {
        if recipe.requires_oven && !self.has_oven {
            return false;
        }
        recipe
            .ingredients
            .iter()
            .all(|ing| self.available(ing.item_id) >= ing.count)
    }

    /// Atomically consume ingredients (preferring virtual providers for water/milk/ice)
    /// and return `(output_stack, remainders)`.
    pub fn consume_for(&mut self, recipe: &KitchenRecipe) -> Option<(Stack, Vec<Stack>)> {
        if !self.can_craft(recipe) {
            return None;
        }
        let mut remainders = Vec::new();
        for ing in recipe.ingredients {
            let mut need = ing.count;
            let mut used_physical = 0;
            if ing.item_id == "minecraft:water_bucket" && self.has_sink_water {
                need = 0;
            } else if ing.item_id == "minecraft:milk_bucket" && self.milk_buckets_virtual > 0 {
                let take = self.milk_buckets_virtual.min(need);
                self.milk_buckets_virtual -= take;
                need -= take;
            } else if (ing.item_id == "minecraft:ice" || ing.item_id == "minecraft:snowball")
                && self.has_ice_unit
            {
                need = 0;
            }
            if need > 0 {
                if let Some(entry) = self.counts.get_mut(ing.item_id) {
                    *entry = entry.saturating_sub(need);
                    used_physical = need;
                    if *entry == 0 {
                        self.counts.remove(ing.item_id);
                    }
                }
            }
            if let Some(rem_id) = ing.remainder
                && used_physical > 0
            {
                remainders.push(Stack::new(rem_id, used_physical));
            }
        }
        Some((Stack::new(recipe.output_id, recipe.output_count), remainders))
    }
}

/// Find a recipe by exact ID or short path (`bread` -> `minecraft:bread`).
pub fn find_recipe(id: &str) -> Option<&'static KitchenRecipe> {
    let norm = if id.contains(':') {
        id.to_string()
    } else {
        format!("minecraft:{id}")
    };
    KITCHEN_RECIPES.iter().find(|r| r.id == norm || r.id == id)
}

/// Filter and sort recipes according to book edition, inventory, favorites, and sort mode.
pub fn list_recipes(
    inv: &KitchenInventory,
    edition: BookEdition,
    sort: SortMode,
    favorites: &BTreeSet<String>,
) -> Vec<&'static KitchenRecipe> {
    let mut out: Vec<&'static KitchenRecipe> = KITCHEN_RECIPES
        .iter()
        .filter(|r| !edition.filters_by_inventory() || inv.can_craft(r))
        .collect();

    out.sort_by(|a, b| match sort {
        SortMode::Name => a.display_name.cmp(b.display_name),
        SortMode::Hunger => b
            .nutrition
            .cmp(&a.nutrition)
            .then_with(|| a.display_name.cmp(b.display_name)),
        SortMode::Saturation => b
            .saturation
            .total_cmp(&a.saturation)
            .then_with(|| a.display_name.cmp(b.display_name)),
        SortMode::Favorites => {
            let fa = favorites.contains(a.id);
            let fb = favorites.contains(b.id);
            fb.cmp(&fa).then_with(|| a.display_name.cmp(b.display_name))
        }
    });
    out
}

/// Parsed `/cfb` command variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CfbCommand {
    Status,
    Kitchen,
    Recipes { all: bool, sort: SortMode },
    Craft(String),
    Favorite(String),
    Favorites,
    Milk,
    Oven,
}

/// Parse a raw `/cfb ...` command string.
pub fn parse_command(raw: &str) -> Option<CfbCommand> {
    let trimmed = raw.trim().strip_prefix('/').unwrap_or(raw.trim());
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.first().copied() != Some("cfb") {
        return None;
    }
    match parts.get(1).copied() {
        None | Some("status") => Some(CfbCommand::Status),
        Some("kitchen") => Some(CfbCommand::Kitchen),
        Some("recipes") => {
            let mut all = false;
            let mut sort = SortMode::Name;
            for arg in &parts[2..] {
                if *arg == "all" {
                    all = true;
                } else if let Some(s) = SortMode::from_arg(arg) {
                    sort = s;
                }
            }
            Some(CfbCommand::Recipes { all, sort })
        }
        Some("craft") => {
            let id = parts.get(2)?;
            Some(CfbCommand::Craft((*id).to_string()))
        }
        Some("favorite") | Some("fav") => {
            let id = parts.get(2)?;
            Some(CfbCommand::Favorite((*id).to_string()))
        }
        Some("favorites") | Some("favs") => Some(CfbCommand::Favorites),
        Some("milk") => Some(CfbCommand::Milk),
        Some("oven") => Some(CfbCommand::Oven),
        _ => None,
    }
}
