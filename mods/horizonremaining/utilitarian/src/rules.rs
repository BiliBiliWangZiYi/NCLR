//! Pure domain rules and state machines for Utilitarian (`utilitarian`).
//!
//! Zero Horizon types live here so every rule can be unit-tested in `tests/logic`.

use std::collections::{BTreeMap, BTreeSet};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "utilitarian";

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

/// Core non-carpet block IDs declared by Utilitarian.
pub const CORE_BLOCKS: [&str; 19] = [
    "utilitarian:snad",
    "utilitarian:red_snad",
    "utilitarian:soul_snad",
    "utilitarian:drit",
    "utilitarian:grrass",
    "utilitarian:cursed_grrass",
    "utilitarian:angel_block",
    "utilitarian:lapis_lamp",
    "utilitarian:inverted_lapis_lamp",
    "utilitarian:inverted_redstone_lamp",
    "utilitarian:sound_muffler",
    "utilitarian:fluid_hopper",
    "utilitarian:redstone_clock",
    "utilitarian:well_behaved_dropper",
    "utilitarian:magnet",
    "utilitarian:tps_meter",
    "utilitarian:no_soliciting_banner",
    "utilitarian:no_soliciting_wall_banner",
    "utilitarian:no_raider_block",
];

/// Non-block item IDs declared by Utilitarian.
pub const ITEMS: [&str; 6] = [
    "utilitarian:tiny_coal",
    "utilitarian:tiny_charcoal",
    "utilitarian:trowel",
    "utilitarian:unname_tag",
    "utilitarian:slime_bucket",
    "utilitarian:restraining_order",
];

/// Default burn time in ticks for tiny coal / tiny charcoal (1 item smelted).
pub const TINY_FUEL_BURN_TIME: u32 = 200;

/// Maximum player air supply in vanilla Minecraft.
pub const PLAYER_MAX_AIR_SUPPLY: i32 = 300;

/// Fluid hopper internal tank capacity in millibuckets (1 bucket).
pub const FLUID_HOPPER_CAPACITY_MB: u32 = 1000;

/// Maximum ticks allowed for the redstone clock rate.
pub const REDSTONE_CLOCK_MAX_RATE: u32 = 100;

/// Default initial ticks per cycle for a newly placed redstone clock.
pub const REDSTONE_CLOCK_DEFAULT_RATE: u32 = 10;

/// Range in blocks for the No Raider Block suppressing outpost raiders.
pub const NO_RAIDER_BLOCK_RANGE: i32 = 200;

/// Maximum distance in blocks below a Magnet Block that it pulls falling blocks.
pub const MAGNET_RANGE_BELOW: i32 = 10;

/// Maximum range in blocks from lightning strike to curse grrass.
pub const LIGHTNING_CURSE_RADIUS: i32 = 2;

/// Well Behaved Dropper slot count.
pub const DROPPER_SLOTS: usize = 9;

/// Well Behaved Dropper interval ticks after dropping.
pub const DROPPER_RESET_TICKS: u32 = 21;

/// TPS Meter check interval in ticks.
pub const TPS_METER_INTERVAL_TICKS: u32 = 100;

/// Slime bucket chunk check interval in ticks.
pub const SLIME_BUCKET_CHECK_INTERVAL: u64 = 21;

/// Exact slime chunk salt from `WorldgenRandom.seedSlimeChunk`.
pub const SLIME_CHUNK_SALT: i64 = 987_234_911;

/// Entity type IDs treated as traders by No Soliciting (matches upstream `traders.json`).
pub const DEFAULT_TRADER_TYPES: [&str; 2] = [
    "minecraft:wandering_trader",
    "minecraft:trader_llama",
];

/// Default equipment IDs excluded from mob despawn drops unless enchanted (upstream tag).
pub const DEFAULT_EQUIPMENT_DESPAWN_BLACKLIST: [&str; 18] = [
    "minecraft:leather_helmet",
    "minecraft:leather_chestplate",
    "minecraft:leather_leggings",
    "minecraft:leather_boots",
    "minecraft:stone_sword",
    "minecraft:fishing_rod",
    "minecraft:iron_sword",
    "minecraft:iron_shovel",
    "minecraft:iron_axe",
    "minecraft:golden_helmet",
    "minecraft:golden_chestplate",
    "minecraft:golden_leggings",
    "minecraft:golden_boots",
    "minecraft:golden_axe",
    "minecraft:golden_sword",
    "minecraft:crossbow",
    "minecraft:shield",
    "minecraft:bow",
];

/// Entity type IDs treated as raiders by No Raider Block.
pub const DEFAULT_RAIDER_TYPES: [&str; 5] = [
    "minecraft:pillager",
    "minecraft:vindicator",
    "minecraft:evoker",
    "minecraft:ravager",
    "minecraft:witch",
];

/// Data component IDs registered by Utilitarian.
pub const COMPONENT_EXTENDED: &str = "utilitarian:extended";
pub const COMPONENT_ACTIVE: &str = "utilitarian:active";
pub const COMPONENT_SLIMED: &str = "utilitarian:slimed";

/// Runtime configuration matching Utilitarian's `Config.java` defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct UtilitarianConfig {
    pub no_soliciting_enabled: bool,
    pub no_soliciting_banner_chunk_range: i32,
    pub no_soliciting_player_chunk_range: i32,
    pub soliciting_carpet_chunk_range: i32,
    pub no_raider_enabled: bool,
    pub no_raider_block_range: i32,
    pub sound_muffler_block_range: i32,
    pub hoe_planting_enabled: bool,
    pub snad_additional_height: i32,
    pub snad_growth_multiplier: i32,
    pub drit_damage: f32,
    pub fluid_hopper_tick_rate: u32,
    pub redstone_clock_min_frequency: u32,
    pub better_sleep_enabled: bool,
    pub no_trampling_enabled: bool,
    pub flower_duplication_enabled: bool,
    pub despawn_when_holding_items: bool,
    pub wind_charge_air_supply_enabled: bool,
    pub wind_charge_air_amount: i32,
    pub cursed_earth_enabled: bool,
    pub disable_recipe_advancements: bool,
    pub potion_effect_transparency: f64,
}

impl Default for UtilitarianConfig {
    fn default() -> Self {
        Self {
            no_soliciting_enabled: true,
            no_soliciting_banner_chunk_range: 6,
            no_soliciting_player_chunk_range: 6,
            soliciting_carpet_chunk_range: 6,
            no_raider_enabled: true,
            no_raider_block_range: NO_RAIDER_BLOCK_RANGE,
            sound_muffler_block_range: 8,
            hoe_planting_enabled: true,
            snad_additional_height: 3,
            snad_growth_multiplier: 5,
            drit_damage: 2.0,
            fluid_hopper_tick_rate: 10,
            redstone_clock_min_frequency: 5,
            better_sleep_enabled: true,
            no_trampling_enabled: true,
            flower_duplication_enabled: true,
            despawn_when_holding_items: true,
            wind_charge_air_supply_enabled: true,
            wind_charge_air_amount: 100,
            cursed_earth_enabled: true,
            disable_recipe_advancements: true,
            potion_effect_transparency: 0.2,
        }
    }
}

impl UtilitarianConfig {
    /// Toggle a boolean config feature by name. Returns `Some(new_value)` if valid.
    pub fn toggle_feature(&mut self, name: &str) -> Option<bool> {
        let field = match name {
            "no_soliciting" => &mut self.no_soliciting_enabled,
            "no_raider" => &mut self.no_raider_enabled,
            "hoe_planting" => &mut self.hoe_planting_enabled,
            "better_sleep" => &mut self.better_sleep_enabled,
            "no_trampling" => &mut self.no_trampling_enabled,
            "flower_duplication" => &mut self.flower_duplication_enabled,
            "despawn_holding_items" => &mut self.despawn_when_holding_items,
            "wind_charge_air" => &mut self.wind_charge_air_supply_enabled,
            "cursed_earth" => &mut self.cursed_earth_enabled,
            "disable_recipe_advancements" => &mut self.disable_recipe_advancements,
            _ => return None,
        };
        *field = !*field;
        Some(*field)
    }
}

/// Validates a Horizon namespaced or bare identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Check whether a block id is one of the 16 soliciting carpets.
pub fn is_soliciting_carpet(block_id: &str) -> bool {
    let Some(path) = block_id.strip_prefix("utilitarian:") else {
        return false;
    };
    if let Some(color) = path.strip_suffix("_soliciting_carpet") {
        let color = color.strip_suffix("_trapped").unwrap_or(color);
        return DYE_COLORS.contains(&color);
    }
    false
}

/// Check whether a block id is one of the 16 trapped soliciting carpets.
pub fn is_trapped_soliciting_carpet(block_id: &str) -> bool {
    let Some(path) = block_id.strip_prefix("utilitarian:") else {
        return false;
    };
    if let Some(color) = path.strip_suffix("_trapped_soliciting_carpet") {
        return DYE_COLORS.contains(&color);
    }
    false
}

/// Returns the soliciting carpet block ID for a dye color.
pub fn soliciting_carpet_id(color: &str, trapped: bool) -> String {
    if trapped {
        format!("utilitarian:{color}_trapped_soliciting_carpet")
    } else {
        format!("utilitarian:{color}_soliciting_carpet")
    }
}

/// Check whether a block id is a Utilitarian block that hurts stepping entities.
pub fn is_drit_or_grrass(block_id: &str) -> bool {
    matches!(block_id, "utilitarian:drit" | "utilitarian:grrass")
}

/// Check whether a block id is a Snad variant that boosts sand growables.
pub fn is_snad(block_id: &str) -> bool {
    matches!(block_id, "utilitarian:snad" | "utilitarian:red_snad")
}

/// Check whether a block id is a small flower suitable for bonemeal duplication.
pub fn is_small_flower(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:dandelion"
            | "minecraft:poppy"
            | "minecraft:blue_orchid"
            | "minecraft:allium"
            | "minecraft:azure_bluet"
            | "minecraft:red_tulip"
            | "minecraft:orange_tulip"
            | "minecraft:white_tulip"
            | "minecraft:pink_tulip"
            | "minecraft:oxeye_daisy"
            | "minecraft:cornflower"
            | "minecraft:lily_of_the_valley"
            | "minecraft:wither_rose"
            | "minecraft:torchflower"
            | "minecraft:open_eyeblossom"
            | "minecraft:closed_eyeblossom"
    )
}

/// Check whether a block id can grow on Snad / Red Snad (`c:sand_growables`).
pub fn is_sand_growable(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:sugar_cane"
            | "minecraft:cactus"
            | "minecraft:bamboo"
            | "minecraft:kelp"
            | "minecraft:kelp_plant"
    )
}

/// Check whether a block id can grow on Soul Snad (`c:soul_sand_growables`).
pub fn is_soul_sand_growable(block_id: &str) -> bool {
    matches!(block_id, "minecraft:nether_wart")
}

/// Maximum total height for sand-growable plants on Snad (`4 + additional_height`).
pub fn snad_max_height(additional_height: i32) -> i32 {
    4 + additional_height.max(0)
}

/// Compute the next growth age for a plant atop Snad.
/// Returns `(next_age, should_grow_upward)`.
pub fn snad_next_age(current_age: i32, max_age: i32, multiplier: i32) -> (i32, bool) {
    if current_age >= max_age {
        (0, true)
    } else {
        let boosted = (current_age + multiplier.max(0)).min(max_age);
        (boosted, false)
    }
}

/// Compute the Lapis Lamp light level matching `LapisLampBlock.java`.
/// On the server it is ALWAYS 0 (it only lights up client-side).
pub fn lapis_lamp_light(is_client: bool, lit_prop: bool, inverted: bool) -> u8 {
    if !is_client {
        return 0;
    }
    let lit = if inverted { !lit_prop } else { lit_prop };
    if lit { 15 } else { 0 }
}

/// Compute the Inverted Redstone Lamp light level.
pub fn inverted_redstone_lamp_light(powered: bool) -> u8 {
    if powered { 0 } else { 15 }
}

/// Compute target position for mid-air Angel Block placement (`AngelBlockItem.java`).
///
/// - Looking sharply up (`pitch < -70.0`): 3 blocks above player feet.
/// - Looking sharply down (`pitch > 70.0`): 1 block below player feet.
/// - Otherwise: 2 blocks ahead in horizontal facing direction, 1 block above feet.
pub fn angel_target_pos(player_pos: [i32; 3], facing_dx: i32, facing_dz: i32, pitch: f32) -> [i32; 3] {
    if pitch < -70.0 {
        [player_pos[0], player_pos[1] + 3, player_pos[2]]
    } else if pitch > 70.0 {
        [player_pos[0], player_pos[1] - 1, player_pos[2]]
    } else {
        [
            player_pos[0] + facing_dx * 2,
            player_pos[1] + 1,
            player_pos[2] + facing_dz * 2,
        ]
    }
}

/// Convert server pitch/yaw degrees into a cardinal horizontal unit vector `(dx, dz)`.
pub fn yaw_to_facing_xz(yaw_deg: f32) -> (i32, i32) {
    let norm = yaw_deg.rem_euclid(360.0);
    if !(45.0..315.0).contains(&norm) {
        (0, 1) // South (+Z)
    } else if norm < 135.0 {
        (-1, 0) // West (-X)
    } else if norm < 225.0 {
        (0, -1) // North (-Z)
    } else {
        (1, 0) // East (+X)
    }
}

/// Exact Java `Random` slime chunk calculation matching `WorldgenRandom.seedSlimeChunk`.
pub fn is_slime_chunk(world_seed: i64, chunk_x: i32, chunk_z: i32) -> bool {
    let cx = chunk_x as i64;
    let cz = chunk_z as i64;
    let seed_term = cx
        .wrapping_mul(cx)
        .wrapping_mul(0x4c_1906)
        .wrapping_add(cx.wrapping_mul(0x5a_c0db))
        .wrapping_add(cz.wrapping_mul(cz).wrapping_mul(0x43_07a7))
        .wrapping_add(cz.wrapping_mul(0x5f_24f));
    let combined = world_seed.wrapping_add(seed_term) ^ SLIME_CHUNK_SALT;
    // Java `new Random(combined)` sets seed = (combined ^ 0x5DEECE66D) & ((1 << 48) - 1)
    let mut state = (combined ^ 0x5DEE_CE66_D) & ((1i64 << 48) - 1);
    // `nextInt(10)` via Java LCG with rejection sampling
    let bound = 10i32;
    loop {
        state = state
            .wrapping_mul(0x5DEE_CE66_D)
            .wrapping_add(0xB)
            & ((1i64 << 48) - 1);
        let bits = (state >> (48 - 31)) as i32;
        let val = bits % bound;
        if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
            return val == 0;
        }
    }
}

/// Compute the redstone clock state machine matching `RedstoneClockBlockEntity.java`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedstoneClockState {
    pub enabled: bool,
    pub powered: bool,
    pub rate: u32,
    pub tick_counter: u32,
    pub powered_counter: u32,
}

impl Default for RedstoneClockState {
    fn default() -> Self {
        Self {
            enabled: true,
            powered: false,
            rate: REDSTONE_CLOCK_DEFAULT_RATE,
            tick_counter: 0,
            powered_counter: 0,
        }
    }
}

impl RedstoneClockState {
    /// Advance clock rate by +1 (or +10 when sneaking), wrapping to `min_freq` past `100`.
    pub fn cycle_rate(&mut self, sneaking: bool, min_freq: u32) -> u32 {
        let min_f = min_freq.clamp(1, REDSTONE_CLOCK_MAX_RATE);
        let step = if sneaking { 10 } else { 1 };
        let mut next = self.rate.saturating_add(step);
        if next < min_f || next > REDSTONE_CLOCK_MAX_RATE {
            next = min_f;
        }
        self.rate = next;
        next
    }

    /// Tick the clock once. Returns `Some(new_powered)` if `powered` toggled.
    pub fn tick(&mut self, min_freq: u32) -> Option<bool> {
        if !self.enabled {
            return None;
        }
        let min_f = min_freq.clamp(1, REDSTONE_CLOCK_MAX_RATE);
        if self.rate < min_f {
            self.rate = min_f;
        }
        if !self.powered {
            self.tick_counter += 1;
            if self.tick_counter >= self.rate {
                self.tick_counter = 0;
                self.powered_counter = 0;
                self.powered = true;
                return Some(true);
            }
        } else {
            self.powered_counter += 1;
            if self.powered_counter >= self.rate {
                self.powered_counter = 0;
                self.powered = false;
                return Some(false);
            }
        }
        None
    }

    /// Output signal strength: 15 when enabled & powered, else 0.
    pub fn output_signal(&self) -> i32 {
        if self.enabled && self.powered { 15 } else { 0 }
    }
}

/// TPS Meter redstone conversion matching `TPSMeterBlockEntity.java`.
pub fn tps_to_signal(tps: f64) -> i32 {
    let frac = (tps / 20.0).clamp(0.0, 1.0);
    // Mth.lerpInt(frac, 0, 15) == floor(frac * 15)
    (frac * 15.0).floor().clamp(0.0, 15.0) as i32
}

/// State machine for a placed TPS Meter block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TpsMeterState {
    pub tick_counter: u32,
    pub power: i32,
}

impl Default for TpsMeterState {
    fn default() -> Self {
        Self {
            tick_counter: 80, // Matches TPSMeterBlockEntity constructor
            power: 15,
        }
    }
}

impl TpsMeterState {
    /// Tick once. Returns `Some(new_power)` if redstone output changed.
    pub fn tick(&mut self, current_tps: f64) -> Option<i32> {
        self.tick_counter += 1;
        if self.tick_counter >= TPS_METER_INTERVAL_TICKS {
            self.tick_counter = 0;
            let next = tps_to_signal(current_tps);
            if next != self.power {
                self.power = next;
                return Some(next);
            }
        }
        None
    }
}

/// Rolling TPS estimator driven by server tick timestamps (milliseconds).
#[derive(Debug, Clone)]
pub struct TpsTracker {
    samples_ms: [f64; 20],
    idx: usize,
    count: usize,
    last_ms: Option<f64>,
}

impl Default for TpsTracker {
    fn default() -> Self {
        Self {
            samples_ms: [50.0; 20],
            idx: 0,
            count: 0,
            last_ms: None,
        }
    }
}

impl TpsTracker {
    /// Record a tick occurring at monotonic timestamp `now_ms`.
    pub fn record_tick(&mut self, now_ms: f64) {
        if let Some(prev) = self.last_ms {
            let dt = (now_ms - prev).clamp(1.0, 10_000.0);
            self.samples_ms[self.idx] = dt;
            self.idx = (self.idx + 1) % self.samples_ms.len();
            if self.count < self.samples_ms.len() {
                self.count += 1;
            }
        }
        self.last_ms = Some(now_ms);
    }

    /// Estimate current TPS, clamped to `[0.0, 20.0]`.
    pub fn tps(&self) -> f64 {
        if self.count == 0 {
            return 20.0;
        }
        let sum: f64 = self.samples_ms[..self.count].iter().sum();
        let avg_ms = sum / (self.count as f64);
        (1000.0 / avg_ms).clamp(0.0, 20.0)
    }
}

/// Well Behaved Dropper state machine matching `WellBehavedDropperBlockEntity.java`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WellBehavedDropperState {
    pub enabled: bool,
    pub has_changed: bool,
    pub counter: u32,
}

impl Default for WellBehavedDropperState {
    fn default() -> Self {
        Self {
            enabled: true,
            has_changed: true,
            counter: 20,
        }
    }
}

impl WellBehavedDropperState {
    /// Returns `true` when the dropper should eject all slots straight down this tick.
    pub fn should_drop_tick(&mut self) -> bool {
        if !self.enabled {
            return false;
        }
        if self.has_changed {
            self.has_changed = false;
            self.counter = DROPPER_RESET_TICKS;
            return true;
        }
        self.counter = self.counter.saturating_sub(1);
        if self.counter == 0 {
            self.counter = DROPPER_RESET_TICKS;
            return true;
        }
        false
    }
}

/// Fluid hopper transfer state machine matching `FluidHopperBlockEntity.java`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FluidHopperState {
    pub enabled: bool,
    pub tick: u32,
    pub fluid_id: Option<String>,
    pub amount_mb: u32,
}

impl Default for FluidHopperState {
    fn default() -> Self {
        Self {
            enabled: true,
            tick: 0,
            fluid_id: None,
            amount_mb: 0,
        }
    }
}

impl FluidHopperState {
    /// Advance tick counter; returns `true` when due to pull/push fluid.
    pub fn should_transfer(&mut self, tick_rate: u32) -> bool {
        if !self.enabled {
            return false;
        }
        let rate = tick_rate.max(1);
        self.tick += 1;
        if self.tick >= rate {
            self.tick = 0;
            true
        } else {
            false
        }
    }

    /// Attempt to fill the internal 1000 mB tank. Returns amount accepted.
    pub fn fill(&mut self, fluid: &str, amount: u32) -> u32 {
        if amount == 0 {
            return 0;
        }
        if let Some(existing) = &self.fluid_id {
            if existing != fluid {
                return 0;
            }
        }
        let space = FLUID_HOPPER_CAPACITY_MB.saturating_sub(self.amount_mb);
        let taken = space.min(amount);
        if taken > 0 {
            if self.fluid_id.is_none() {
                self.fluid_id = Some(fluid.to_owned());
            }
            self.amount_mb += taken;
        }
        taken
    }

    /// Drain up to `max_amount` millibuckets. Returns `(fluid_id, drained)`.
    pub fn drain(&mut self, max_amount: u32) -> Option<(String, u32)> {
        if self.amount_mb == 0 || max_amount == 0 {
            return None;
        }
        let fluid = self.fluid_id.clone()?;
        let drained = self.amount_mb.min(max_amount);
        self.amount_mb -= drained;
        if self.amount_mb == 0 {
            self.fluid_id = None;
        }
        Some((fluid, drained))
    }
}

/// Pick a weighted-random slot for the Trowel (`TrowelItem.java`).
///
/// `candidates` is a slice of `(slot_index, stack_count)`.
/// `roll` is a random number in `0..total_count` (caller wraps or passes any u32).
pub fn pick_trowel_slot(candidates: &[(usize, u32)], roll: u32) -> Option<usize> {
    let total: u32 = candidates.iter().map(|&(_, c)| c).sum();
    if total == 0 {
        return None;
    }
    let mut rem = (roll % total) as i64;
    for &(slot, count) in candidates {
        if count == 0 {
            continue;
        }
        rem -= count as i64;
        if rem < 0 {
            return Some(slot);
        }
    }
    candidates.last().map(|&(slot, _)| slot)
}

/// Calculate new player air supply when using a Wind Charge.
pub fn replenish_air(current: i32, max_air: i32, amount: i32) -> i32 {
    if current >= max_air || amount <= 0 {
        return current;
    }
    (current + amount).min(max_air)
}

/// Returns true if Better Sleep should clear the given vanilla sleep problem string.
pub fn should_clear_sleep_problem(problem: &str) -> bool {
    matches!(problem, "too_far_away" | "not_safe")
}

/// Lightning curse threshold matching `EventHandler.lambda$onEntitySpawn$1`.
/// Returns probability numerator out of 15 (0 means never cursed).
pub fn lightning_curse_weight(dist_sq: i32) -> i32 {
    (15 - dist_sq).max(0)
}

/// Compute whether a mob should drop a piece of picked-up equipment when despawning.
pub fn should_drop_equipment_on_despawn(
    has_picked_up: bool,
    is_blacklisted: bool,
    has_any_enchantments: bool,
    prevent_equipment_drop: bool,
) -> bool {
    if !has_picked_up || prevent_equipment_drop {
        return false;
    }
    if is_blacklisted && !has_any_enchantments {
        return false;
    }
    true
}

/// Squared Euclidean distance between two block positions.
pub fn dist_sq(a: [i32; 3], b: [i32; 3]) -> i64 {
    let dx = (a[0] - b[0]) as i64;
    let dy = (a[1] - b[1]) as i64;
    let dz = (a[2] - b[2]) as i64;
    dx * dx + dy * dy + dz * dz
}

/// Squared Euclidean distance between a block center and a floating-point position.
pub fn dist_center_sq(block: [i32; 3], pos: [f64; 3]) -> f64 {
    let dx = (block[0] as f64 + 0.5) - pos[0];
    let dy = (block[1] as f64 + 0.5) - pos[1];
    let dz = (block[2] as f64 + 0.5) - pos[2];
    dx * dx + dy * dy + dz * dz
}

/// Pure spatial index for placed Sound Mufflers, No Soliciting banners/carpets, and No Raider blocks.
#[derive(Debug, Default, Clone)]
pub struct WorldIndex {
    pub mufflers: BTreeSet<(String, [i32; 3])>,
    pub no_soliciting_banners: BTreeSet<(String, [i32; 3])>,
    /// Maps `(dimension, pos)` -> `is_trapped`.
    pub soliciting_carpets: BTreeMap<(String, [i32; 3]), bool>,
    pub no_raider_blocks: BTreeSet<(String, [i32; 3])>,
    pub redstone_clocks: BTreeMap<(String, [i32; 3]), RedstoneClockState>,
    pub tps_meters: BTreeMap<(String, [i32; 3]), TpsMeterState>,
    pub fluid_hoppers: BTreeMap<(String, [i32; 3]), FluidHopperState>,
    pub droppers: BTreeMap<(String, [i32; 3]), WellBehavedDropperState>,
}

impl WorldIndex {
    /// Remove all tracked state at `(dim, pos)` when a block is broken or replaced.
    pub fn remove_at(&mut self, dim: &str, pos: [i32; 3]) {
        let key = (dim.to_owned(), pos);
        self.mufflers.remove(&key);
        self.no_soliciting_banners.remove(&key);
        self.soliciting_carpets.remove(&key);
        self.no_raider_blocks.remove(&key);
        self.redstone_clocks.remove(&key);
        self.tps_meters.remove(&key);
        self.fluid_hoppers.remove(&key);
        self.droppers.remove(&key);
    }

    /// Returns true if a sound at `pos` in `dim` is muted by any muffler within `range` blocks.
    pub fn is_sound_muted(&self, dim: &str, pos: [f64; 3], range: i32) -> bool {
        let range_sq = (range.max(0) as f64).powi(2);
        self.mufflers
            .iter()
            .any(|(d, bpos)| d == dim && dist_center_sq(*bpos, pos) <= range_sq)
    }

    /// Find the nearest soliciting carpet to `pos` within `chunk_range` chunks (`chunk_range * 16` blocks).
    /// Returns `(carpet_pos, is_trapped)`.
    pub fn nearest_soliciting_carpet(
        &self,
        dim: &str,
        pos: [i32; 3],
        chunk_range: i32,
    ) -> Option<([i32; 3], bool)> {
        let max_sq = ((chunk_range.max(0) * 16) as i64).pow(2);
        self.soliciting_carpets
            .iter()
            .filter(|((d, _), _)| d == dim)
            .filter_map(|((_, bpos), &trapped)| {
                let dsq = dist_sq(*bpos, pos);
                (dsq <= max_sq).then_some((dsq, *bpos, trapped))
            })
            .min_by_key(|(dsq, _, _)| *dsq)
            .map(|(_, bpos, trapped)| (bpos, trapped))
    }

    /// Returns true if any No Soliciting banner blocks traders at `pos` within `chunk_range` chunks.
    pub fn blocked_by_banner(&self, dim: &str, pos: [i32; 3], chunk_range: i32) -> bool {
        let max_sq = ((chunk_range.max(0) * 16) as i64).pow(2);
        self.no_soliciting_banners
            .iter()
            .any(|(d, bpos)| d == dim && dist_sq(*bpos, pos) <= max_sq)
    }

    /// Returns true if any No Raider block is within `range` blocks of `pos`.
    pub fn blocked_by_no_raider(&self, dim: &str, pos: [i32; 3], range: i32) -> bool {
        let max_sq = (range.max(0) as i64).pow(2);
        self.no_raider_blocks
            .iter()
            .any(|(d, bpos)| d == dim && dist_sq(*bpos, pos) <= max_sq)
    }

    /// Count mufflers in all dimensions.
    pub fn muffler_count(&self) -> usize {
        self.mufflers.len()
    }
}

/// Check whether an entity type matches the default trader list.
pub fn is_trader_entity(kind: &str) -> bool {
    DEFAULT_TRADER_TYPES.contains(&kind)
}

/// Check whether an entity type matches the default raider list.
pub fn is_raider_entity(kind: &str) -> bool {
    DEFAULT_RAIDER_TYPES.contains(&kind)
}

/// Check whether an item converts a nitwit villager back to unemployed (`#utilitarian:nitwit_convert`).
pub fn is_nitwit_convert_item(item_id: &str) -> bool {
    item_id == "minecraft:bookshelf"
}

/// Check whether an equipment item is in the upstream default despawn blacklist.
pub fn is_equipment_despawn_blacklisted(item_id: &str) -> bool {
    DEFAULT_EQUIPMENT_DESPAWN_BLACKLIST.contains(&item_id)
}

/// Check whether a slime NBT `Size` value is capturable into a Slime Bucket (size 1 = smallest slime).
/// In MC NBT, slime `Size` is stored as `0`-indexed on disk (`Size: 0` == `getSize() == 1`).
pub fn is_slime_nbt_size_capturable(nbt_size: Option<i32>) -> bool {
    match nbt_size {
        Some(s) => s == 0,
        None => false,
    }
}

/// Returns `Some(new_slimed)` if a Slime Bucket's visual state component needs updating.
pub fn slime_bucket_update_needed(current_slimed: bool, in_slime_chunk: bool) -> Option<bool> {
    (current_slimed != in_slime_chunk).then_some(in_slime_chunk)
}

/// Target position when placing a block with the Trowel on `clicked_pos` face `face`.
pub fn trowel_target_pos(clicked_pos: [i32; 3], face: [i32; 3]) -> [i32; 3] {
    [
        clicked_pos[0] + face[0],
        clicked_pos[1] + face[1],
        clicked_pos[2] + face[2],
    ]
}

/// Simple deterministic hash mix used for Trowel weighted slot selection.
pub fn trowel_roll(tick: u64, pos: [i32; 3], player: u128) -> u32 {
    let mut h = tick.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= (pos[0] as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= (pos[1] as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= (pos[2] as u64).wrapping_mul(0x517C_C1B7_2722_0A95);
    h ^= (player as u64) ^ ((player >> 64) as u64);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((h ^ (h >> 31)) & 0xFFFF_FFFF) as u32
}

/// Parsed `/utilitarian ...` subcommands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UtilCommand {
    Status,
    Config,
    Tps,
    Mufflers,
    Slime { world_seed: Option<i64> },
    Toggle(String),
}

/// Parse a `/utilitarian ...` command line (with or without leading `/`).
pub fn parse_command(raw: &str) -> Option<UtilCommand> {
    let trimmed = raw.trim().strip_prefix('/').unwrap_or(raw.trim());
    let mut parts = trimmed.split_whitespace();
    let root = parts.next()?;
    if root != MOD_ID {
        return None;
    }
    match parts.next().unwrap_or("status") {
        "status" => Some(UtilCommand::Status),
        "config" => Some(UtilCommand::Config),
        "tps" => Some(UtilCommand::Tps),
        "mufflers" => Some(UtilCommand::Mufflers),
        "slime" => {
            let world_seed = parts.next().and_then(|s| s.parse::<i64>().ok());
            Some(UtilCommand::Slime { world_seed })
        }
        "toggle" => {
            let feat = parts.next()?;
            Some(UtilCommand::Toggle(feat.to_owned()))
        }
        _ => None,
    }
}
