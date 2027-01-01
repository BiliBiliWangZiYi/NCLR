//! Pure domain rules for Create Gadgets & Gizmos Bundled (`createthrusters_bundled`).
//!
//! Zero Horizon types live in this module so every formula, clamp, fuel lookup, and
//! state machine is unit-tested standalone in `tests/logic`.
//!
//! Numeric constants and scaling laws match `CTConfigs` / `ThrusterBlockEntity` /
//! `AlternatorBlockEntity` / `IndustrialMotorBlockEntity` / `SmartBatteryBlockEntity` /
//! `SmartTankBlockEntity` / `default-fuels.json` from Gadgets & Gizmos 2.0-pre-release-4.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "createthrusters_bundled";

// --- Exact config defaults (CTConfigs$Common / CTConfigs$Server) ---

pub const THRUSTER_BASE_THRUST: f64 = 900.0;
pub const THRUSTER_BASE_AIRFLOW: f64 = 80.0;
pub const THRUSTER_BASE_FUEL_USE_PER_TICK: f64 = 5.6;
pub const THRUSTER_FUEL_THROTTLE_EXPONENT: f64 = 1.35;
/// Verified from `ThrusterBlockEntity.FUEL_CAPACITY`.
pub const THRUSTER_FUEL_CAPACITY_MB: f64 = 16_000.0;
/// Verified from `ThrusterBlockEntity.DEFAULT_BEAM_COLOR` (`16726586`).
pub const THRUSTER_DEFAULT_BEAM_COLOR: u32 = 0xFF_3A_3A;
/// Verified from `ThrusterBlockEntity` exhaust damage constants.
pub const THRUSTER_FIRE_DAMAGE: f32 = 2.0;
pub const THRUSTER_SMELTING_DAMAGE: f32 = 4.0;
pub const THRUSTER_HAUNTING_DAMAGE: f32 = 2.0;
pub const THRUSTER_FIRE_SECONDS: f32 = 4.0;
pub const THRUSTER_SMOKING_FIRE_SECONDS: f32 = 2.0;
pub const THRUSTER_SMELTING_FIRE_SECONDS: f32 = 10.0;
pub const BEAM_THRUST_MULTIPLIER: f64 = 1.5;
pub const OXIDIZED_FUEL_THRUST_MULTIPLIER: f64 = 1.5;
pub const PROPULSION_OXIDIZED_BONUS_SHARE: f64 = 0.45;
pub const DENSE_FUEL_EFFICIENCY_MULTIPLIER: f64 = 1.45;
pub const LIGHT_FUEL_EFFICIENCY_MULTIPLIER: f64 = 1.0;
pub const FOCUSED_MODE_FE_PER_TICK: f64 = 30.0;
pub const FOCUSED_MODE_FE_CAPACITY: u64 = 100_000;
pub const PROPULSION_UPGRADE_MAX_MULTIPLIER: f64 = 32.0;

pub const RCS_THRUSTER_MAX_THRUST: f64 = 215.0;

pub const REFERENCE_RPM: f64 = 256.0;
pub const FE_AT_MAX_RPM: i64 = 5_883;
pub const MAX_STRESS: f64 = 96_800.0;
pub const ELECTRIC_MOTOR_RPM_RANGE: i32 = 256;
pub const ELECTRIC_MOTOR_MIN_CONSUMPTION: i64 = 8;
pub const ELECTRIC_MOTOR_MAX_INPUT: i64 = 5_000;
pub const ELECTRIC_MOTOR_CAPACITY: u64 = 5_000;
pub const ELECTRIC_MOTOR_DEFAULT_TARGET_RPM: f64 = 128.0;

pub const ALTERNATOR_MAX_OUTPUT: i64 = 5_000;
pub const ALTERNATOR_CAPACITY: u64 = 5_000;
pub const ALTERNATOR_EFFICIENCY: f64 = 0.85;

pub const SMART_BATTERY_SINGLE_CAPACITY: u64 = 10_000_000;
pub const SMART_BATTERY_FULL_CAPACITY: u64 = 5_000_000_000;
pub const SMART_BATTERY_FULL_BLOCKS: u32 = 81;

pub const CREATE_TANK_MB_PER_BLOCK: u64 = 8_000;
pub const SMART_TANK_CAPACITY_MULTIPLIER: u64 = 2;
pub const SMART_TANK_MB_PER_BLOCK: u64 = CREATE_TANK_MB_PER_BLOCK * SMART_TANK_CAPACITY_MULTIPLIER;

pub const BEARING_MAX_PIVOT_ANGLE_DEG: f64 = 90.0;
pub const BEARING_SMOOTHING: f64 = 0.25;
pub const BEARING_DEBOUNCE_TICKS: u32 = 2;
pub const GEARBOX_MAX_STATIC_ANGLE_DEG: f64 = 90.0;

pub const GYROSCOPE_LINK_RANGE: i32 = 128;
pub const VIRTUAL_ORIENTATION_TIMEOUT_TICKS: u32 = 40;
pub const CONTROLLER_MAX_TILT_DEG: f64 = 45.0;

pub const SCISSOR_PISTON_MAX_RANGE: i32 = 32;
pub const GANTRY_BELT_WHEEL_MAX_DISTANCE: i32 = 64;

pub const ENTITY_LAUNCHER_MAX_KNOCKBACK: f64 = 4.0;
pub const ENTITY_LAUNCHER_GRAPPLE_REEL_VEL: f64 = 0.62;
pub const ENTITY_LAUNCHER_GRAPPLE_SLACK_VEL: f64 = 0.18;
pub const ENTITY_LAUNCHER_GRAPPLE_MAX_VEL: f64 = 0.78;
pub const ENTITY_LAUNCHER_GRAPPLE_SWING_ACCEL: f64 = 0.045;

pub const ZIPLINE_INERTIA_DAMPING: f64 = 0.45;
pub const ADVANCED_CONTROLLER_MAX_NODES: usize = 512;

/// Scorching oxidized solid fuel cools in 30 seconds (600 ticks) and hurts every 20 ticks.
pub const SCORCH_COOL_TICKS: u32 = 600;
pub const SCORCH_DAMAGE_INTERVAL_TICKS: u32 = 20;
pub const SCORCH_FIRE_DAMAGE: f32 = 1.0;

/// Fuel oxidizer ticks required to oxidize one charge.
pub const OXIDIZER_PROCESS_TICKS: u32 = 100;

/// Validate a Horizon / mod identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Propulsion upgrade thrust multiplier for tier 0..=4.
/// Tier 0 = 1x, Tier 1 = 2x, Tier 2 = 4x, Tier 3 = 8x, Tier 4 = 16x.
pub fn propulsion_upgrade_multiplier(tier: u8) -> f64 {
    let raw: f64 = match tier {
        0 => 1.0,
        1 => 2.0,
        2 => 4.0,
        3 => 8.0,
        _ => 16.0,
    };
    raw.min(PROPULSION_UPGRADE_MAX_MULTIPLIER)
}

/// Propulsion upgrade fuel cost multiplier for tier 0..=4.
/// Matches `ThrusterBlockEntity.getPropulsionUpgradeFuelCostMultiplierForTier`:
/// T1=2x, T2=6x, T3=10x, T4=18x.
pub fn propulsion_upgrade_fuel_cost_multiplier(tier: u8) -> f64 {
    match tier {
        0 => 1.0,
        1 => 2.0,
        2 => 6.0,
        3 => 10.0,
        _ => 18.0,
    }
}

/// Processing upgrade fuel drain multiplier for tier 0..=4.
/// Matches `ThrusterBlockEntity.getUpgradeFuelDrainMultiplier`:
/// T1=1.25x, T2=1.5x, T3=2.0x, T4=2.5x.
pub fn processing_upgrade_fuel_drain_multiplier(tier: u8) -> f64 {
    match tier {
        0 => 1.0,
        1 => 1.25,
        2 => 1.5,
        3 => 2.0,
        _ => 2.5,
    }
}

/// Processing upgrade full-throttle speed multiplier for tier 0..=4.
/// Matches `ThrusterBlockEntity.getUpgradeProcessingFullThrottleMultiplier`:
/// T1=0.5x, T2=1.0x, T3=1.5x, T4=2.0x.
pub fn processing_upgrade_speed_multiplier(tier: u8) -> f64 {
    match tier {
        0 => 0.0,
        1 => 0.5,
        2 => 1.0,
        3 => 1.5,
        _ => 2.0,
    }
}

/// Thruster operating mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThrusterMode {
    Standard,
    Focused,
    Peaceful,
    Combat,
    Soul,
}

impl ThrusterMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Focused => "focused",
            Self::Peaceful => "peaceful",
            Self::Combat => "combat",
            Self::Soul => "soul",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Standard => Self::Focused,
            Self::Focused => Self::Peaceful,
            Self::Peaceful => Self::Combat,
            Self::Combat => Self::Soul,
            Self::Soul => Self::Standard,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "standard" | "normal" => Some(Self::Standard),
            "focused" => Some(Self::Focused),
            "peaceful" => Some(Self::Peaceful),
            "combat" => Some(Self::Combat),
            "soul" => Some(Self::Soul),
            _ => None,
        }
    }
}

/// Thruster processing upgrade type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessingUpgradeType {
    None,
    Smelting,
    Smoking,
    Haunting,
}

impl ProcessingUpgradeType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Smelting => "smelting",
            Self::Smoking => "smoking",
            Self::Haunting => "haunting",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "none" => Some(Self::None),
            "smelting" => Some(Self::Smelting),
            "smoking" => Some(Self::Smoking),
            "haunting" => Some(Self::Haunting),
            _ => None,
        }
    }
}

/// Exhaust `(damage, fire_seconds)` for an active thruster based on mode & processing upgrade.
/// Matches `ThrusterBlockEntity` constants (`THRUSTER_FIRE_DAMAGE`, `THRUSTER_SMELTING_DAMAGE`,
/// `THRUSTER_HAUNTING_DAMAGE`, `THRUSTER_FIRE_SECONDS`, `THRUSTER_SMOKING_FIRE_SECONDS`,
/// `THRUSTER_SMELTING_FIRE_SECONDS`).
pub fn thruster_exhaust_damage(mode: ThrusterMode, processing: ProcessingUpgradeType) -> (f32, f32) {
    if mode == ThrusterMode::Peaceful {
        return (0.0, 0.0);
    }
    match processing {
        ProcessingUpgradeType::Smelting => (THRUSTER_SMELTING_DAMAGE, THRUSTER_SMELTING_FIRE_SECONDS),
        ProcessingUpgradeType::Smoking => (THRUSTER_FIRE_DAMAGE, THRUSTER_SMOKING_FIRE_SECONDS),
        ProcessingUpgradeType::Haunting => (THRUSTER_HAUNTING_DAMAGE, THRUSTER_FIRE_SECONDS),
        ProcessingUpgradeType::None => (THRUSTER_FIRE_DAMAGE, THRUSTER_FIRE_SECONDS),
    }
}

/// Fluid or solid fuel profile matching `createthrusters/default-fuels.json`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FuelProfile {
    pub id: &'static str,
    pub burn_time_ticks: u32,
    pub weight: f64,
    pub propulsion: f64,
    pub oxidized: bool,
    pub infinite_burn: bool,
}

/// Complete fuel profile table extracted from `createthrusters/default-fuels.json`
/// (29 unique fluid fuels excluding `flowing_*` duplicates + 10 solid fuels).
pub const DEFAULT_FUEL_PROFILES: &[FuelProfile] = &[
    // Fluid fuels
    FuelProfile { id: "minecraft:lava", burn_time_ticks: 180, weight: 1.0, propulsion: 1.0, oxidized: false, infinite_burn: false },
    FuelProfile { id: "createaddition:seed_oil", burn_time_ticks: 180, weight: 1.45, propulsion: 1.0, oxidized: false, infinite_burn: false },
    FuelProfile { id: "createaddition:bioethanol", burn_time_ticks: 180, weight: 0.7, propulsion: 0.5, oxidized: false, infinite_burn: false },
    FuelProfile { id: "ad_astra:fuel", burn_time_ticks: 180, weight: 1.45, propulsion: 1.25, oxidized: false, infinite_burn: false },
    FuelProfile { id: "immersiveengineering:biodiesel", burn_time_ticks: 180, weight: 0.7, propulsion: 1.0, oxidized: false, infinite_burn: false },
    FuelProfile { id: "pneumaticcraft:ethanol", burn_time_ticks: 180, weight: 0.7, propulsion: 0.5, oxidized: false, infinite_burn: false },
    FuelProfile { id: "createdieselgenerators:crude_oil", burn_time_ticks: 120, weight: 1.2, propulsion: 0.65, oxidized: false, infinite_burn: false },
    FuelProfile { id: "createdieselgenerators:diesel", burn_time_ticks: 180, weight: 1.2, propulsion: 1.5, oxidized: false, infinite_burn: false },
    FuelProfile { id: "createdieselgenerators:biodiesel", burn_time_ticks: 180, weight: 1.2, propulsion: 1.0, oxidized: false, infinite_burn: false },
    FuelProfile { id: "createdieselgenerators:gasoline", burn_time_ticks: 180, weight: 1.2, propulsion: 1.0, oxidized: false, infinite_burn: false },
    FuelProfile { id: "createdieselgenerators:ethanol", burn_time_ticks: 180, weight: 1.2, propulsion: 0.5, oxidized: false, infinite_burn: false },
    FuelProfile { id: "createdieselgenerators:plant_oil", burn_time_ticks: 180, weight: 1.2, propulsion: 0.5, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:lpg", burn_time_ticks: 180, weight: 0.7, propulsion: 0.75, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:butane", burn_time_ticks: 180, weight: 0.65, propulsion: 0.7, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:propane", burn_time_ticks: 180, weight: 0.7, propulsion: 0.8, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:hydrogen", burn_time_ticks: 180, weight: 0.35, propulsion: 1.15, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:furnace_gas", burn_time_ticks: 180, weight: 0.3, propulsion: 0.3, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:gasoline", burn_time_ticks: 180, weight: 1.0, propulsion: 1.0, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:diesel", burn_time_ticks: 180, weight: 0.8, propulsion: 1.35, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:naphtha", burn_time_ticks: 180, weight: 0.7, propulsion: 1.3, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:kerosene", burn_time_ticks: 180, weight: 1.0, propulsion: 1.35, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:creosote", burn_time_ticks: 180, weight: 0.4, propulsion: 0.5, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:napalm", burn_time_ticks: 120, weight: 0.75, propulsion: 1.8, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:crude_oil", burn_time_ticks: 120, weight: 1.2, propulsion: 0.55, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:heavy_oil", burn_time_ticks: 120, weight: 1.25, propulsion: 0.45, oxidized: false, infinite_burn: false },
    FuelProfile { id: "tfmg:lubrication_oil", burn_time_ticks: 120, weight: 0.9, propulsion: 0.25, oxidized: false, infinite_burn: false },
    FuelProfile { id: "oritech:still_fuel", burn_time_ticks: 180, weight: 1.8, propulsion: 1.7, oxidized: false, infinite_burn: false },
    FuelProfile { id: "oritech:still_biofuel", burn_time_ticks: 120, weight: 0.75, propulsion: 0.8, oxidized: false, infinite_burn: false },
    FuelProfile { id: "#c:fuels", burn_time_ticks: 180, weight: 1.0, propulsion: 1.0, oxidized: false, infinite_burn: false },
    // Solid fuels
    FuelProfile { id: "minecraft:coal_block", burn_time_ticks: 16_000, weight: 1.0, propulsion: 1.0, oxidized: false, infinite_burn: false },
    FuelProfile { id: "minecraft:coal", burn_time_ticks: 1_600, weight: 1.0, propulsion: 1.0, oxidized: false, infinite_burn: false },
    FuelProfile { id: "minecraft:charcoal", burn_time_ticks: 1_600, weight: 1.0, propulsion: 1.0, oxidized: false, infinite_burn: false },
    FuelProfile { id: "minecraft:blaze_rod", burn_time_ticks: 2_400, weight: 1.0, propulsion: 1.0, oxidized: false, infinite_burn: false },
    FuelProfile { id: "minecraft:magma_cream", burn_time_ticks: 1_500, weight: 1.0, propulsion: 1.0, oxidized: false, infinite_burn: false },
    FuelProfile { id: "minecraft:blaze_powder", burn_time_ticks: 1_200, weight: 1.0, propulsion: 1.0, oxidized: false, infinite_burn: false },
    FuelProfile { id: "minecraft:dried_kelp", burn_time_ticks: 40, weight: 1.0, propulsion: 0.005, oxidized: false, infinite_burn: false },
    FuelProfile { id: "create:blaze_cake", burn_time_ticks: 19_200, weight: 1.0, propulsion: 1.2, oxidized: false, infinite_burn: false },
    FuelProfile { id: "create:creative_blaze_cake", burn_time_ticks: 0, weight: 1.0, propulsion: 1.5, oxidized: false, infinite_burn: true },
    FuelProfile { id: "createthrusters_bundled:oxidized_solid_fuel", burn_time_ticks: 3_200, weight: 1.0, propulsion: 1.5, oxidized: true, infinite_burn: false },
    FuelProfile { id: "createthrusters_bundled:oxidized_creative_blaze_cake", burn_time_ticks: 0, weight: 1.0, propulsion: 1.5, oxidized: true, infinite_burn: true },
];

/// Look up a fluid/solid fuel profile by id.
pub fn lookup_fuel_profile(id: &str) -> Option<FuelProfile> {
    DEFAULT_FUEL_PROFILES.iter().copied().find(|p| p.id == id)
}

/// Complete simulation state for a single Thruster block entity.
#[derive(Debug, Clone, PartialEq)]
pub struct ThrusterState {
    pub enabled: bool,
    pub throttle: f64, // 0.0..=1.0
    pub mode: ThrusterMode,
    pub propulsion_tier: u8,
    pub processing_type: ProcessingUpgradeType,
    pub processing_tier: u8,
    pub oxidized_propellant: bool,
    pub infinite_solid_fuel: bool,
    pub solid_fuel_ticks: u32,
    pub fuel_mb: f64,
    pub fuel_capacity_mb: f64,
    pub energy_fe: u64,
    pub energy_capacity_fe: u64,
    pub fuel_propulsion: f64,
    pub fuel_weight: f64,
    pub beam_color: u32,
}

impl Default for ThrusterState {
    fn default() -> Self {
        Self {
            enabled: false,
            throttle: 0.0,
            mode: ThrusterMode::Standard,
            propulsion_tier: 0,
            processing_type: ProcessingUpgradeType::None,
            processing_tier: 0,
            oxidized_propellant: false,
            infinite_solid_fuel: false,
            solid_fuel_ticks: 0,
            fuel_mb: 0.0,
            fuel_capacity_mb: THRUSTER_FUEL_CAPACITY_MB,
            energy_fe: 0,
            energy_capacity_fe: FOCUSED_MODE_FE_CAPACITY,
            fuel_propulsion: 1.0,
            fuel_weight: 1.0,
            beam_color: THRUSTER_DEFAULT_BEAM_COLOR,
        }
    }
}

impl ThrusterState {
    pub fn set_throttle(&mut self, throttle: f64) {
        self.throttle = if throttle.is_finite() { throttle.clamp(0.0, 1.0) } else { 0.0 };
    }

    pub fn set_propulsion_tier(&mut self, tier: u8) {
        self.propulsion_tier = tier.min(4);
    }

    pub fn set_processing_upgrade(&mut self, kind: ProcessingUpgradeType, tier: u8) {
        self.processing_type = kind;
        self.processing_tier = if kind == ProcessingUpgradeType::None { 0 } else { tier.clamp(1, 4) };
    }

    pub fn has_fuel(&self) -> bool {
        if self.mode == ThrusterMode::Focused {
            self.energy_fe >= self.required_beam_fe_per_tick()
        } else {
            self.infinite_solid_fuel || self.solid_fuel_ticks > 0 || self.fuel_mb > 0.0
        }
    }

    pub fn is_active(&self) -> bool {
        self.enabled && self.throttle > 0.0 && self.has_fuel()
    }

    pub fn processing_fuel_drain_multiplier(&self) -> f64 {
        let proc_mult = if self.processing_type != ProcessingUpgradeType::None {
            processing_upgrade_fuel_drain_multiplier(self.processing_tier)
        } else {
            1.0
        };
        proc_mult * propulsion_upgrade_fuel_cost_multiplier(self.propulsion_tier)
    }

    /// Required FE/tick when in `Focused` mode.
    pub fn required_beam_fe_per_tick(&self) -> u64 {
        (FOCUSED_MODE_FE_PER_TICK * self.processing_fuel_drain_multiplier()).max(1.0) as u64
    }

    /// Fluid fuel consumption in mB/tick for current throttle, mode, and upgrades.
    pub fn fuel_use_per_tick(&self) -> f64 {
        if self.mode == ThrusterMode::Focused
            || !self.enabled
            || self.throttle <= 0.0
            || self.infinite_solid_fuel
            || self.solid_fuel_ticks > 0
        {
            return 0.0;
        }
        let efficiency = if self.fuel_weight >= 1.2 {
            DENSE_FUEL_EFFICIENCY_MULTIPLIER
        } else {
            LIGHT_FUEL_EFFICIENCY_MULTIPLIER
        };
        let throttled = self.throttle.powf(THRUSTER_FUEL_THROTTLE_EXPONENT);
        (THRUSTER_BASE_FUEL_USE_PER_TICK * throttled * self.processing_fuel_drain_multiplier())
            / efficiency.max(0.01)
    }

    /// Effective thrust output in Newton-equivalent game units.
    pub fn effective_thrust(&self) -> f64 {
        if !self.is_active() {
            return 0.0;
        }
        let mut thrust = THRUSTER_BASE_THRUST
            * self.throttle
            * propulsion_upgrade_multiplier(self.propulsion_tier);
        if self.mode == ThrusterMode::Focused {
            thrust *= BEAM_THRUST_MULTIPLIER;
        } else {
            thrust *= self.fuel_propulsion;
        }
        if self.oxidized_propellant {
            thrust *= OXIDIZED_FUEL_THRUST_MULTIPLIER;
        }
        thrust
    }

    /// Effective airflow output scaled by throttle.
    pub fn effective_airflow(&self) -> f64 {
        if !self.is_active() {
            return 0.0;
        }
        THRUSTER_BASE_AIRFLOW * self.throttle
    }

    /// Processing speed multiplier scaled by current throttle.
    pub fn processing_speed_multiplier(&self) -> f64 {
        if !self.is_active() || self.processing_type == ProcessingUpgradeType::None {
            return 0.0;
        }
        processing_upgrade_speed_multiplier(self.processing_tier) * self.throttle
    }

    /// Advance the thruster by one server tick, consuming FE/solid/liquid fuel.
    /// Returns true if the thruster fired during this tick.
    pub fn step_tick(&mut self) -> bool {
        if !self.is_active() {
            return false;
        }
        if self.mode == ThrusterMode::Focused {
            let need = self.required_beam_fe_per_tick();
            if self.energy_fe < need {
                return false;
            }
            self.energy_fe -= need;
            return true;
        }
        if self.infinite_solid_fuel {
            return true;
        }
        if self.solid_fuel_ticks > 0 {
            self.solid_fuel_ticks -= 1;
            return true;
        }
        let drain = self.fuel_use_per_tick();
        if self.fuel_mb <= 0.0 {
            return false;
        }
        self.fuel_mb = (self.fuel_mb - drain).max(0.0);
        true
    }
}

/// Convenience helper for command/UI readouts.
pub fn compute_thruster_summary(throttle_pct: i32, propulsion_tier: u8, focused: bool) -> (f64, f64, u64) {
    let mut t = ThrusterState::default();
    t.enabled = true;
    t.set_throttle(f64::from(throttle_pct.clamp(0, 100)) / 100.0);
    t.set_propulsion_tier(propulsion_tier.min(4));
    if focused {
        t.mode = ThrusterMode::Focused;
        t.energy_fe = FOCUSED_MODE_FE_CAPACITY;
    } else {
        t.fuel_mb = t.fuel_capacity_mb;
    }
    (t.effective_thrust(), t.fuel_use_per_tick(), if focused { t.required_beam_fe_per_tick() } else { 0 })
}

/// RCS thruster state (creative or standard).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RcsThrusterState {
    pub throttle: f64,
    pub creative: bool,
    pub powered: bool,
}

impl RcsThrusterState {
    pub fn thrust(&self) -> f64 {
        if !self.powered {
            return 0.0;
        }
        let t = if self.creative { 1.0 } else { self.throttle.clamp(0.0, 1.0) };
        RCS_THRUSTER_MAX_THRUST * t
    }
}

/// RCS normalized throttle from shaft RPM (`FULL_POWER_RPM = 256.0`).
pub fn rcs_throttle_from_rpm(rpm: f64, creative: bool) -> f64 {
    if creative {
        return 1.0;
    }
    if !rpm.is_finite() {
        return 0.0;
    }
    (rpm.abs() / REFERENCE_RPM).clamp(0.0, 1.0)
}

/// Industrial Alternator state (converts shaft RPM to FE).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlternatorState {
    pub rpm: f64,
    pub stored_fe: u64,
    pub last_generated_fe: i64,
}

impl Default for AlternatorState {
    fn default() -> Self {
        Self { rpm: 0.0, stored_fe: 0, last_generated_fe: 0 }
    }
}

/// Exact FE/tick produced by the Industrial Alternator for a given RPM.
pub fn alternator_fe_per_tick(rpm: f64) -> i64 {
    let abs_rpm = if rpm.is_finite() { rpm.abs().min(REFERENCE_RPM) } else { 0.0 };
    if abs_rpm <= 0.0 {
        return 0;
    }
    let raw = (FE_AT_MAX_RPM as f64) * (abs_rpm / REFERENCE_RPM) * ALTERNATOR_EFFICIENCY;
    (raw.round() as i64).clamp(0, ALTERNATOR_MAX_OUTPUT)
}

/// Stress impact applied by the Industrial Alternator at a given RPM.
pub fn alternator_stress_impact(rpm: f64) -> f64 {
    let abs_rpm = if rpm.is_finite() { rpm.abs().min(REFERENCE_RPM) } else { 0.0 };
    if abs_rpm <= 0.0 {
        return 0.0;
    }
    (MAX_STRESS / REFERENCE_RPM) * abs_rpm
}

impl AlternatorState {
    pub fn tick(&mut self) -> i64 {
        let generated = alternator_fe_per_tick(self.rpm);
        self.last_generated_fe = generated;
        self.stored_fe = (self.stored_fe + generated as u64).min(ALTERNATOR_CAPACITY);
        generated
    }
}

/// Exact FE/tick consumed by the Industrial Motor at `rpm`.
/// Matches `IndustrialMotorBlockEntity.getEnergyConsumptionRate`:
/// `0` if `|rpm| <= 0`, else `max(min_consumption, ceil(fe_at_max_rpm * |rpm| / 256.0))`.
pub fn motor_energy_consumption(rpm: f64) -> i64 {
    let abs_rpm = if rpm.is_finite() { rpm.abs() } else { 0.0 };
    if abs_rpm <= 0.0 {
        return 0;
    }
    let scaled = ((FE_AT_MAX_RPM as f64) * (abs_rpm / REFERENCE_RPM)).ceil() as i64;
    scaled.max(ELECTRIC_MOTOR_MIN_CONSUMPTION)
}

/// Base stress capacity per RPM for the Industrial Motor.
/// Matches `IndustrialMotorBlockEntity.computeStressCapacityBase`.
pub fn motor_stress_capacity_base(rpm: f64) -> f64 {
    if !rpm.is_finite() || rpm <= 0.0 {
        return 0.0;
    }
    MAX_STRESS / REFERENCE_RPM
}

/// Industrial Motor state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndustrialMotorState {
    pub enabled: bool,
    pub target_rpm: f64,
    pub stored_fe: u64,
    pub active: bool,
    pub last_consumption_fe: i64,
}

impl Default for IndustrialMotorState {
    fn default() -> Self {
        Self {
            enabled: false,
            target_rpm: ELECTRIC_MOTOR_DEFAULT_TARGET_RPM,
            stored_fe: 0,
            active: false,
            last_consumption_fe: 0,
        }
    }
}

impl IndustrialMotorState {
    pub fn set_target_rpm(&mut self, rpm: f64) {
        if rpm.is_finite() {
            let max = f64::from(ELECTRIC_MOTOR_RPM_RANGE);
            self.target_rpm = rpm.clamp(-max, max);
        }
    }

    pub fn tick(&mut self) -> bool {
        if !self.enabled || self.target_rpm.abs() <= 0.0 {
            self.active = false;
            self.last_consumption_fe = 0;
            return false;
        }
        let cost = motor_energy_consumption(self.target_rpm);
        if self.stored_fe < cost as u64 {
            self.active = false;
            self.last_consumption_fe = 0;
            return false;
        }
        self.stored_fe -= cost as u64;
        self.active = true;
        self.last_consumption_fe = cost;
        true
    }
}

/// Smart Battery multiblock capacity scaling matching `SmartBatteryBlockEntity.capacity(int)`.
/// 1 block = 10,000,000 FE; 81 blocks = 5,000,000,000 FE (linear interpolation).
pub fn smart_battery_capacity(block_count: u32) -> u64 {
    let clamped = block_count.clamp(1, SMART_BATTERY_FULL_BLOCKS);
    let span = SMART_BATTERY_FULL_CAPACITY - SMART_BATTERY_SINGLE_CAPACITY; // 4_990_000_000
    let bonus = u64::from(clamped - 1) * span / u64::from(SMART_BATTERY_FULL_BLOCKS - 1);
    SMART_BATTERY_SINGLE_CAPACITY + bonus
}

/// Smart Battery state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmartBatteryState {
    pub block_count: u32,
    pub energy: u64,
}

impl Default for SmartBatteryState {
    fn default() -> Self {
        Self { block_count: 1, energy: 0 }
    }
}

impl SmartBatteryState {
    pub fn capacity(&self) -> u64 {
        smart_battery_capacity(self.block_count)
    }

    pub fn receive(&mut self, amount: u64) -> u64 {
        let cap = self.capacity();
        let accepted = amount.min(cap.saturating_sub(self.energy));
        self.energy += accepted;
        accepted
    }

    pub fn extract(&mut self, amount: u64) -> u64 {
        let taken = amount.min(self.energy);
        self.energy -= taken;
        taken
    }

    pub fn fill_ratio(&self) -> f64 {
        let cap = self.capacity();
        if cap == 0 { 0.0 } else { self.energy as f64 / cap as f64 }
    }
}

/// Smart Tank capacity (2x standard Create Fluid Tank = 16,000 mB per block).
pub fn smart_tank_capacity_mb(block_count: u32) -> u64 {
    u64::from(block_count.max(1)) * SMART_TANK_MB_PER_BLOCK
}

/// Bearing angle controller (Thruster Bearing / Aileron Bearing / Vector Bearing).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BearingState {
    pub current_deg: f64,
    pub target_deg: f64,
    pub max_angle_deg: f64,
    pub smoothing: f64,
    pub debounce_counter: u32,
}

impl Default for BearingState {
    fn default() -> Self {
        Self {
            current_deg: 0.0,
            target_deg: 0.0,
            max_angle_deg: BEARING_MAX_PIVOT_ANGLE_DEG,
            smoothing: BEARING_SMOOTHING,
            debounce_counter: 0,
        }
    }
}

impl BearingState {
    pub fn set_target(&mut self, deg: f64) {
        if deg.is_finite() {
            let max = self.max_angle_deg.clamp(1.0, 180.0);
            self.target_deg = deg.clamp(-max, max);
            self.debounce_counter = BEARING_DEBOUNCE_TICKS;
        }
    }

    pub fn tick(&mut self) -> f64 {
        if self.debounce_counter > 0 {
            self.debounce_counter -= 1;
            return self.current_deg;
        }
        let s = self.smoothing.clamp(0.0, 1.0);
        if s <= 0.0 {
            self.current_deg = self.target_deg;
        } else {
            self.current_deg += (self.target_deg - self.current_deg) * s;
            if (self.target_deg - self.current_deg).abs() < 0.05 {
                self.current_deg = self.target_deg;
            }
        }
        self.current_deg
    }
}

/// Gyroscope Link (Advanced Data Link) state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GyroscopeLinkState {
    pub origin: [i32; 3],
    pub linked_pos: Option<[i32; 3]>,
    pub pitch_deg: f64,
    pub roll_deg: f64,
    pub yaw_deg: f64,
    pub ticks_since_update: u32,
}

impl Default for GyroscopeLinkState {
    fn default() -> Self {
        Self {
            origin: [0, 0, 0],
            linked_pos: None,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            yaw_deg: 0.0,
            ticks_since_update: 0,
        }
    }
}

impl GyroscopeLinkState {
    pub fn is_within_range(a: [i32; 3], b: [i32; 3]) -> bool {
        let dx = i64::from(a[0]) - i64::from(b[0]);
        let dy = i64::from(a[1]) - i64::from(b[1]);
        let dz = i64::from(a[2]) - i64::from(b[2]);
        let max_sq = i64::from(GYROSCOPE_LINK_RANGE) * i64::from(GYROSCOPE_LINK_RANGE);
        dx * dx + dy * dy + dz * dz <= max_sq
    }

    pub fn try_link(&mut self, target: [i32; 3]) -> bool {
        if Self::is_within_range(self.origin, target) {
            self.linked_pos = Some(target);
            self.ticks_since_update = 0;
            true
        } else {
            false
        }
    }

    pub fn unlink(&mut self) {
        self.linked_pos = None;
        self.pitch_deg = 0.0;
        self.roll_deg = 0.0;
        self.yaw_deg = 0.0;
        self.ticks_since_update = 0;
    }

    pub fn push_orientation(&mut self, pitch: f64, roll: f64, yaw: f64) {
        self.pitch_deg = pitch.clamp(-CONTROLLER_MAX_TILT_DEG, CONTROLLER_MAX_TILT_DEG);
        self.roll_deg = roll.clamp(-CONTROLLER_MAX_TILT_DEG, CONTROLLER_MAX_TILT_DEG);
        self.yaw_deg = yaw.rem_euclid(360.0);
        self.ticks_since_update = 0;
    }

    pub fn tick(&mut self) -> bool {
        if self.linked_pos.is_none() {
            return false;
        }
        self.ticks_since_update = self.ticks_since_update.saturating_add(1);
        if self.ticks_since_update >= VIRTUAL_ORIENTATION_TIMEOUT_TICKS {
            self.pitch_deg = 0.0;
            self.roll_deg = 0.0;
            return false;
        }
        true
    }
}

/// Cooling outcome for Scorching Oxidized Solid Fuel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScorchStepResult {
    pub cooled: bool,
    pub inflict_fire_damage: bool,
}

/// Scorching Oxidized Solid Fuel cooling rule (600 ticks or instant water quench).
pub fn step_scorching_fuel(ticks_elapsed: u32, in_water: bool) -> (u32, ScorchStepResult) {
    if in_water || ticks_elapsed.saturating_add(1) >= SCORCH_COOL_TICKS {
        return (
            SCORCH_COOL_TICKS,
            ScorchStepResult { cooled: true, inflict_fire_damage: false },
        );
    }
    let next = ticks_elapsed + 1;
    let damage = next % SCORCH_DAMAGE_INTERVAL_TICKS == 0;
    (next, ScorchStepResult { cooled: false, inflict_fire_damage: damage })
}

/// Fuel Oxidizer state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FuelOxidizerState {
    pub progress_ticks: u32,
    pub input_charges: u32,
    pub output_charges: u32,
    pub active: bool,
}

impl Default for FuelOxidizerState {
    fn default() -> Self {
        Self { progress_ticks: 0, input_charges: 0, output_charges: 0, active: false }
    }
}

impl FuelOxidizerState {
    pub fn tick(&mut self) -> bool {
        if !self.active || self.input_charges == 0 {
            self.progress_ticks = 0;
            return false;
        }
        self.progress_ticks += 1;
        if self.progress_ticks >= OXIDIZER_PROCESS_TICKS {
            self.progress_ticks = 0;
            self.input_charges -= 1;
            self.output_charges += 1;
            return true;
        }
        false
    }
}

/// Scissor Piston extension controller (0..=32 blocks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScissorPistonState {
    pub extension: i32,
    pub target_extension: i32,
}

impl Default for ScissorPistonState {
    fn default() -> Self {
        Self { extension: 0, target_extension: 0 }
    }
}

impl ScissorPistonState {
    pub fn set_target(&mut self, ext: i32) {
        self.target_extension = ext.clamp(0, SCISSOR_PISTON_MAX_RANGE);
    }

    pub fn step(&mut self) -> i32 {
        if self.extension < self.target_extension {
            self.extension += 1;
        } else if self.extension > self.target_extension {
            self.extension -= 1;
        }
        self.extension
    }
}

/// Entity Launcher impulse clamping.
pub fn clamp_launcher_knockback(power: f64) -> f64 {
    if !power.is_finite() { 0.0 } else { power.clamp(0.0, ENTITY_LAUNCHER_MAX_KNOCKBACK) }
}

pub fn clamp_grapple_velocity(vel: f64) -> f64 {
    if !vel.is_finite() { 0.0 } else { vel.clamp(0.0, ENTITY_LAUNCHER_GRAPPLE_MAX_VEL) }
}

/// Powered Zipline inertia damping helper.
pub fn apply_zipline_damping(velocity: f64) -> f64 {
    velocity * (1.0 - ZIPLINE_INERTIA_DAMPING)
}

/// Advanced Control Computer node graph validation.
#[derive(Debug, Clone, Default)]
pub struct ControllerGraph {
    pub node_count: usize,
    pub edges: Vec<(usize, usize)>,
}

impl ControllerGraph {
    pub fn can_add_node(&self) -> bool {
        self.node_count < ADVANCED_CONTROLLER_MAX_NODES
    }

    pub fn add_node(&mut self) -> Option<usize> {
        if !self.can_add_node() {
            return None;
        }
        let id = self.node_count;
        self.node_count += 1;
        Some(id)
    }

    pub fn add_edge(&mut self, from: usize, to: usize) -> bool {
        if from >= self.node_count || to >= self.node_count || from == to {
            return false;
        }
        if !self.edges.contains(&(from, to)) {
            self.edges.push((from, to));
        }
        true
    }

    /// Detect directed cycles using DFS (0 = unvisited, 1 = visiting, 2 = visited).
    pub fn has_cycle(&self) -> bool {
        let mut color = vec![0u8; self.node_count];
        fn dfs(node: usize, color: &mut [u8], edges: &[(usize, usize)]) -> bool {
            color[node] = 1;
            for &(u, v) in edges {
                if u != node {
                    continue;
                }
                if color[v] == 1 {
                    return true;
                }
                if color[v] == 0 && dfs(v, color, edges) {
                    return true;
                }
            }
            color[node] = 2;
            false
        }
        for i in 0..self.node_count {
            if color[i] == 0 && dfs(i, &mut color, &self.edges) {
                return true;
            }
        }
        false
    }
}

/// Authentic `sable:mass` table for ported `createthrusters_bundled` blocks.
pub fn block_mass(id: &str) -> Option<f64> {
    let local = id.strip_prefix("createthrusters_bundled:").unwrap_or(id);
    let m = match local {
        "thruster" | "fuel_oxidizer" | "alternator" | "industrial_motor" | "ship_dock" => 1.0,
        "rcs_thruster" | "creative_rcs_thruster" | "thruster_bearing" | "aileron_bearing"
        | "vector_bearing" | "bidirectional_gearbox" | "variable_transmission"
        | "bi_directional_gearshift" | "large_ratchet_cogwheel" | "analogue_contraption_controller"
        | "ship_control_module" | "claw" | "entity_launcher_anchor"
        | "blackstone_encased_shaft" | "blackstone_encased_cogwheel" => 0.5,
        "smart_battery" | "blackstone_alloy_block" => 1.5,
        "smart_vault" => 1.25,
        "smart_tank" | "scissor_piston" | "ship_coupler" | "physics_gantry_belt_wheel"
        | "physics_gantry_carriage" | "blackstone_casing" | "blackstone_encased_large_cogwheel" => 0.75,
        "ratchet_cogwheel" | "scissor_piston_arm" | "scissor_piston_link" | "gyroscope_link"
        | "analogue_joystick" | "advanced_navigation_table" | "shipping_manifest"
        | "acc_display_block" | "universal_display_adapter" | "camera" | "powered_zipline"
        | "physics_gantry_shaft" => 0.25,
        "andesite_cable" | "double_button" | "rope_knot" => 0.1,
        "acc_display_slab" => 0.125,
        "acc_display" | "acc_display_panel" => 0.05,
        "acc_display_half_panel" => 0.025,
        "copycat_double_button" => 0.005,
        "advanced_contraption_controller" | "diagnostic_tablet" => 0.001,
        _ => return None,
    };
    Some(m)
}

/// All registered block IDs under `createthrusters_bundled`.
pub const BLOCK_COUNT: usize = 51;
/// All registered standalone item IDs under `createthrusters_bundled`.
pub const ITEM_COUNT: usize = 37;
