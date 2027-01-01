//! Pure domain rules for Easy Villagers (zero Horizon types; unit-tested in `tests/logic`).
//!
//! All timing constants and state-machine rules match Easy Villagers 1.21.1-1.1.49 `ServerConfig`
//! and tile-entity semantics cleanly written from scratch.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "easy_villagers";

/// Item identifier for a carried villager.
pub const VILLAGER_ITEM_ID: &str = "easy_villagers:villager";

/// Data component key stored on `easy_villagers:villager` and chamber items.
pub const VILLAGER_COMPONENT: &str = "easy_villagers:villager_data";

/// Block entity NBT root key for serialized chamber state.
pub const CHAMBER_NBT_KEY: &str = "easy_villagers_state";

// ---- ServerConfig default constants (exact Easy Villagers 1.1.49 values) ----

/// Default ticks for the breeder to produce a baby villager (60s).
pub const DEFAULT_BREEDING_TIME: u64 = 1200;
/// Minimum allowed breeding time in ticks.
pub const MIN_BREEDING_TIME: u64 = 20;

/// Default ticks for converting a zombie villager back into a villager (300s).
pub const DEFAULT_CONVERTING_TIME: u64 = 6000;
/// Minimum allowed converting time in ticks.
pub const MIN_CONVERTING_TIME: u64 = 20;

/// Fixed ticks for zombification start phase.
pub const CONVERTER_ZOMBIFY_TIME: u64 = 60;
/// Fixed ticks between zombification and cure consumption.
pub const CONVERTER_CURE_GAP: u64 = 60;
/// Fixed ticks for finalization after cure finishes.
pub const CONVERTER_FINALIZE_GAP: u64 = 60;

/// Default inverse probability that a crop grows 1 stage every 20 ticks (1 in 10).
pub const DEFAULT_FARM_SPEED: u32 = 10;

/// Default ticks for iron farm to produce a golem's drops (240s).
pub const DEFAULT_GOLEM_SPAWN_TIME: u64 = 4800;
/// Minimum allowed golem spawn time in ticks.
pub const MIN_GOLEM_SPAWN_TIME: u64 = 201;
/// Duration of the golem-kill audio/phase window before drops spawn.
pub const GOLEM_KILL_WINDOW: u64 = 200;

/// Default trader restock range in ticks.
pub const DEFAULT_TRADER_MIN_RESTOCK: u64 = 1200;
pub const DEFAULT_TRADER_MAX_RESTOCK: u64 = 3600;

/// Default auto-trader restock range and per-trade cooldown in ticks.
pub const DEFAULT_AUTO_TRADER_MIN_RESTOCK: u64 = 1200;
pub const DEFAULT_AUTO_TRADER_MAX_RESTOCK: u64 = 3600;
pub const DEFAULT_AUTO_TRADER_COOLDOWN: u64 = 20;

/// Default incubator age multiplier per tick (2x vanilla aging speed).
pub const DEFAULT_INCUBATOR_SPEED: i32 = 2;
pub const MIN_INCUBATOR_SPEED: i32 = 1;
pub const MAX_INCUBATOR_SPEED: i32 = 1024;

/// Standard baby villager starting age in ticks (-20 minutes).
pub const BABY_VILLAGER_AGE: i32 = -24_000;

/// Food points required per breeding cycle (vanilla Villager.FOOD_POINTS sum).
pub const BREED_FOOD_COST: u32 = 24;

/// Maximum crop growth stage for standard vanilla crops (wheat/carrots/potatoes/beetroots).
pub const MAX_CROP_AGE: u8 = 7;

/// Number of villager inventory slots exposed by the inventory viewer.
pub const VILLAGER_INV_SLOTS: usize = 8;
/// Number of armor slots exposed by the inventory viewer.
pub const VILLAGER_ARMOR_SLOTS: usize = 4;

/// Server configuration matching Easy Villagers' `ServerConfig`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub breeding_time: u64,
    pub converting_time: u64,
    pub farm_speed: u32,
    pub golem_spawn_time: u64,
    pub trader_min_restock_time: u64,
    pub trader_max_restock_time: u64,
    pub auto_trader_min_restock_time: u64,
    pub auto_trader_max_restock_time: u64,
    pub auto_trader_cooldown: u64,
    pub incubator_speed: i32,
    pub trade_cycling: bool,
    pub universal_reputation: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            breeding_time: DEFAULT_BREEDING_TIME,
            converting_time: DEFAULT_CONVERTING_TIME,
            farm_speed: DEFAULT_FARM_SPEED,
            golem_spawn_time: DEFAULT_GOLEM_SPAWN_TIME,
            trader_min_restock_time: DEFAULT_TRADER_MIN_RESTOCK,
            trader_max_restock_time: DEFAULT_TRADER_MAX_RESTOCK,
            auto_trader_min_restock_time: DEFAULT_AUTO_TRADER_MIN_RESTOCK,
            auto_trader_max_restock_time: DEFAULT_AUTO_TRADER_MAX_RESTOCK,
            auto_trader_cooldown: DEFAULT_AUTO_TRADER_COOLDOWN,
            incubator_speed: DEFAULT_INCUBATOR_SPEED,
            trade_cycling: true,
            universal_reputation: true,
        }
    }
}

impl Config {
    /// Clamp values into the upstream `ServerConfig` valid ranges.
    pub fn clamped(mut self) -> Self {
        self.breeding_time = self.breeding_time.max(MIN_BREEDING_TIME);
        self.converting_time = self.converting_time.max(MIN_CONVERTING_TIME);
        self.farm_speed = self.farm_speed.max(1);
        self.golem_spawn_time = self.golem_spawn_time.max(MIN_GOLEM_SPAWN_TIME);
        self.trader_min_restock_time = self.trader_min_restock_time.max(1);
        self.trader_max_restock_time = self.trader_max_restock_time.max(self.trader_min_restock_time + 1);
        self.auto_trader_min_restock_time = self.auto_trader_min_restock_time.max(1);
        self.auto_trader_max_restock_time = self
            .auto_trader_max_restock_time
            .max(self.auto_trader_min_restock_time + 1);
        self.auto_trader_cooldown = self.auto_trader_cooldown.max(1);
        self.incubator_speed = self.incubator_speed.clamp(MIN_INCUBATOR_SPEED, MAX_INCUBATOR_SPEED);
        self
    }

    pub fn converter_zombify_time(&self) -> u64 {
        CONVERTER_ZOMBIFY_TIME
    }

    pub fn converter_cure_time(&self) -> u64 {
        CONVERTER_ZOMBIFY_TIME + CONVERTER_CURE_GAP
    }

    pub fn converter_convert_time(&self) -> u64 {
        self.converter_cure_time() + self.converting_time
    }

    pub fn converter_finalize_time(&self) -> u64 {
        self.converter_convert_time() + CONVERTER_FINALIZE_GAP
    }

    pub fn iron_farm_spawn_phase(&self) -> u64 {
        self.golem_spawn_time.saturating_sub(GOLEM_KILL_WINDOW)
    }

    pub fn iron_farm_kill_phase(&self) -> u64 {
        self.iron_farm_spawn_phase() + GOLEM_KILL_WINDOW
    }
}

/// Validates a namespaced or bare lowercase identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Normalizes a villager profession ID (bare names get `minecraft:`).
pub fn normalize_profession(prof: &str) -> String {
    let trimmed = prof.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return "minecraft:none".to_string();
    }
    if trimmed.contains(':') {
        trimmed
    } else {
        format!("minecraft:{trimmed}")
    }
}

/// Deterministic xorshift64 RNG for repeatable simulation and testing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self { state: if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed } }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    pub fn next_range(&mut self, upper_exclusive: u64) -> u64 {
        if upper_exclusive <= 1 {
            0
        } else {
            self.next_u64() % upper_exclusive
        }
    }

    pub fn next_inclusive(&mut self, low: u64, high: u64) -> u64 {
        if high <= low {
            low
        } else {
            low + self.next_range(high - low + 1)
        }
    }
}

/// All 8 Easy Villagers chamber blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockKind {
    Trader,
    AutoTrader,
    Farmer,
    Breeder,
    Converter,
    IronFarm,
    Incubator,
    InventoryViewer,
}

impl BlockKind {
    pub const ALL: [BlockKind; 8] = [
        BlockKind::Trader,
        BlockKind::AutoTrader,
        BlockKind::Farmer,
        BlockKind::Breeder,
        BlockKind::Converter,
        BlockKind::IronFarm,
        BlockKind::Incubator,
        BlockKind::InventoryViewer,
    ];

    pub fn short_id(self) -> &'static str {
        match self {
            BlockKind::Trader => "trader",
            BlockKind::AutoTrader => "auto_trader",
            BlockKind::Farmer => "farmer",
            BlockKind::Breeder => "breeder",
            BlockKind::Converter => "converter",
            BlockKind::IronFarm => "iron_farm",
            BlockKind::Incubator => "incubator",
            BlockKind::InventoryViewer => "inventory_viewer",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            BlockKind::Trader => "easy_villagers:trader",
            BlockKind::AutoTrader => "easy_villagers:auto_trader",
            BlockKind::Farmer => "easy_villagers:farmer",
            BlockKind::Breeder => "easy_villagers:breeder",
            BlockKind::Converter => "easy_villagers:converter",
            BlockKind::IronFarm => "easy_villagers:iron_farm",
            BlockKind::Incubator => "easy_villagers:incubator",
            BlockKind::InventoryViewer => "easy_villagers:inventory_viewer",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            BlockKind::Trader => "Trader",
            BlockKind::AutoTrader => "Auto Trader",
            BlockKind::Farmer => "Farmer",
            BlockKind::Breeder => "Breeder",
            BlockKind::Converter => "Converter",
            BlockKind::IronFarm => "Iron Farm",
            BlockKind::Incubator => "Incubator",
            BlockKind::InventoryViewer => "Inventory Viewer",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        let short = id.strip_prefix("easy_villagers:").unwrap_or(id);
        match short {
            "trader" => Some(BlockKind::Trader),
            "auto_trader" => Some(BlockKind::AutoTrader),
            "farmer" => Some(BlockKind::Farmer),
            "breeder" => Some(BlockKind::Breeder),
            "converter" => Some(BlockKind::Converter),
            "iron_farm" => Some(BlockKind::IronFarm),
            "incubator" => Some(BlockKind::Incubator),
            "inventory_viewer" => Some(BlockKind::InventoryViewer),
            _ => None,
        }
    }

    pub fn is_craftable(self) -> bool {
        self != BlockKind::InventoryViewer
    }
}

/// Simple item stack independent of Horizon types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimpleStack {
    pub id: String,
    pub count: u32,
}

impl SimpleStack {
    pub fn new(id: impl Into<String>, count: u32) -> Self {
        Self { id: id.into(), count }
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0 || self.id.is_empty()
    }
}

/// Merge `item` into a bounded slot list (stack size 64). Returns leftover count.
pub fn insert_stack(slots: &mut Vec<SimpleStack>, id: &str, mut count: u32, max_slots: usize) -> u32 {
    if count == 0 || id.is_empty() {
        return 0;
    }
    const MAX_STACK: u32 = 64;
    for slot in slots.iter_mut() {
        if slot.id == id && slot.count < MAX_STACK {
            let add = (MAX_STACK - slot.count).min(count);
            slot.count += add;
            count -= add;
            if count == 0 {
                return 0;
            }
        }
    }
    while count > 0 && slots.len() < max_slots {
        let add = MAX_STACK.min(count);
        slots.push(SimpleStack::new(id, add));
        count -= add;
    }
    count
}

/// Check how many of `id` exist across `slots`.
pub fn count_item(slots: &[SimpleStack], id: &str) -> u32 {
    slots.iter().filter(|s| s.id == id).map(|s| s.count).sum()
}

/// Remove up to `needed` of `id` from `slots`. Returns whether full amount was removed.
pub fn consume_item(slots: &mut Vec<SimpleStack>, id: &str, needed: u32) -> bool {
    if count_item(slots, id) < needed {
        return false;
    }
    let mut rem = needed;
    for slot in slots.iter_mut() {
        if slot.id == id && rem > 0 {
            let take = slot.count.min(rem);
            slot.count -= take;
            rem -= take;
        }
    }
    slots.retain(|s| !s.is_empty());
    true
}

/// Check whether `count` of `id` can fit into `slots` (max `max_slots`, stack cap 64).
pub fn can_fit(slots: &[SimpleStack], id: &str, count: u32, max_slots: usize) -> bool {
    const MAX_STACK: u32 = 64;
    let existing_space: u32 = slots
        .iter()
        .filter(|s| s.id == id)
        .map(|s| MAX_STACK.saturating_sub(s.count))
        .sum();
    let empty_slots = max_slots.saturating_sub(slots.len()) as u32;
    existing_space + empty_slots * MAX_STACK >= count
}

/// Compact serialized data for a captured villager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VillagerInfo {
    pub profession: String,
    pub villager_type: String,
    pub level: i32,
    pub xp: i32,
    /// Negative values mean baby (`-24000` is newborn), `>= 0` means adult.
    pub age: i32,
    /// Number of times cured inside a converter (drives reputation discount).
    pub cured_count: u32,
    /// Trade generation seed (incremented by trade cycling when `xp == 0`).
    pub trade_seed: u64,
    /// Optional custom name.
    pub custom_name: Option<String>,
}

impl Default for VillagerInfo {
    fn default() -> Self {
        Self {
            profession: "minecraft:none".to_string(),
            villager_type: "minecraft:plains".to_string(),
            level: 1,
            xp: 0,
            age: 0,
            cured_count: 0,
            trade_seed: 1,
            custom_name: None,
        }
    }
}

impl VillagerInfo {
    pub fn adult(profession: &str) -> Self {
        Self { profession: normalize_profession(profession), ..Self::default() }
    }

    pub fn baby() -> Self {
        Self { age: BABY_VILLAGER_AGE, ..Self::default() }
    }

    pub fn is_baby(&self) -> bool {
        self.age < 0
    }

    pub fn is_locked_profession(&self) -> bool {
        self.xp > 0
    }

    pub fn short_profession(&self) -> &str {
        self.profession.strip_prefix("minecraft:").unwrap_or(&self.profession)
    }

    /// Advance age by `ticks` toward adulthood (0). Returns true when transitioning baby -> adult.
    pub fn advance_age(&mut self, ticks: i32) -> bool {
        if self.age < 0 && ticks > 0 {
            let was_baby = true;
            self.age = self.age.saturating_add(ticks).min(0);
            was_baby && self.age == 0
        } else {
            false
        }
    }

    /// Display label suitable for chat status and tooltips.
    pub fn label(&self) -> String {
        let base = if let Some(name) = &self.custom_name {
            name.clone()
        } else if self.is_baby() {
            "Baby Villager".to_string()
        } else {
            format!("{} (Lv.{})", title_case(self.short_profession()), self.level)
        };
        if self.cured_count > 0 {
            format!("{base} [cured x{}]", self.cured_count)
        } else {
            base
        }
    }

    /// Deterministic compact encoding (zero external serde deps).
    pub fn encode_compact(&self) -> String {
        let name = self.custom_name.as_deref().unwrap_or("").replace('|', " ");
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}",
            self.profession, self.villager_type, self.level, self.xp, self.age, self.cured_count, self.trade_seed, name
        )
    }

    /// Decode output of [`VillagerInfo::encode_compact`].
    pub fn decode_compact(s: &str) -> Option<Self> {
        let mut parts = s.splitn(8, '|');
        let profession = normalize_profession(parts.next()?);
        let villager_type = parts.next()?.to_string();
        let level = parts.next()?.parse().ok()?;
        let xp = parts.next()?.parse().ok()?;
        let age = parts.next()?.parse().ok()?;
        let cured_count = parts.next()?.parse().ok()?;
        let trade_seed = parts.next()?.parse().ok()?;
        let raw_name = parts.next().unwrap_or("");
        let custom_name = (!raw_name.is_empty()).then(|| raw_name.to_string());
        Some(Self { profession, villager_type, level, xp, age, cured_count, trade_seed, custom_name })
    }
}

fn title_case(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => "None".to_string(),
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
    }
}

/// Vanilla `Villager.FOOD_POINTS` mapping.
pub fn food_points(item_id: &str) -> u32 {
    match item_id {
        "minecraft:bread" => 4,
        "minecraft:carrot" | "minecraft:potato" | "minecraft:beetroot" => 1,
        _ => 0,
    }
}

/// Total food value across a stack slice.
pub fn total_food_points(food: &[SimpleStack]) -> u32 {
    food.iter().map(|s| food_points(&s.id) * s.count).sum()
}

/// Consume `needed` food points from `food`. Returns true if satisfied.
pub fn consume_food_points(food: &mut Vec<SimpleStack>, mut needed: u32) -> bool {
    if total_food_points(food) < needed {
        return false;
    }
    // Consume smaller food items first or in order — deterministic.
    for slot in food.iter_mut() {
        let pts = food_points(&slot.id);
        if pts == 0 || slot.count == 0 || needed == 0 {
            continue;
        }
        let max_take = needed.div_ceil(pts).min(slot.count);
        slot.count -= max_take;
        needed = needed.saturating_sub(max_take * pts);
    }
    food.retain(|s| !s.is_empty());
    true
}

/// Supported crop kinds inside the Easy Villagers Farmer chamber.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CropKind {
    Wheat,
    Carrot,
    Potato,
    Beetroot,
}

impl CropKind {
    pub fn from_item(item_id: &str) -> Option<Self> {
        match item_id {
            "minecraft:wheat_seeds" | "minecraft:wheat" => Some(CropKind::Wheat),
            "minecraft:carrot" => Some(CropKind::Carrot),
            "minecraft:potato" => Some(CropKind::Potato),
            "minecraft:beetroot_seeds" | "minecraft:beetroot" => Some(CropKind::Beetroot),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            CropKind::Wheat => "wheat",
            CropKind::Carrot => "carrot",
            CropKind::Potato => "potato",
            CropKind::Beetroot => "beetroot",
        }
    }

    pub fn max_age(self) -> u8 {
        match self {
            CropKind::Beetroot => 3,
            _ => MAX_CROP_AGE,
        }
    }

    /// Harvest yields matching vanilla crop drops (replanting consumes 1 seed/crop implicitly).
    pub fn harvest_drops(self, rng: &mut Rng) -> Vec<SimpleStack> {
        match self {
            CropKind::Wheat => vec![
                SimpleStack::new("minecraft:wheat", 1),
                SimpleStack::new("minecraft:wheat_seeds", rng.next_inclusive(0, 3) as u32),
            ],
            CropKind::Carrot => vec![SimpleStack::new("minecraft:carrot", rng.next_inclusive(1, 4) as u32)],
            CropKind::Potato => {
                let mut out = vec![SimpleStack::new("minecraft:potato", rng.next_inclusive(1, 4) as u32)];
                if rng.next_range(50) == 0 {
                    out.push(SimpleStack::new("minecraft:poisonous_potato", 1));
                }
                out
            }
            CropKind::Beetroot => vec![
                SimpleStack::new("minecraft:beetroot", 1),
                SimpleStack::new("minecraft:beetroot_seeds", rng.next_inclusive(0, 3) as u32),
            ],
        }
    }
}

/// Vanilla workstation block -> villager profession mapping.
pub fn workstation_profession(block_id: &str) -> Option<&'static str> {
    match block_id {
        "minecraft:lectern" => Some("minecraft:librarian"),
        "minecraft:blast_furnace" => Some("minecraft:armorer"),
        "minecraft:smoker" => Some("minecraft:butcher"),
        "minecraft:cartography_table" => Some("minecraft:cartographer"),
        "minecraft:brewing_stand" => Some("minecraft:cleric"),
        "minecraft:composter" => Some("minecraft:farmer"),
        "minecraft:barrel" => Some("minecraft:fisherman"),
        "minecraft:fletching_table" => Some("minecraft:fletcher"),
        "minecraft:cauldron" | "minecraft:water_cauldron" => Some("minecraft:leatherworker"),
        "minecraft:stonecutter" => Some("minecraft:mason"),
        "minecraft:loom" => Some("minecraft:shepherd"),
        "minecraft:smithing_table" => Some("minecraft:toolsmith"),
        "minecraft:grindstone" => Some("minecraft:weaponsmith"),
        _ => None,
    }
}

/// Simple trade offer produced by a villager profession.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TradeOffer {
    pub buy_item: String,
    pub buy_count: u32,
    pub sell_item: String,
    pub sell_count: u32,
    pub max_uses: u32,
    pub uses: u32,
    pub xp_reward: i32,
}

impl TradeOffer {
    pub fn new(buy_item: &str, buy_count: u32, sell_item: &str, sell_count: u32, max_uses: u32, xp_reward: i32) -> Self {
        Self {
            buy_item: buy_item.to_string(),
            buy_count,
            sell_item: sell_item.to_string(),
            sell_count,
            max_uses,
            uses: 0,
            xp_reward,
        }
    }

    pub fn is_exhausted(&self) -> bool {
        self.uses >= self.max_uses
    }

    /// Apply cured-villager reputation discount (minimum cost 1, matching vanilla capping).
    pub fn effective_buy_count(&self, cured_count: u32) -> u32 {
        let discount = cured_count.min(5) * 5;
        self.buy_count.saturating_sub(discount).max(1)
    }

    pub fn restock(&mut self) {
        self.uses = 0;
    }
}

/// Deterministic trade catalog for a villager profession + seed.
pub fn trades_for(profession: &str, seed: u64) -> Vec<TradeOffer> {
    let mut rng = Rng::new(seed ^ 0x51a7_c0de);
    match normalize_profession(profession).as_str() {
        "minecraft:farmer" => {
            let crops = [
                ("minecraft:wheat", 20),
                ("minecraft:carrot", 22),
                ("minecraft:potato", 26),
                ("minecraft:beetroot", 15),
            ];
            let (crop, count) = crops[rng.next_range(crops.len() as u64) as usize];
            vec![
                TradeOffer::new(crop, count, "minecraft:emerald", 1, 16, 2),
                TradeOffer::new("minecraft:emerald", 1, "minecraft:bread", 6, 16, 1),
            ]
        }
        "minecraft:librarian" => vec![
            TradeOffer::new("minecraft:paper", 24, "minecraft:emerald", 1, 16, 2),
            TradeOffer::new(
                "minecraft:emerald",
                rng.next_inclusive(8, 24) as u32,
                "minecraft:book",
                1,
                12,
                1,
            ),
        ],
        "minecraft:fletcher" => vec![
            TradeOffer::new("minecraft:stick", 32, "minecraft:emerald", 1, 16, 2),
            TradeOffer::new("minecraft:emerald", 1, "minecraft:arrow", 16, 12, 1),
        ],
        "minecraft:armorer" | "minecraft:toolsmith" | "minecraft:weaponsmith" => vec![
            TradeOffer::new("minecraft:coal", 15, "minecraft:emerald", 1, 16, 2),
            TradeOffer::new("minecraft:iron_ingot", 4, "minecraft:emerald", 1, 12, 10),
        ],
        "minecraft:cleric" => vec![
            TradeOffer::new("minecraft:rotten_flesh", 32, "minecraft:emerald", 1, 16, 2),
            TradeOffer::new("minecraft:emerald", 1, "minecraft:redstone", 2, 12, 1),
        ],
        "minecraft:butcher" => vec![
            TradeOffer::new("minecraft:chicken", 14, "minecraft:emerald", 1, 16, 2),
            TradeOffer::new("minecraft:emerald", 1, "minecraft:cooked_porkchop", 5, 16, 1),
        ],
        "minecraft:fisherman" => vec![
            TradeOffer::new("minecraft:string", 20, "minecraft:emerald", 1, 16, 2),
            TradeOffer::new("minecraft:emerald", 3, "minecraft:cod_bucket", 1, 16, 1),
        ],
        "minecraft:cartographer" => vec![
            TradeOffer::new("minecraft:paper", 24, "minecraft:emerald", 1, 16, 2),
            TradeOffer::new("minecraft:emerald", 7, "minecraft:map", 1, 12, 1),
        ],
        "minecraft:leatherworker" => vec![
            TradeOffer::new("minecraft:leather", 6, "minecraft:emerald", 1, 16, 2),
            TradeOffer::new("minecraft:emerald", 3, "minecraft:leather_chestplate", 1, 12, 1),
        ],
        "minecraft:mason" => vec![
            TradeOffer::new("minecraft:clay_ball", 10, "minecraft:emerald", 1, 16, 2),
            TradeOffer::new("minecraft:emerald", 1, "minecraft:brick", 10, 16, 1),
        ],
        "minecraft:shepherd" => vec![
            TradeOffer::new("minecraft:white_wool", 18, "minecraft:emerald", 1, 16, 2),
            TradeOffer::new("minecraft:emerald", 2, "minecraft:shears", 1, 12, 1),
        ],
        _ => Vec::new(),
    }
}

/// Checks whether an item ID represents a weakness potion catalyst for the Converter.
pub fn is_weakness_item(item_id: &str) -> bool {
    matches!(
        item_id,
        "minecraft:splash_potion" | "minecraft:potion" | "minecraft:lingering_potion"
    )
}

// ---- Chamber State Machines ----

/// Output event produced by ticking a chamber.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChamberEvent {
    None,
    Changed,
    ProducedBaby,
    Converted,
    Harvested { count: u32 },
    GolemDrops { iron: u32, poppy: u32 },
    Matured,
    Traded { sold: String, count: u32 },
    Restocked,
}

/// Converter lifecycle phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConverterPhase {
    Idle,
    Zombifying,
    WaitingForCure,
    Converting,
    Finalizing,
    Done,
}

impl ConverterPhase {
    pub fn label(self) -> &'static str {
        match self {
            ConverterPhase::Idle => "idle",
            ConverterPhase::Zombifying => "zombifying",
            ConverterPhase::WaitingForCure => "waiting_for_cure",
            ConverterPhase::Converting => "converting",
            ConverterPhase::Finalizing => "finalizing",
            ConverterPhase::Done => "done",
        }
    }
}

/// Iron farm lifecycle phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IronFarmPhase {
    Idle,
    Waiting,
    Spawning,
    Killing,
}

impl IronFarmPhase {
    pub fn label(self) -> &'static str {
        match self {
            IronFarmPhase::Idle => "idle",
            IronFarmPhase::Waiting => "waiting",
            IronFarmPhase::Spawning => "spawning",
            IronFarmPhase::Killing => "killing",
        }
    }
}

/// Breeder chamber state machine.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BreederState {
    pub villager1: Option<VillagerInfo>,
    pub villager2: Option<VillagerInfo>,
    pub food: Vec<SimpleStack>,
    pub output_babies: Vec<VillagerInfo>,
    pub timer: u64,
}

impl BreederState {
    pub const MAX_FOOD_SLOTS: usize = 4;
    pub const MAX_OUTPUT_BABIES: usize = 4;

    pub fn has_two_adults(&self) -> bool {
        self.villager1.as_ref().is_some_and(|v| !v.is_baby())
            && self.villager2.as_ref().is_some_and(|v| !v.is_baby())
    }

    pub fn can_breed(&self) -> bool {
        self.has_two_adults()
            && self.output_babies.len() < Self::MAX_OUTPUT_BABIES
            && total_food_points(&self.food) >= BREED_FOOD_COST
    }

    pub fn insert_villager(&mut self, v: VillagerInfo) -> Option<VillagerInfo> {
        if self.villager1.is_none() {
            self.villager1 = Some(v);
            None
        } else if self.villager2.is_none() {
            self.villager2 = Some(v);
            None
        } else {
            Some(v)
        }
    }

    pub fn remove_villager(&mut self) -> Option<VillagerInfo> {
        if let Some(v) = self.villager2.take() {
            self.timer = 0;
            Some(v)
        } else if let Some(v) = self.villager1.take() {
            self.timer = 0;
            Some(v)
        } else {
            None
        }
    }

    pub fn tick(&mut self, cfg: &Config) -> ChamberEvent {
        let mut changed = false;
        if let Some(v) = self.villager1.as_mut() {
            changed |= v.advance_age(1);
        }
        if let Some(v) = self.villager2.as_mut() {
            changed |= v.advance_age(1);
        }
        if self.can_breed() {
            self.timer += 1;
            if self.timer >= cfg.breeding_time {
                self.timer = 0;
                if consume_food_points(&mut self.food, BREED_FOOD_COST) {
                    self.output_babies.push(VillagerInfo::baby());
                    return ChamberEvent::ProducedBaby;
                }
            }
            ChamberEvent::Changed
        } else {
            if self.timer != 0 {
                self.timer = 0;
                changed = true;
            }
            if changed {
                ChamberEvent::Changed
            } else {
                ChamberEvent::None
            }
        }
    }
}

/// Converter chamber state machine (zombify -> cure with golden apple + weakness -> convert -> finalize).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConverterState {
    pub villager: Option<VillagerInfo>,
    pub has_golden_apple: bool,
    pub has_weakness_potion: bool,
    pub output: Option<VillagerInfo>,
    pub timer: u64,
}

impl ConverterState {
    pub fn phase(&self, cfg: &Config) -> ConverterPhase {
        if self.output.is_some() {
            return ConverterPhase::Done;
        }
        if self.villager.is_none() {
            return ConverterPhase::Idle;
        }
        if self.timer < cfg.converter_zombify_time() {
            ConverterPhase::Zombifying
        } else if self.timer < cfg.converter_cure_time() {
            ConverterPhase::WaitingForCure
        } else if self.timer < cfg.converter_convert_time() {
            ConverterPhase::Converting
        } else {
            ConverterPhase::Finalizing
        }
    }

    pub fn tick(&mut self, cfg: &Config) -> ChamberEvent {
        if self.villager.is_none() || self.output.is_some() {
            if self.timer != 0 {
                self.timer = 0;
                return ChamberEvent::Changed;
            }
            return ChamberEvent::None;
        }
        let zombify = cfg.converter_zombify_time();
        let cure = cfg.converter_cure_time();
        let convert = cfg.converter_convert_time();
        let finalize = cfg.converter_finalize_time();

        // Pause just before cure threshold until golden apple + weakness potion are supplied.
        if self.timer == cure.saturating_sub(1) && !(self.has_golden_apple && self.has_weakness_potion) {
            return ChamberEvent::None;
        }
        if self.timer == cure.saturating_sub(1) {
            self.has_golden_apple = false;
            self.has_weakness_potion = false;
        }
        self.timer += 1;
        if self.timer >= finalize {
            if let Some(mut v) = self.villager.take() {
                v.cured_count = v.cured_count.saturating_add(1);
                self.output = Some(v);
            }
            self.timer = 0;
            return ChamberEvent::Converted;
        }
        if self.timer == zombify || self.timer == cure || self.timer == convert || self.timer % 20 == 0 {
            ChamberEvent::Changed
        } else {
            ChamberEvent::None
        }
    }
}

/// Farmer chamber state machine.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FarmerState {
    pub villager: Option<VillagerInfo>,
    pub crop: Option<CropKind>,
    pub crop_age: u8,
    pub output: Vec<SimpleStack>,
}

impl FarmerState {
    pub const MAX_OUTPUT_SLOTS: usize = 4;

    pub fn set_crop(&mut self, crop: CropKind) {
        self.crop = Some(crop);
        self.crop_age = 0;
    }

    pub fn tick(&mut self, game_time: u64, cfg: &Config, rng: &mut Rng) -> ChamberEvent {
        let mut changed = false;
        if let Some(v) = self.villager.as_mut() {
            changed |= v.advance_age(1);
        }
        if game_time % 20 != 0 {
            return if changed { ChamberEvent::Changed } else { ChamberEvent::None };
        }
        if rng.next_range(cfg.farm_speed.max(1) as u64) != 0 {
            return if changed { ChamberEvent::Changed } else { ChamberEvent::None };
        }
        let Some(crop) = self.crop else {
            return if changed { ChamberEvent::Changed } else { ChamberEvent::None };
        };
        if self.crop_age < crop.max_age() {
            self.crop_age += 1;
            return ChamberEvent::Changed;
        }
        // Mature crop: harvest only if an adult villager is inside.
        let has_adult = self.villager.as_ref().is_some_and(|v| !v.is_baby());
        if !has_adult {
            return if changed { ChamberEvent::Changed } else { ChamberEvent::None };
        }
        let drops = crop.harvest_drops(rng);
        let mut total = 0u32;
        for d in drops {
            if d.count > 0 {
                let leftover = insert_stack(&mut self.output, &d.id, d.count, Self::MAX_OUTPUT_SLOTS);
                total += d.count - leftover;
            }
        }
        self.crop_age = 0;
        ChamberEvent::Harvested { count: total }
    }
}

/// Iron farm chamber state machine.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IronFarmState {
    pub villager: Option<VillagerInfo>,
    pub timer: u64,
    pub output: Vec<SimpleStack>,
}

impl IronFarmState {
    pub const MAX_OUTPUT_SLOTS: usize = 4;

    pub fn phase(&self, cfg: &Config) -> IronFarmPhase {
        if self.villager.is_none() {
            IronFarmPhase::Idle
        } else if self.timer < cfg.iron_farm_spawn_phase() {
            IronFarmPhase::Waiting
        } else if self.timer == cfg.iron_farm_spawn_phase() {
            IronFarmPhase::Spawning
        } else {
            IronFarmPhase::Killing
        }
    }

    pub fn tick(&mut self, cfg: &Config, rng: &mut Rng) -> ChamberEvent {
        if let Some(v) = self.villager.as_mut() {
            let _ = v.advance_age(1);
        } else {
            if self.timer != 0 {
                self.timer = 0;
                return ChamberEvent::Changed;
            }
            return ChamberEvent::None;
        }
        self.timer += 1;
        if self.timer >= cfg.iron_farm_kill_phase() {
            let iron = rng.next_inclusive(3, 5) as u32;
            let poppy = rng.next_inclusive(0, 2) as u32;
            insert_stack(&mut self.output, "minecraft:iron_ingot", iron, Self::MAX_OUTPUT_SLOTS);
            if poppy > 0 {
                insert_stack(&mut self.output, "minecraft:poppy", poppy, Self::MAX_OUTPUT_SLOTS);
            }
            self.timer = 0;
            ChamberEvent::GolemDrops { iron, poppy }
        } else if self.timer == cfg.iron_farm_spawn_phase() || self.timer % 20 == 0 {
            ChamberEvent::Changed
        } else {
            ChamberEvent::None
        }
    }
}

/// Incubator chamber state machine (accelerates baby villagers to adult).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IncubatorState {
    pub input: Vec<VillagerInfo>,
    pub active: Option<VillagerInfo>,
    pub output: Vec<VillagerInfo>,
}

impl IncubatorState {
    pub const MAX_QUEUE: usize = 4;

    pub fn insert_villager(&mut self, v: VillagerInfo) -> Option<VillagerInfo> {
        if !v.is_baby() {
            if self.output.len() < Self::MAX_QUEUE {
                self.output.push(v);
                None
            } else {
                Some(v)
            }
        } else if self.active.is_none() {
            self.active = Some(v);
            None
        } else if self.input.len() < Self::MAX_QUEUE {
            self.input.push(v);
            None
        } else {
            Some(v)
        }
    }

    pub fn tick(&mut self, game_time: u64, cfg: &Config) -> ChamberEvent {
        if self.active.is_none() && !self.input.is_empty() && self.output.len() < Self::MAX_QUEUE {
            self.active = Some(self.input.remove(0));
            return ChamberEvent::Changed;
        }
        if game_time % 20 != 0 {
            return ChamberEvent::None;
        }
        let Some(v) = self.active.as_mut() else {
            return ChamberEvent::None;
        };
        let matured = v.advance_age(20 * cfg.incubator_speed);
        if matured || !v.is_baby() {
            if self.output.len() < Self::MAX_QUEUE {
                let adult = self.active.take().unwrap();
                self.output.push(adult);
                return ChamberEvent::Matured;
            }
        }
        ChamberEvent::Changed
    }
}

/// Trader chamber state machine (single villager + workstation + trade cycling/restock).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TraderState {
    pub villager: Option<VillagerInfo>,
    pub workstation: Option<String>,
    pub offers: Vec<TradeOffer>,
    pub restock_timer: u64,
    pub next_restock_at: u64,
}

impl TraderState {
    pub fn set_workstation(&mut self, block_id: &str) -> bool {
        let Some(prof) = workstation_profession(block_id) else {
            return false;
        };
        self.workstation = Some(block_id.to_string());
        if let Some(v) = self.villager.as_mut() {
            if !v.is_locked_profession() && !v.is_baby() {
                v.profession = prof.to_string();
                self.refresh_offers();
            }
        }
        true
    }

    pub fn insert_villager(&mut self, mut v: VillagerInfo) -> Option<VillagerInfo> {
        if self.villager.is_some() {
            return Some(v);
        }
        if !v.is_locked_profession() && !v.is_baby() {
            if let Some(ws) = &self.workstation {
                if let Some(prof) = workstation_profession(ws) {
                    v.profession = prof.to_string();
                }
            }
        }
        self.villager = Some(v);
        self.refresh_offers();
        None
    }

    pub fn refresh_offers(&mut self) {
        if let Some(v) = &self.villager {
            if !v.is_baby() {
                self.offers = trades_for(&v.profession, v.trade_seed);
                return;
            }
        }
        self.offers.clear();
    }

    /// Cycle trades if config allows and villager has 0 XP.
    pub fn cycle_trades(&mut self, cfg: &Config) -> bool {
        if !cfg.trade_cycling {
            return false;
        }
        let Some(v) = self.villager.as_mut() else {
            return false;
        };
        if v.is_locked_profession() || v.is_baby() || v.short_profession() == "none" {
            return false;
        }
        v.trade_seed = v.trade_seed.wrapping_add(1).max(1);
        self.offers = trades_for(&v.profession, v.trade_seed);
        true
    }

    pub fn tick_restock(&mut self, min_restock: u64, max_restock: u64, rng: &mut Rng) -> ChamberEvent {
        let Some(v) = self.villager.as_mut() else {
            return ChamberEvent::None;
        };
        let _ = v.advance_age(1);
        if self.offers.is_empty() || !self.offers.iter().any(|o| o.uses > 0) {
            return ChamberEvent::None;
        }
        if self.next_restock_at == 0 {
            self.next_restock_at = rng.next_inclusive(min_restock, max_restock);
        }
        self.restock_timer += 1;
        if self.restock_timer >= self.next_restock_at {
            for offer in &mut self.offers {
                offer.restock();
            }
            self.restock_timer = 0;
            self.next_restock_at = rng.next_inclusive(min_restock, max_restock);
            ChamberEvent::Restocked
        } else {
            ChamberEvent::None
        }
    }
}

/// Auto-trader chamber state machine.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoTraderState {
    pub trader: TraderState,
    pub trade_index: usize,
    pub input: Vec<SimpleStack>,
    pub output: Vec<SimpleStack>,
}

impl AutoTraderState {
    pub const MAX_INPUT_SLOTS: usize = 4;
    pub const MAX_OUTPUT_SLOTS: usize = 4;

    pub fn next_trade(&mut self) {
        if !self.trader.offers.is_empty() {
            self.trade_index = (self.trade_index + 1) % self.trader.offers.len();
        }
    }

    pub fn prev_trade(&mut self) {
        let len = self.trader.offers.len();
        if len > 0 {
            self.trade_index = if self.trade_index == 0 { len - 1 } else { self.trade_index - 1 };
        }
    }

    pub fn tick(&mut self, game_time: u64, cfg: &Config, rng: &mut Rng) -> ChamberEvent {
        let restock = self.trader.tick_restock(
            cfg.auto_trader_min_restock_time,
            cfg.auto_trader_max_restock_time,
            rng,
        );
        if game_time % cfg.auto_trader_cooldown != 0 {
            return restock;
        }
        let cured = match self.trader.villager.as_ref() {
            Some(v) if !v.is_baby() => v.cured_count,
            _ => return restock,
        };
        if self.trader.offers.is_empty() {
            return restock;
        }
        let idx = self.trade_index % self.trader.offers.len();
        let offer = &mut self.trader.offers[idx];
        if offer.is_exhausted() {
            return restock;
        }
        let cost = offer.effective_buy_count(cured);
        if count_item(&self.input, &offer.buy_item) < cost {
            return restock;
        }
        if !can_fit(&self.output, &offer.sell_item, offer.sell_count, Self::MAX_OUTPUT_SLOTS) {
            return restock;
        }
        consume_item(&mut self.input, &offer.buy_item, cost);
        insert_stack(&mut self.output, &offer.sell_item, offer.sell_count, Self::MAX_OUTPUT_SLOTS);
        offer.uses += 1;
        let sold = offer.sell_item.clone();
        let count = offer.sell_count;
        if let Some(v) = self.trader.villager.as_mut() {
            v.xp += offer.xp_reward;
        }
        ChamberEvent::Traded { sold, count }
    }
}

/// Inventory viewer chamber state machine (mirrors a villager's 8 inventory + 4 armor slots).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InventoryViewerState {
    pub villager: Option<VillagerInfo>,
    pub inventory: [Option<SimpleStack>; VILLAGER_INV_SLOTS],
    pub armor: [Option<SimpleStack>; VILLAGER_ARMOR_SLOTS],
}

impl InventoryViewerState {
    pub fn used_slots(&self) -> usize {
        self.inventory.iter().filter(|s| s.is_some()).count()
    }

    pub fn used_armor_slots(&self) -> usize {
        self.armor.iter().filter(|s| s.is_some()).count()
    }
}
