//! Pure domain rules for Oritech Things (zero Horizon types; unit-tested in tests/logic).
//!
//! All numeric constants, tier tables, formulas, and state transitions are clean-room
//! Rust rewrites matching Oritech Things 0.0.48 behavior.

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "oritechthings";

/// First tiered addon level (inclusive).
pub const MIN_ADDON_TIER: u8 = 2;
/// Last tiered addon level (inclusive).
pub const MAX_ADDON_TIER: u8 = 9;

/// Accelerator Magnetic Field energy defaults (`AcceleratorMagneticFieldBlockEntity`).
pub const MAG_FIELD_BASE_CAPACITY: i64 = 500_000;
pub const MAG_FIELD_BASE_INSERTION: i64 = 20_000;
pub const MAG_FIELD_BASE_EXTRACTION: i64 = 0;

/// Speed Sensor defaults (`AcceleratorSpeedSensorBlockEntity`).
pub const SPEED_SENSOR_DEFAULT_LIMIT: i32 = 1000;
pub const SPEED_SENSOR_MAX_DISTANCE: i32 = 128;

/// Block IDs for non-addon blocks.
pub const BLOCK_MAGNETIC_FIELD: &str = "oritechthings:accelerator_magnetic_field";
pub const BLOCK_SPEED_SENSOR: &str = "oritechthings:particle_accelerator_speed_sensor";
pub const BLOCK_INFESTED_AMETHYST: &str = "oritechthings:infested_amethyst_block";
pub const BLOCK_CROSS_DIMENSIONAL_ADDON: &str = "oritechthings:addon_block_cross_dimensional";

/// Item IDs for standalone items.
pub const ITEM_ADVANCED_TARGET_DESIGNATOR: &str = "oritechthings:advanced_target_designator";
pub const ITEM_FRAME_PLACER: &str = "oritechthings:frame_placer";
pub const ITEM_AMETHYST_FISH_SPAWN_EGG: &str = "oritechthings:amethyst_fish_spawn_egg";

/// Entity IDs.
pub const ENTITY_AMETHYST_FISH: &str = "oritechthings:amethyst_fish";

/// Data component IDs registered for `advanced_target_designator`.
pub const COMP_TARGET_POSITION: &str = "oritechthings:target_position";
pub const COMP_TARGET_DIMENSION: &str = "oritechthings:target_dimension";

/// Validates a lowercase namespaced or path identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Strips optional `minecraft:` or `oritechthings:` namespace prefix from command `<arg:id>` strings.
pub fn strip_mod_or_vanilla_ns(id: &str) -> &str {
    if let Some(rest) = id.strip_prefix("oritechthings:") {
        rest
    } else if let Some(rest) = id.strip_prefix("minecraft:") {
        rest
    } else {
        id
    }
}

/// Addon categories defined by `Constants.AddonType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AddonType {
    Speed,
    Efficiency,
    EfficientSpeed,
    Processing,
    Acceptor,
    Capacitor,
    CrossDimensional,
}

impl AddonType {
    /// All six tiered addon types (tiers 2..=9).
    pub const TIERED: [AddonType; 6] = [
        AddonType::Speed,
        AddonType::Efficiency,
        AddonType::EfficientSpeed,
        AddonType::Processing,
        AddonType::Acceptor,
        AddonType::Capacitor,
    ];

    /// All seven addon types including cross-dimensional.
    pub const ALL: [AddonType; 7] = [
        AddonType::Speed,
        AddonType::Efficiency,
        AddonType::EfficientSpeed,
        AddonType::Processing,
        AddonType::Acceptor,
        AddonType::Capacitor,
        AddonType::CrossDimensional,
    ];

    /// Canonical lowercase name.
    pub const fn as_str(self) -> &'static str {
        match self {
            AddonType::Speed => "speed",
            AddonType::Efficiency => "efficiency",
            AddonType::EfficientSpeed => "efficient_speed",
            AddonType::Processing => "processing",
            AddonType::Acceptor => "acceptor",
            AddonType::Capacitor => "capacitor",
            AddonType::CrossDimensional => "cross_dimensional",
        }
    }

    /// Parses an addon type name (accepting optional `minecraft:` or `oritechthings:` prefix).
    pub fn parse(raw: &str) -> Option<Self> {
        match strip_mod_or_vanilla_ns(raw) {
            "speed" => Some(AddonType::Speed),
            "efficiency" => Some(AddonType::Efficiency),
            "efficient_speed" => Some(AddonType::EfficientSpeed),
            "processing" => Some(AddonType::Processing),
            "acceptor" => Some(AddonType::Acceptor),
            "capacitor" => Some(AddonType::Capacitor),
            "cross_dimensional" => Some(AddonType::CrossDimensional),
            _ => None,
        }
    }

    /// Whether this addon type has tiers 2..=9.
    pub const fn is_tiered(self) -> bool {
        !matches!(self, AddonType::CrossDimensional)
    }

    /// Whether this addon is compatible with Accelerator Motors (`MachineAddonBlockMixin`).
    pub const fn is_motor_compatible(self) -> bool {
        matches!(
            self,
            AddonType::Speed | AddonType::Efficiency | AddonType::EfficientSpeed
        )
    }

    /// Whether this addon delegates energy insertion/extraction (`TierAddonBlockEntity`).
    pub const fn accepts_energy(self) -> bool {
        matches!(self, AddonType::Acceptor | AddonType::Capacitor)
    }

    /// Full namespaced block ID for the given tier (ignored for `CrossDimensional`).
    pub fn block_id(self, tier: u8) -> Option<String> {
        match self {
            AddonType::CrossDimensional => Some(BLOCK_CROSS_DIMENSIONAL_ADDON.to_string()),
            other if (MIN_ADDON_TIER..=MAX_ADDON_TIER).contains(&tier) => {
                Some(format!("{MOD_ID}:addon_block_{}_tier_{tier}", other.as_str()))
            }
            _ => None,
        }
    }
}

/// Per-tier addon tuning stats matching `ConfigLoader.AddonInfo`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AddonInfo {
    pub tier: u8,
    pub speed_multiplier: f32,
    pub efficiency_down: f32,
    pub efficiency_up: f32,
    pub capacitor_capacity: i64,
    pub capacitor_rate: i64,
    pub acceptor_capacity: i64,
    pub acceptor_rate: i64,
    pub processing_efficiency: f32,
    pub processing_chambers: i32,
}

/// Exact default tier table from `ConfigLoader` (tiers 2..=9).
/// Note: tier 8 `acceptor_rate` is `14_000` in upstream Oritech Things 0.0.48 (same as tier 7).
pub const ADDON_TIERS: [AddonInfo; 8] = [
    AddonInfo {
        tier: 2,
        speed_multiplier: 0.0,
        efficiency_down: 1.4,
        efficiency_up: 0.6,
        capacitor_capacity: 4_000_000,
        capacitor_rate: 2_000,
        acceptor_capacity: 1_000_000,
        acceptor_rate: 4_000,
        processing_efficiency: 2.0,
        processing_chambers: 2,
    },
    AddonInfo {
        tier: 3,
        speed_multiplier: -0.5,
        efficiency_down: 1.6,
        efficiency_up: 0.4,
        capacitor_capacity: 6_000_000,
        capacitor_rate: 3_000,
        acceptor_capacity: 1_500_000,
        acceptor_rate: 6_000,
        processing_efficiency: 2.5,
        processing_chambers: 3,
    },
    AddonInfo {
        tier: 4,
        speed_multiplier: -1.0,
        efficiency_down: 1.8,
        efficiency_up: 0.2,
        capacitor_capacity: 8_000_000,
        capacitor_rate: 4_000,
        acceptor_capacity: 2_000_000,
        acceptor_rate: 8_000,
        processing_efficiency: 3.0,
        processing_chambers: 4,
    },
    AddonInfo {
        tier: 5,
        speed_multiplier: -1.5,
        efficiency_down: 2.0,
        efficiency_up: 0.0,
        capacitor_capacity: 10_000_000,
        capacitor_rate: 5_000,
        acceptor_capacity: 2_500_000,
        acceptor_rate: 10_000,
        processing_efficiency: 3.5,
        processing_chambers: 5,
    },
    AddonInfo {
        tier: 6,
        speed_multiplier: -2.0,
        efficiency_down: 2.2,
        efficiency_up: -0.2,
        capacitor_capacity: 12_000_000,
        capacitor_rate: 6_000,
        acceptor_capacity: 3_000_000,
        acceptor_rate: 12_000,
        processing_efficiency: 4.0,
        processing_chambers: 6,
    },
    AddonInfo {
        tier: 7,
        speed_multiplier: -2.5,
        efficiency_down: 2.4,
        efficiency_up: -0.4,
        capacitor_capacity: 14_000_000,
        capacitor_rate: 7_000,
        acceptor_capacity: 3_500_000,
        acceptor_rate: 14_000,
        processing_efficiency: 4.5,
        processing_chambers: 7,
    },
    AddonInfo {
        tier: 8,
        speed_multiplier: -3.0,
        efficiency_down: 2.6,
        efficiency_up: -0.6,
        capacitor_capacity: 16_000_000,
        capacitor_rate: 8_000,
        acceptor_capacity: 4_000_000,
        acceptor_rate: 14_000,
        processing_efficiency: 5.0,
        processing_chambers: 8,
    },
    AddonInfo {
        tier: 9,
        speed_multiplier: -3.5,
        efficiency_down: 2.8,
        efficiency_up: -0.8,
        capacitor_capacity: 18_000_000,
        capacitor_rate: 9_000,
        acceptor_capacity: 4_500_000,
        acceptor_rate: 18_000,
        processing_efficiency: 5.5,
        processing_chambers: 9,
    },
];

/// Lookup `AddonInfo` by tier (2..=9).
pub fn addon_info(tier: u8) -> Option<&'static AddonInfo> {
    if !(MIN_ADDON_TIER..=MAX_ADDON_TIER).contains(&tier) {
        return None;
    }
    Some(&ADDON_TIERS[(tier - MIN_ADDON_TIER) as usize])
}

/// Human-readable summary of an addon's stats for commands/tooltips.
pub fn describe_addon(kind: AddonType, tier: u8) -> Option<String> {
    if kind == AddonType::CrossDimensional {
        return Some(
            "cross_dimensional: enables cross-dimension drone port targeting (cost=10000 RF, cooldown=200 ticks)"
                .to_string(),
        );
    }
    let info = addon_info(tier)?;
    let desc = match kind {
        AddonType::Speed => format!(
            "speed tier {}: speed_mult={:.1}, eff_penalty={:.1}",
            info.tier, info.speed_multiplier, info.efficiency_down
        ),
        AddonType::Efficiency => format!(
            "efficiency tier {}: eff_bonus={:.1}",
            info.tier, info.efficiency_up
        ),
        AddonType::EfficientSpeed => format!(
            "efficient_speed tier {}: speed_mult={:.1}, eff_bonus={:.1}",
            info.tier, info.speed_multiplier, info.efficiency_up
        ),
        AddonType::Processing => format!(
            "processing tier {}: chambers={}, eff={:.1}",
            info.tier, info.processing_chambers, info.processing_efficiency
        ),
        AddonType::Acceptor => format!(
            "acceptor tier {}: capacity={} RF, rate={} RF/t",
            info.tier, info.acceptor_capacity, info.acceptor_rate
        ),
        AddonType::Capacitor => format!(
            "capacitor tier {}: capacity={} RF, rate={} RF/t",
            info.tier, info.capacitor_capacity, info.capacitor_rate
        ),
        AddonType::CrossDimensional => unreachable!(),
    };
    Some(desc)
}

/// Exo jetpack flight configuration (`ConfigLoader.ExoJetPack`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExoJetPackConfig {
    pub enabled_creative_flight: bool,
    pub rf_threshold: i64,
}

impl Default for ExoJetPackConfig {
    fn default() -> Self {
        Self {
            enabled_creative_flight: true,
            rf_threshold: 10_000,
        }
    }
}

/// Outcome of the Exo Jetpack flight check (`GameBusEvents`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JetpackFlightDecision {
    Unchanged,
    EnableFlight,
    DisableEnergyLow,
    DisableRemoved,
}

/// Evaluates Exo Jetpack creative flight toggle logic.
pub fn evaluate_jetpack_flight(
    cfg: ExoJetPackConfig,
    wearing_jetpack: bool,
    was_wearing: bool,
    stored_energy: i64,
    currently_may_fly: bool,
) -> JetpackFlightDecision {
    if !cfg.enabled_creative_flight {
        return JetpackFlightDecision::Unchanged;
    }
    if wearing_jetpack {
        if stored_energy <= cfg.rf_threshold {
            if currently_may_fly {
                JetpackFlightDecision::DisableEnergyLow
            } else {
                JetpackFlightDecision::Unchanged
            }
        } else if !currently_may_fly {
            JetpackFlightDecision::EnableFlight
        } else {
            JetpackFlightDecision::Unchanged
        }
    } else if was_wearing {
        JetpackFlightDecision::DisableRemoved
    } else {
        JetpackFlightDecision::Unchanged
    }
}

/// Cross-dimensional drone configuration (`ConfigLoader.DimensionalDrone`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DimensionalDroneConfig {
    pub enabled: bool,
    pub energy_to_cross: i32,
    pub cooldown_ticks: i32,
}

impl Default for DimensionalDroneConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            energy_to_cross: 10_000,
            cooldown_ticks: 200,
        }
    }
}

/// Reason a cross-dimensional drone dispatch is blocked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DroneError {
    Disabled,
    AddonRequired,
    InsufficientEnergy { needed: i64, available: i64 },
    OnCooldown { remaining_ticks: i64 },
}

/// Validates whether a drone port can dispatch across dimensions.
pub fn can_send_cross_dimensional(
    cfg: DimensionalDroneConfig,
    has_addon: bool,
    stored_energy: i64,
    ticks_since_last: i64,
) -> Result<(), DroneError> {
    if !cfg.enabled {
        return Err(DroneError::Disabled);
    }
    if !has_addon {
        return Err(DroneError::AddonRequired);
    }
    let needed = i64::from(cfg.energy_to_cross);
    if stored_energy < needed {
        return Err(DroneError::InsufficientEnergy {
            needed,
            available: stored_energy,
        });
    }
    let cooldown = i64::from(cfg.cooldown_ticks);
    if ticks_since_last < cooldown {
        return Err(DroneError::OnCooldown {
            remaining_ticks: cooldown - ticks_since_last,
        });
    }
    Ok(())
}

/// Magnetic field configuration (`ConfigLoader.MagneticField`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MagneticFieldConfig {
    pub enabled: bool,
    pub base_cost: f32,
    pub speed_cost_divisor: f32,
    pub search_radius: i32,
    pub min_distance: i32,
}

impl Default for MagneticFieldConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            base_cost: 10_000.0,
            speed_cost_divisor: 50.0,
            search_radius: 32,
            min_distance: 16,
        }
    }
}

/// Base energy cost before efficiency scaling (`AcceleratorParticleLogicMixin.getTotalCost`).
pub fn magnetic_field_total_cost(
    cfg: MagneticFieldConfig,
    missing_bend_dist: f32,
    particle_speed: f32,
) -> f32 {
    let divisor = cfg.speed_cost_divisor.max(f32::EPSILON);
    cfg.base_cost
        + (particle_speed * particle_speed) / divisor
        + (missing_bend_dist * missing_bend_dist)
}

/// Final rounded RF energy cost after efficiency factor (`max(0.1, efficiency)`).
pub fn magnetic_field_energy_cost(
    cfg: MagneticFieldConfig,
    missing_bend_dist: f32,
    particle_speed: f32,
    efficiency: f32,
) -> i64 {
    let total = magnetic_field_total_cost(cfg, missing_bend_dist, particle_speed);
    let eff = efficiency.max(0.1);
    (total * eff).round() as i64
}

/// Redstone comparator output for an energy buffer (`AcceleratorMagneticFieldBlockEntity`).
pub fn magnetic_field_comparator_output(amount: i64, capacity: i64) -> i32 {
    if amount <= 0 || capacity <= 0 {
        return 0;
    }
    let ratio = (amount.min(capacity) as f32) / (capacity as f32);
    (1.0 + ratio * 14.0) as i32
}

/// Checks whether a candidate position is within the allowed Manhattan distance of an accelerator component.
pub fn is_within_accelerator_area(cfg: MagneticFieldConfig, manhattan_dist: i32) -> bool {
    manhattan_dist >= 0 && manhattan_dist <= cfg.min_distance
}

/// Manhattan distance between two block positions.
pub fn manhattan_distance(a: [i32; 3], b: [i32; 3]) -> i32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
}

/// Runtime state of a placed Accelerator Magnetic Field block.
#[derive(Clone, Debug, PartialEq)]
pub struct MagneticFieldState {
    pub energy: i64,
    pub capacity: i64,
    pub target_controller: Option<[i32; 3]>,
    pub efficiency: f32,
    pub last_energy_tick: i64,
}

impl Default for MagneticFieldState {
    fn default() -> Self {
        Self {
            energy: 0,
            capacity: MAG_FIELD_BASE_CAPACITY,
            target_controller: None,
            efficiency: 1.0,
            last_energy_tick: -1,
        }
    }
}

impl MagneticFieldState {
    /// Attempts to insert up to `amount` RF (clamped by insertion rate and capacity). Returns accepted RF.
    pub fn insert_energy(&mut self, amount: i64) -> i64 {
        if amount <= 0 {
            return 0;
        }
        let room = (self.capacity - self.energy).max(0);
        let accepted = amount.min(MAG_FIELD_BASE_INSERTION).min(room);
        self.energy += accepted;
        accepted
    }

    /// Attempts to assist a particle bend on `tick`. Only charges once per tick (matching upstream mixin).
    pub fn try_assist_bend(
        &mut self,
        cfg: MagneticFieldConfig,
        tick: i64,
        missing_bend_dist: f32,
        particle_speed: f32,
    ) -> bool {
        if !cfg.enabled {
            return false;
        }
        if self.last_energy_tick == tick {
            return true;
        }
        let cost = magnetic_field_energy_cost(cfg, missing_bend_dist, particle_speed, self.efficiency);
        if self.energy >= cost {
            self.energy -= cost;
            self.last_energy_tick = tick;
            true
        } else {
            false
        }
    }

    /// Comparator signal (0..=15).
    pub fn comparator_output(&self) -> i32 {
        magnetic_field_comparator_output(self.energy, self.capacity)
    }
}

/// Motor addon bonus calculation (`AcceleratorMotorInteractionMixin`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotorAddonStats {
    pub speed_bonus: f32,
    pub energy_cost_multiplier: f32,
}

/// Returns motor addon stats for compatible addons (`speed`, `efficiency`, `efficient_speed`).
pub fn motor_addon_stats(kind: AddonType, tier: u8) -> Option<MotorAddonStats> {
    if !kind.is_motor_compatible() {
        return None;
    }
    let info = addon_info(tier)?;
    let (speed_bonus, energy_mult) = match kind {
        AddonType::Speed => (info.speed_multiplier.abs(), info.efficiency_down),
        AddonType::Efficiency => (0.0, (1.0 + info.efficiency_up).max(0.1)),
        AddonType::EfficientSpeed => (
            info.speed_multiplier.abs(),
            (1.0 + info.efficiency_up).max(0.1),
        ),
        _ => return None,
    };
    Some(MotorAddonStats {
        speed_bonus: speed_bonus.clamp(0.0, 10.0),
        energy_cost_multiplier: energy_mult.max(0.1),
    })
}

/// Calculates next particle velocity after passing a motor with `speed_bonus` (clamped 0..=10).
pub fn motor_next_velocity(current_velocity: i64, speed_bonus: f32) -> i64 {
    let bonus = speed_bonus.clamp(0.0, 10.0);
    ((current_velocity as f32) + (1.0 + bonus)) as i64
}

/// Calculates energy cost to accelerate a particle given base RF cost and efficiency multiplier.
pub fn motor_energy_cost(base_cost: f64, energy_cost_multiplier: f32) -> i64 {
    (base_cost * f64::from(energy_cost_multiplier.max(0.1))).round().max(0.0) as i64
}

/// Comparison mode for `AcceleratorSpeedSensorBlockEntity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorComparison {
    GreaterOrEqual,
    LessOrEqual,
}

impl SensorComparison {
    pub fn parse(raw: &str) -> Option<Self> {
        match strip_mod_or_vanilla_ns(raw) {
            "greater" | "gte" | "ge" => Some(SensorComparison::GreaterOrEqual),
            "less" | "lte" | "le" => Some(SensorComparison::LessOrEqual),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            SensorComparison::GreaterOrEqual => "greater",
            SensorComparison::LessOrEqual => "less",
        }
    }
}

/// Checks whether `enchantments` contains `minecraft:silk_touch` at level >= 1.
pub fn has_silk_touch(enchantments: &[(String, u32)]) -> bool {
    enchantments
        .iter()
        .any(|(id, level)| id == "minecraft:silk_touch" && *level > 0)
}

/// Evaluates whether breaking `infested_amethyst_block` spawns an `amethyst_fish`
/// (suppressed in creative mode or with Silk Touch / `PREVENTS_INFESTED_SPAWNS`).
pub fn should_spawn_amethyst_fish(is_creative: bool, tool_enchantments: &[(String, u32)]) -> bool {
    !is_creative && !has_silk_touch(tool_enchantments)
}

/// Runtime state of a placed Accelerator Speed Sensor block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeedSensorState {
    pub speed_limit: i32,
    pub enabled: bool,
    pub check_greater: bool,
    pub automatic_mode: bool,
    pub target_controller: Option<[i32; 3]>,
    pub last_speed: i32,
}

impl Default for SpeedSensorState {
    fn default() -> Self {
        Self {
            speed_limit: SPEED_SENSOR_DEFAULT_LIMIT,
            enabled: false,
            check_greater: true,
            automatic_mode: false,
            target_controller: None,
            last_speed: 0,
        }
    }
}

impl SpeedSensorState {
    /// Attempts to link a controller block position, enforcing max Manhattan distance (128).
    pub fn link_controller(&mut self, sensor_pos: [i32; 3], controller_pos: [i32; 3]) -> Result<i32, i32> {
        let dist = manhattan_distance(sensor_pos, controller_pos);
        if dist > SPEED_SENSOR_MAX_DISTANCE {
            return Err(dist);
        }
        self.target_controller = Some(controller_pos);
        self.enabled = true;
        Ok(dist)
    }

    /// Whether the sensor emits redstone power (15) for the observed particle speed.
    pub fn should_emit_redstone(&self, particle_speed: i32) -> bool {
        if !self.enabled || self.target_controller.is_none() {
            return false;
        }
        if self.check_greater {
            particle_speed >= self.speed_limit
        } else {
            particle_speed <= self.speed_limit
        }
    }

    /// Redstone signal strength (0 or 15).
    pub fn redstone_power(&self, particle_speed: i32) -> i32 {
        if self.should_emit_redstone(particle_speed) {
            15
        } else {
            0
        }
    }

    /// Records the latest observed particle speed and returns the resulting redstone signal.
    pub fn set_observed_speed(&mut self, speed: i32) -> i32 {
        self.last_speed = speed.max(0);
        self.redstone_power(self.last_speed)
    }

    /// Redstone signal strength for the last observed particle speed.
    pub fn current_redstone_power(&self) -> i32 {
        self.redstone_power(self.last_speed)
    }
}

/// Target reference stored by `AdvancedTargetDesignator`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetRef {
    pub pos: [i32; 3],
    pub dimension: String,
}

impl TargetRef {
    pub fn new(pos: [i32; 3], dimension: impl Into<String>) -> Self {
        Self {
            pos,
            dimension: dimension.into(),
        }
    }

    /// Returns true if target dimension differs from `current_dimension`.
    pub fn is_cross_dimensional(&self, current_dimension: &str) -> bool {
        self.dimension != current_dimension
    }

    /// Human-readable short display string.
    pub fn format_short(&self) -> String {
        format!(
            "{} @ [{}, {}, {}]",
            self.dimension, self.pos[0], self.pos[1], self.pos[2]
        )
    }
}

/// Cardinal horizontal directions for `FramePlacerPacket.getOffsetPosition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardinalDir {
    North,
    South,
    East,
    West,
}

impl CardinalDir {
    pub fn from_yaw(yaw_deg: f32) -> Self {
        let norm = yaw_deg.rem_euclid(360.0);
        if (45.0..135.0).contains(&norm) {
            CardinalDir::West
        } else if (135.0..225.0).contains(&norm) {
            CardinalDir::North
        } else if (225.0..315.0).contains(&norm) {
            CardinalDir::East
        } else {
            CardinalDir::South
        }
    }
}

/// Offsets `start` along `(dx, dz)` relative to `facing` (horizontal plane).
pub fn offset_position(facing: CardinalDir, start: [i32; 3], right: i32, forward: i32) -> [i32; 3] {
    match facing {
        CardinalDir::North => [start[0] + right, start[1], start[2] - forward],
        CardinalDir::South => [start[0] - right, start[1], start[2] + forward],
        CardinalDir::East => [start[0] + forward, start[1], start[2] + right],
        CardinalDir::West => [start[0] - forward, start[1], start[2] - right],
    }
}

/// Computes the perimeter coordinates of a machine frame rectangle (`FramePlacerPacket`).
/// Dimensions are clamped to `1..=64` for safety.
pub fn frame_perimeter_positions(
    facing: CardinalDir,
    start: [i32; 3],
    x_dim: i32,
    y_dim: i32,
    offset: i32,
) -> Vec<[i32; 3]> {
    let w = x_dim.clamp(1, 64);
    let h = y_dim.clamp(1, 64);
    let origin = offset_position(facing, start, -offset, 0);
    let mut out = Vec::new();
    for x in 0..w {
        for y in 0..h {
            if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                out.push(offset_position(facing, origin, x, y));
            }
        }
    }
    out
}

/// Canonical list of all 52 block IDs declared by this port.
pub fn all_block_ids() -> Vec<String> {
    let mut ids = Vec::with_capacity(52);
    for kind in AddonType::TIERED {
        for tier in MIN_ADDON_TIER..=MAX_ADDON_TIER {
            ids.push(format!("{MOD_ID}:addon_block_{}_tier_{tier}", kind.as_str()));
        }
    }
    ids.push(BLOCK_CROSS_DIMENSIONAL_ADDON.to_string());
    ids.push(BLOCK_MAGNETIC_FIELD.to_string());
    ids.push(BLOCK_INFESTED_AMETHYST.to_string());
    ids.push(BLOCK_SPEED_SENSOR.to_string());
    ids.sort();
    ids
}

/// Canonical list of all 3 standalone item IDs declared by this port.
pub const STANDALONE_ITEM_IDS: [&str; 3] = [
    ITEM_ADVANCED_TARGET_DESIGNATOR,
    ITEM_AMETHYST_FISH_SPAWN_EGG,
    ITEM_FRAME_PLACER,
];

/// Aggregate server-side mod state tracked in pure Rust.
#[derive(Clone, Debug, Default)]
pub struct WorldState {
    pub tick: i64,
    pub magnetic_config: MagneticFieldConfig,
    pub drone_config: DimensionalDroneConfig,
    pub jetpack_config: ExoJetPackConfig,
    pub magnetic_fields: BTreeMap<[i32; 3], MagneticFieldState>,
    pub speed_sensors: BTreeMap<[i32; 3], SpeedSensorState>,
    pub designator_targets: BTreeMap<u128, TargetRef>,
}

impl WorldState {
    /// Returns mutable reference to the sensor state at `pos`, inserting default if absent.
    pub fn sensor_mut(&mut self, pos: [i32; 3]) -> &mut SpeedSensorState {
        self.speed_sensors.entry(pos).or_default()
    }

    /// Removes any saved sensor state at `pos` when the block is broken.
    pub fn remove_sensor(&mut self, pos: [i32; 3]) -> Option<SpeedSensorState> {
        self.speed_sensors.remove(&pos)
    }

    /// Returns mutable reference to the magnetic field state at `pos`, inserting default if absent.
    pub fn mag_field_mut(&mut self, pos: [i32; 3]) -> &mut MagneticFieldState {
        self.magnetic_fields.entry(pos).or_default()
    }

    /// Removes any saved magnetic field state at `pos` when the block is broken.
    pub fn remove_mag_field(&mut self, pos: [i32; 3]) -> Option<MagneticFieldState> {
        self.magnetic_fields.remove(&pos)
    }

    /// Stores a player's `advanced_target_designator` target binding.
    pub fn set_designator_target(&mut self, player: u128, target: TargetRef) {
        self.designator_targets.insert(player, target);
    }

    /// Clears a player's `advanced_target_designator` target binding, returning the old one.
    pub fn clear_designator_target(&mut self, player: u128) -> Option<TargetRef> {
        self.designator_targets.remove(&player)
    }

    /// Formats a short status line describing this mod's registry footprint and live state counts.
    pub fn info_summary(&self) -> String {
        format!(
            "{MOD_ID} v0.1.0-alpha.1: blocks={}, items={}, sensors={}, mag_fields={}, bindings={}, tick={}",
            all_block_ids().len(),
            all_block_ids().len() + STANDALONE_ITEM_IDS.len(),
            self.speed_sensors.len(),
            self.magnetic_fields.len(),
            self.designator_targets.len(),
            self.tick
        )
    }
}
