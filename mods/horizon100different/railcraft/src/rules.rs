//! Pure domain rules for Railcraft Reborn (`railcraft`).
//!
//! Zero Horizon types; thoroughly unit-tested standalone in `tests/logic`.
//! Constants match Railcraft Reborn 1.21.1-1.2.16 (`javap` verified).

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "railcraft";

/// Port version string.
pub const PORT_VERSION: &str = "0.1.0-alpha.1";

/// Upstream mod version targeted for behavioral parity.
pub const UPSTREAM_VERSION: &str = "1.2.16";

// ---------------------------------------------------------------------------
// Constants verified from railcraft-reborn-1.21.1-1.2.16.jar
// ---------------------------------------------------------------------------

/// Default max speed for vanilla / iron tracks (blocks/tick).
pub const IRON_TRACK_MAX_SPEED: f64 = 0.40;
/// Default max speed for strap iron & abandoned tracks (blocks/tick).
pub const STRAP_IRON_TRACK_MAX_SPEED: f64 = 0.12;
/// Minimum allowed strap iron track max speed (config range).
pub const STRAP_IRON_MIN_SPEED: f64 = 0.10;
/// Maximum allowed strap iron track max speed (config range).
pub const STRAP_IRON_MAX_SPEED: f64 = 0.30;
/// Default max speed for reinforced tracks (blocks/tick).
pub const REINFORCED_TRACK_MAX_SPEED: f64 = 0.40;
/// Default max speed for high-speed tracks (config range `0.6..=1.2`).
pub const HIGH_SPEED_DEFAULT_MAX_SPEED: f64 = 0.60;
/// Maximum configurable high-speed track speed.
pub const HIGH_SPEED_UPPER_MAX_SPEED: f64 = 1.20;
/// Speed limit used when climbing/descending a high-speed slope.
pub const HIGH_SPEED_SLOPE_SPEED: f64 = 0.45;
/// Look-ahead distance in blocks for high-speed track safety checks.
pub const HIGH_SPEED_LOOK_AHEAD: i32 = 2;
/// Minimum launch force for launcher tracks (`LauncherTrackBlockEntity.MIN_LAUNCH_FORCE`).
pub const LAUNCHER_MIN_FORCE: u8 = 5;
/// Velocity threshold below which launcher tracks impart launch velocity.
pub const LAUNCHER_THRESHOLD: f64 = 0.01;
/// Default maximum launcher track force.
pub const LAUNCHER_DEFAULT_MAX_FORCE: u8 = 30;
/// Locomotive default horsepower (`RailcraftConfig.Server.locomotiveHorsepower`).
pub const LOCOMOTIVE_DEFAULT_HORSEPOWER: f64 = 15.0;
/// Detector pulse duration in server ticks.
pub const DETECTOR_PULSE_TICKS: u32 = 20;

/// Signal lamp block light level (`SignalAspect.LAMP_LIGHT`).
pub const SIGNAL_LAMP_LIGHT: u8 = 12;
/// Delay between blink transitions (`SignalAspect.BLINK_DELAY_TICKS`).
pub const SIGNAL_BLINK_DELAY_TICKS: u32 = 16;

/// Steam boiler ambient temperature in degrees Celsius.
pub const BOILER_AMBIENT_TEMP: f32 = 20.0;
/// Temperature at which water boils into steam.
pub const BOILER_SUPERHEATED_TEMP: f32 = 100.0;
/// Low-pressure boiler max temperature (`SteamBoilerBlockEntity.HEAT_LOW`).
pub const BOILER_HEAT_LOW: f32 = 500.0;
/// High-pressure boiler max temperature (`SteamBoilerBlockEntity.HEAT_HIGH`).
pub const BOILER_HEAT_HIGH: f32 = 1000.0;
/// Low-pressure boiler ticks per cycle (`SteamBoilerBlockEntity.TICKS_LOW`).
pub const BOILER_TICKS_LOW: u32 = 16;
/// High-pressure boiler ticks per cycle (`SteamBoilerBlockEntity.TICKS_HIGH`).
pub const BOILER_TICKS_HIGH: u32 = 8;
/// Low-pressure steam output per cycle (`SteamBoilerBlockEntity.STEAM_LOW`).
pub const BOILER_STEAM_LOW: u32 = 16;
/// High-pressure steam output per cycle (`SteamBoilerBlockEntity.STEAM_HIGH`).
pub const BOILER_STEAM_HIGH: u32 = 32;
/// Steam boiler transfer rate in mB/tick (`SteamBoilerBlockEntity.TRANSFER_RATE`).
pub const BOILER_TRANSFER_RATE: u32 = 1000;
/// Creosote heat value per bucket (`data_maps/fluid/fluid_heat.json`).
pub const CREOSOTE_HEAT_PER_BUCKET: u32 = 4800;

/// Steam turbine steam consumption in mB/tick (`SteamTurbineModule.STEAM_USAGE`).
pub const TURBINE_STEAM_USAGE: u32 = 360;
/// Steam turbine charge output per tick (`SteamTurbineModule.CHARGE_OUTPUT`).
pub const TURBINE_CHARGE_OUTPUT: u32 = 225;
/// 1-in-N chance per active tick for turbine rotor wear (`ROTOR_DAMAGE_CHANCE`).
pub const TURBINE_ROTOR_DAMAGE_CHANCE: u32 = 200;

/// Crusher energy cost per tick (`CrusherModule.COST_PER_TICK`).
pub const CRUSHER_COST_PER_TICK: u32 = 80;
/// Crusher total energy cost per crafting step (`CrusherModule.COST_PER_STEP`).
pub const CRUSHER_COST_PER_STEP: u32 = 1280;

/// Steam oven steam consumption per smelting batch (`SteamOvenModule.STEAM_PER_STEP`).
pub const STEAM_OVEN_STEAM_PER_STEP: u32 = 500;
/// Steam oven total cook time in ticks (`SteamOvenModule.TOTAL_COOK_TIME`).
pub const STEAM_OVEN_TOTAL_COOK_TIME: u32 = 256;
/// Steam oven max items smelted per batch (`SteamOvenModule.ITEMS_SMELTED`).
pub const STEAM_OVEN_ITEMS_SMELTED: u32 = 9;

/// Blast furnace fuel consumed per tick (`BlastFurnaceModule.FUEL_PER_TICK`).
pub const BLAST_FURNACE_FUEL_PER_TICK: u32 = 5;

/// Water tank refill interval in ticks (`WaterCollectionModule.REFILL_INTERVAL`).
pub const WATER_TANK_REFILL_INTERVAL: u32 = 20;
/// Base water collected per sky-visible block (mB).
pub const WATER_TANK_BASE_RATE: u32 = 4;
/// Frozen biome refill multiplier (`REFILL_PENALTY_FROZEN`).
pub const WATER_TANK_FROZEN_MULT: f32 = 0.5;
/// Rain refill multiplier (`REFILL_BOOST_RAIN`).
pub const WATER_TANK_RAIN_MULT: f32 = 3.0;

/// Iron multiblock tank capacity per block in mB (`tankCapacityPerBlock = 16` buckets).
pub const IRON_TANK_CAPACITY_PER_BLOCK: u32 = 16_000;
/// Steel multiblock tank capacity per block in mB (`2 * iron`).
pub const STEEL_TANK_CAPACITY_PER_BLOCK: u32 = 32_000;

/// Furnace fuel burn times (`data/neoforge/data_maps/item/furnace_fuels.json`).
pub const FUEL_BURN_COAL_COKE: u32 = 3200;
pub const FUEL_BURN_COAL_COKE_BLOCK: u32 = 32_000;
pub const FUEL_BURN_CREOSOTE_BUCKET: u32 = 800;

/// Steel & Bronze tool tier stats (`RailcraftItemTier`).
pub const STEEL_TOOL_USES: u32 = 500;
pub const STEEL_TOOL_SPEED: f32 = 7.0;
pub const STEEL_TOOL_DAMAGE_BONUS: f32 = 2.5;
pub const STEEL_TOOL_ENCHANTABILITY: u32 = 9;
pub const BRONZE_TOOL_USES: u32 = 500;
pub const BRONZE_TOOL_SPEED: f32 = 7.0;
pub const BRONZE_TOOL_DAMAGE_BONUS: f32 = 2.5;
pub const BRONZE_TOOL_ENCHANTABILITY: u32 = 13;

/// Entities excluded from high-speed collision explosions by default.
pub const HIGH_SPEED_IGNORED_ENTITIES: &[&str] = &[
    "minecraft:bat",
    "minecraft:blaze",
    "minecraft:cave_spider",
    "minecraft:chicken",
    "minecraft:parrot",
    "minecraft:rabbit",
    "minecraft:spider",
    "minecraft:vex",
    "minecraft:bee",
];

// ---------------------------------------------------------------------------
// Identifier helpers
// ---------------------------------------------------------------------------

/// Validate a Horizon/Minecraft resource identifier or path segment.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Strip an optional `railcraft:` prefix.
pub fn strip_ns(id: &str) -> &str {
    id.strip_prefix("railcraft:").unwrap_or(id)
}

/// Return the furnace burn time in ticks for a Railcraft fuel item, if any.
pub fn furnace_burn_time(item_id: &str) -> Option<u32> {
    let bare = item_id.strip_prefix("minecraft:").unwrap_or(item_id);
    match strip_ns(bare) {
        "coal_coke" => Some(FUEL_BURN_COAL_COKE),
        "coal_coke_block" => Some(FUEL_BURN_COAL_COKE_BLOCK),
        "creosote_bucket" => Some(FUEL_BURN_CREOSOTE_BUCKET),
        _ => None,
    }
}

/// Return the tunnel bore head dig speed modifier (`tunnel_bore_head.json`).
pub fn tunnel_bore_dig_modifier(item_id: &str) -> Option<f32> {
    match strip_ns(item_id) {
        "iron_tunnel_bore_head" => Some(1.0),
        "bronze_tunnel_bore_head" => Some(1.25),
        "steel_tunnel_bore_head" => Some(1.25),
        "diamond_tunnel_bore_head" => Some(1.666_666_6),
        "netherite_tunnel_bore_head" => Some(1.875),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Tracks & Minecart Physics
// ---------------------------------------------------------------------------

/// Base Railcraft track families controlling speed and durability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrackFamily {
    StrapIron,
    Abandoned,
    Iron,
    Reinforced,
    HighSpeed,
    HighSpeedElectric,
    Electric,
}

impl TrackFamily {
    pub fn name(self) -> &'static str {
        match self {
            Self::StrapIron => "strap_iron",
            Self::Abandoned => "abandoned",
            Self::Iron => "iron",
            Self::Reinforced => "reinforced",
            Self::HighSpeed => "high_speed",
            Self::HighSpeedElectric => "high_speed_electric",
            Self::Electric => "electric",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match strip_ns(name) {
            "strap_iron" | "strap_iron_track" => Some(Self::StrapIron),
            "abandoned" | "abandoned_track" => Some(Self::Abandoned),
            "iron" | "iron_track" | "standard" => Some(Self::Iron),
            "reinforced" | "reinforced_track" => Some(Self::Reinforced),
            "high_speed" | "high_speed_track" | "hs" => Some(Self::HighSpeed),
            "high_speed_electric" | "high_speed_electric_track" | "hse" => {
                Some(Self::HighSpeedElectric)
            }
            "electric" | "electric_track" => Some(Self::Electric),
            _ => None,
        }
    }

    /// Maximum horizontal speed (blocks/tick) under default config.
    pub fn max_speed(self) -> f64 {
        match self {
            Self::StrapIron | Self::Abandoned => STRAP_IRON_TRACK_MAX_SPEED,
            Self::Iron | Self::Reinforced | Self::Electric => IRON_TRACK_MAX_SPEED,
            Self::HighSpeed | Self::HighSpeedElectric => HIGH_SPEED_DEFAULT_MAX_SPEED,
        }
    }

    /// Whether the track supports high-speed minecarts without exploding.
    pub fn is_high_speed_capable(self) -> bool {
        matches!(self, Self::HighSpeed | Self::HighSpeedElectric)
    }

    /// Whether the track carries electric locomotive charge.
    pub fn is_electric(self) -> bool {
        matches!(self, Self::Electric | Self::HighSpeedElectric)
    }

    /// Whether the track is blast-resistant.
    pub fn is_reinforced(self) -> bool {
        matches!(self, Self::Reinforced)
    }
}

/// Functional track behavior modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrackKind {
    Plain,
    Booster,
    Launcher,
    OneWay,
    Locking,
    Throttle,
    BufferStop,
    Detector,
    Control,
    Whistle,
    Turnout,
    Wye,
    Junction,
    Transition,
    Activator,
    Coupler,
    Embarking,
    Disembarking,
    Dumping,
    Gated,
    Locomotive,
    Routing,
    Elevator,
    Force,
}

impl TrackKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Booster => "booster",
            Self::Launcher => "launcher",
            Self::OneWay => "one_way",
            Self::Locking => "locking",
            Self::Throttle => "throttle",
            Self::BufferStop => "buffer_stop",
            Self::Detector => "detector",
            Self::Control => "control",
            Self::Whistle => "whistle",
            Self::Turnout => "turnout",
            Self::Wye => "wye",
            Self::Junction => "junction",
            Self::Transition => "transition",
            Self::Activator => "activator",
            Self::Coupler => "coupler",
            Self::Embarking => "embarking",
            Self::Disembarking => "disembarking",
            Self::Dumping => "dumping",
            Self::Gated => "gated",
            Self::Locomotive => "locomotive",
            Self::Routing => "routing",
            Self::Elevator => "elevator",
            Self::Force => "force",
        }
    }

    /// Whether this track may climb onto an adjacent raised rail.
    pub fn can_make_slopes(self) -> bool {
        matches!(
            self,
            Self::Plain | Self::Booster | Self::Detector | Self::Transition | Self::Force
        )
    }

    /// Whether this track may curve into corner rail shapes.
    pub fn is_flexible(self) -> bool {
        matches!(self, Self::Plain | Self::Force)
    }
}

/// Complete specification for a registered Railcraft track block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackSpec {
    pub id: &'static str,
    pub family: TrackFamily,
    pub kind: TrackKind,
}

/// Cardinal horizontal facing for directional tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Facing4 {
    North,
    East,
    South,
    West,
}

impl Facing4 {
    pub fn unit(self) -> [f64; 2] {
        match self {
            Self::North => [0.0, -1.0],
            Self::East => [1.0, 0.0],
            Self::South => [0.0, 1.0],
            Self::West => [-1.0, 0.0],
        }
    }

    pub fn rotate_cw(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::East => Self::West,
            Self::South => Self::North,
            Self::West => Self::East,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::East => "east",
            Self::South => "south",
            Self::West => "west",
        }
    }

    pub fn from_property(prop: Option<&str>) -> Self {
        match prop {
            Some("east") => Self::East,
            Some("south") => Self::South,
            Some("west") => Self::West,
            _ => Self::North,
        }
    }
}

/// Per-track runtime configuration mutable via crowbar or signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackConfig {
    pub facing: Facing4,
    pub launch_force: u8,
    pub throttle_percent: u8,
    pub reversed: bool,
}

impl Default for TrackConfig {
    fn default() -> Self {
        Self {
            facing: Facing4::East,
            launch_force: LAUNCHER_MIN_FORCE,
            throttle_percent: 50,
            reversed: false,
        }
    }
}

impl TrackConfig {
    /// Cycle facing direction (crowbar action on directional tracks).
    pub fn cycle_facing(&mut self) {
        self.facing = self.facing.rotate_cw();
    }

    /// Cycle throttle percentage through 25 / 50 / 75 / 100.
    pub fn cycle_throttle(&mut self) {
        self.throttle_percent = match self.throttle_percent {
            0..=24 => 25,
            25..=49 => 50,
            50..=74 => 75,
            75..=99 => 100,
            _ => 25,
        };
    }

    /// Cycle launch force between MIN and MAX in steps of 5.
    pub fn cycle_launch_force(&mut self) {
        let next = self.launch_force.saturating_add(5);
        self.launch_force = if next > LAUNCHER_DEFAULT_MAX_FORCE {
            LAUNCHER_MIN_FORCE
        } else {
            next
        };
    }
}

/// Outcome of applying a track rule when a minecart passes over it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackPassOutcome {
    pub velocity: [f64; 3],
    pub trigger_detector: bool,
    pub play_whistle: bool,
    pub high_speed_unsafe: bool,
}

/// Clamp horizontal velocity magnitude to `max_speed`, preserving heading.
pub fn clamp_horizontal_speed(mut vel: [f64; 3], max_speed: f64) -> [f64; 3] {
    let mag = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
    if mag > max_speed && mag > 1e-9 {
        let s = max_speed / mag;
        vel[0] *= s;
        vel[2] *= s;
    }
    vel
}

/// Return true if an entity type is ignored by high-speed collision explosions.
pub fn is_high_speed_ignored(entity_kind: &str) -> bool {
    HIGH_SPEED_IGNORED_ENTITIES.contains(&entity_kind)
}

/// Pure track pass computation: computes the updated cart velocity and side-effect flags.
pub fn compute_track_pass(
    spec: TrackSpec,
    cfg: TrackConfig,
    vel: [f64; 3],
    powered: bool,
    on_slope: bool,
) -> TrackPassOutcome {
    let mut out = TrackPassOutcome {
        velocity: vel,
        trigger_detector: false,
        play_whistle: false,
        high_speed_unsafe: false,
    };

    let base_cap = if on_slope && spec.family.is_high_speed_capable() {
        HIGH_SPEED_SLOPE_SPEED
    } else {
        spec.family.max_speed()
    };

    let dir = cfg.facing.unit();
    let mag = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();

    match spec.kind {
        TrackKind::Plain => {
            if !spec.family.is_high_speed_capable() && mag > IRON_TRACK_MAX_SPEED + 0.05 {
                out.high_speed_unsafe = true;
            }
            out.velocity = clamp_horizontal_speed(out.velocity, base_cap);
        }
        TrackKind::Transition => {
            // Smoothly decelerates high-speed carts down to standard speed.
            let next_cap = if powered { HIGH_SPEED_DEFAULT_MAX_SPEED } else { IRON_TRACK_MAX_SPEED };
            out.velocity = clamp_horizontal_speed(out.velocity, next_cap);
        }
        TrackKind::Booster => {
            if powered {
                let target = if mag < 0.02 {
                    [dir[0] * 0.25, vel[1], dir[1] * 0.25]
                } else {
                    let boost = if spec.family.is_high_speed_capable() { 0.08 } else { 0.06 };
                    let s = (mag + boost).min(base_cap) / mag;
                    [vel[0] * s, vel[1], vel[2] * s]
                };
                out.velocity = clamp_horizontal_speed(target, base_cap);
            } else {
                // Unpowered booster brakes strongly.
                out.velocity = [vel[0] * 0.5, vel[1], vel[2] * 0.5];
                if (out.velocity[0] * out.velocity[0] + out.velocity[2] * out.velocity[2]).sqrt() < 0.02 {
                    out.velocity[0] = 0.0;
                    out.velocity[2] = 0.0;
                }
            }
        }
        TrackKind::Launcher => {
            if powered {
                let force = cfg.launch_force.max(LAUNCHER_MIN_FORCE).min(LAUNCHER_DEFAULT_MAX_FORCE);
                let speed = (f64::from(force) / 25.0).clamp(0.20, HIGH_SPEED_UPPER_MAX_SPEED);
                if mag <= LAUNCHER_THRESHOLD || (vel[0] * dir[0] + vel[2] * dir[1]) >= 0.0 {
                    out.velocity = [dir[0] * speed, 0.35 + (speed * 0.25), dir[1] * speed];
                }
            }
        }
        TrackKind::Locking => {
            if powered {
                // Release & push along configured facing.
                let push = 0.20_f64.min(base_cap);
                if mag < 0.05 {
                    out.velocity = [dir[0] * push, vel[1], dir[1] * push];
                }
            } else {
                out.velocity = [0.0, 0.0, 0.0];
            }
        }
        TrackKind::OneWay => {
            let dot = vel[0] * dir[0] + vel[2] * dir[1];
            if dot < 0.0 {
                // Bounce/reverse cart heading along allowed direction.
                let target_speed = mag.max(0.15).min(base_cap);
                out.velocity = [dir[0] * target_speed, vel[1], dir[1] * target_speed];
            } else {
                out.velocity = clamp_horizontal_speed(vel, base_cap);
            }
        }
        TrackKind::Throttle => {
            let pct = f64::from(cfg.throttle_percent.clamp(10, 100)) / 100.0;
            out.velocity = clamp_horizontal_speed(vel, base_cap * pct);
        }
        TrackKind::BufferStop => {
            if mag > 0.01 {
                out.velocity = [-vel[0] * 0.25, vel[1], -vel[2] * 0.25];
            } else {
                out.velocity = [0.0, vel[1], 0.0];
            }
        }
        TrackKind::Detector => {
            out.trigger_detector = true;
            out.velocity = clamp_horizontal_speed(vel, base_cap);
        }
        TrackKind::Control => {
            let nudge = if powered { 0.12 } else { -0.12 };
            let sign = if cfg.reversed { -1.0 } else { 1.0 };
            out.velocity = clamp_horizontal_speed(
                [vel[0] + dir[0] * nudge * sign, vel[1], vel[2] + dir[1] * nudge * sign],
                base_cap,
            );
        }
        TrackKind::Whistle => {
            out.play_whistle = true;
            out.velocity = clamp_horizontal_speed(vel, base_cap);
        }
        TrackKind::Elevator => {
            if powered {
                out.velocity = [vel[0] * 0.2, 0.35, vel[2] * 0.2];
            } else {
                out.velocity = clamp_horizontal_speed(vel, base_cap);
            }
        }
        TrackKind::Gated => {
            if powered {
                out.velocity = clamp_horizontal_speed(vel, base_cap);
            } else {
                out.velocity = [0.0, 0.0, 0.0];
            }
        }
        TrackKind::Turnout
        | TrackKind::Wye
        | TrackKind::Junction
        | TrackKind::Activator
        | TrackKind::Coupler
        | TrackKind::Embarking
        | TrackKind::Disembarking
        | TrackKind::Dumping
        | TrackKind::Locomotive
        | TrackKind::Routing
        | TrackKind::Force => {
            out.velocity = clamp_horizontal_speed(vel, base_cap);
        }
    }

    out
}

// ---------------------------------------------------------------------------
// Signal Aspect State Machine (`SignalAspect.java`)
// ---------------------------------------------------------------------------

/// Railway signal aspects in order from least to most restrictive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SignalAspect {
    Green = 0,
    BlinkYellow = 1,
    Yellow = 2,
    BlinkRed = 3,
    Red = 4,
    Off = 5,
}

impl SignalAspect {
    pub const ALL: [Self; 6] = [
        Self::Green,
        Self::BlinkYellow,
        Self::Yellow,
        Self::BlinkRed,
        Self::Red,
        Self::Off,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Green => "green",
            Self::BlinkYellow => "blink_yellow",
            Self::Yellow => "yellow",
            Self::BlinkRed => "blink_red",
            Self::Red => "red",
            Self::Off => "off",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "green" | "clear" => Some(Self::Green),
            "blink_yellow" | "blinking_yellow" => Some(Self::BlinkYellow),
            "yellow" | "caution" => Some(Self::Yellow),
            "blink_red" | "blinking_red" => Some(Self::BlinkRed),
            "red" | "stop" => Some(Self::Red),
            "off" => Some(Self::Off),
            _ => None,
        }
    }

    pub fn is_blink(self) -> bool {
        matches!(self, Self::BlinkYellow | Self::BlinkRed)
    }

    pub fn is_off(self) -> bool {
        matches!(self, Self::Off)
    }

    pub fn block_light(self) -> u8 {
        if self.is_off() { 0 } else { SIGNAL_LAMP_LIGHT }
    }

    pub fn display_aspect(self, blink_state: bool) -> Self {
        if self.is_blink() && !blink_state {
            Self::Off
        } else {
            self
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Green => Self::BlinkYellow,
            Self::BlinkYellow => Self::Yellow,
            Self::Yellow => Self::BlinkRed,
            Self::BlinkRed => Self::Red,
            Self::Red => Self::Off,
            Self::Off => Self::Green,
        }
    }

    pub fn previous(self) -> Self {
        match self {
            Self::Green => Self::Off,
            Self::BlinkYellow => Self::Green,
            Self::Yellow => Self::BlinkYellow,
            Self::BlinkRed => Self::Yellow,
            Self::Red => Self::BlinkRed,
            Self::Off => Self::Red,
        }
    }

    /// Return the more restrictive of two aspects (higher enum ordinal wins; Off < Red).
    pub fn most_restrictive(a: Self, b: Self) -> Self {
        if a == Self::Off {
            b
        } else if b == Self::Off {
            a
        } else if (a as u8) >= (b as u8) {
            a
        } else {
            b
        }
    }

    /// Redstone signal strength emitted by a receiver/block signal for this aspect.
    pub fn redstone_output(self) -> i32 {
        match self {
            Self::Green => 0,
            Self::BlinkYellow => 4,
            Self::Yellow => 8,
            Self::BlinkRed => 12,
            Self::Red => 15,
            Self::Off => 0,
        }
    }

    /// Hex RGB lamp color for display/UI.
    pub fn color_rgb(self) -> u32 {
        match self {
            Self::Green => 0x22_CC_44,
            Self::BlinkYellow | Self::Yellow => 0xEE_BB_22,
            Self::BlinkRed | Self::Red => 0xDD_22_22,
            Self::Off => 0x22_22_22,
        }
    }
}

/// Global blink clock matching `SignalAspect.tickBlinkState()`.
#[derive(Debug, Clone, Copy, Default)]
pub struct SignalBlinkClock {
    pub timer: u32,
    pub blink_state: bool,
}

impl SignalBlinkClock {
    /// Advance by one tick; returns true when blink polarity flipped.
    pub fn tick(&mut self) -> bool {
        self.timer += 1;
        if self.timer >= SIGNAL_BLINK_DELAY_TICKS {
            self.timer = 0;
            self.blink_state = !self.blink_state;
            true
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// Steam Boiler Thermodynamics (`SteamBoiler.java`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoilerPressure {
    Low,
    High,
}

impl BoilerPressure {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "low" | "lp" | "low_pressure" => Some(Self::Low),
            "high" | "hp" | "high_pressure" => Some(Self::High),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low_pressure",
            Self::High => "high_pressure",
        }
    }

    pub fn max_temperature(self) -> f32 {
        match self {
            Self::Low => BOILER_HEAT_LOW,
            Self::High => BOILER_HEAT_HIGH,
        }
    }

    pub fn ticks_per_cycle(self) -> u32 {
        match self {
            Self::Low => BOILER_TICKS_LOW,
            Self::High => BOILER_TICKS_HIGH,
        }
    }

    pub fn steam_per_cycle(self) -> u32 {
        match self {
            Self::Low => BOILER_STEAM_LOW,
            Self::High => BOILER_STEAM_HIGH,
        }
    }
}

/// Pure simulation state for a Railcraft Steam Boiler multiblock.
#[derive(Debug, Clone, Copy)]
pub struct SteamBoilerState {
    pub pressure: BoilerPressure,
    pub tank_blocks: u32,
    pub temperature: f32,
    pub water_mb: u32,
    pub steam_mb: u32,
    pub burn_time: u32,
    pub cycle_ticks: u32,
    pub water_capacity_mb: u32,
    pub steam_capacity_mb: u32,
    pub boilers_explode: bool,
}

impl SteamBoilerState {
    pub fn new(pressure: BoilerPressure, tank_blocks: u32) -> Self {
        let blocks = tank_blocks.max(1);
        Self {
            pressure,
            tank_blocks: blocks,
            temperature: BOILER_AMBIENT_TEMP,
            water_mb: 0,
            steam_mb: 0,
            burn_time: 0,
            cycle_ticks: 0,
            water_capacity_mb: blocks * 4_000,
            steam_capacity_mb: blocks * 16_000,
            boilers_explode: true,
        }
    }

    pub fn is_cold(&self) -> bool {
        self.temperature <= BOILER_AMBIENT_TEMP + 0.001
    }

    pub fn is_superheated(&self) -> bool {
        self.temperature >= BOILER_SUPERHEATED_TEMP
    }

    pub fn heat_step(&self) -> f32 {
        0.05
    }

    /// Add water to the boiler; returns true if the boiler violently explodes
    /// (dry superheated boiler shock).
    pub fn add_water(&mut self, amount_mb: u32) -> bool {
        if amount_mb == 0 {
            return false;
        }
        let shock = self.boilers_explode && self.is_superheated() && self.water_mb == 0;
        self.water_mb = (self.water_mb + amount_mb).min(self.water_capacity_mb);
        shock
    }

    /// Add fuel burn time (ticks).
    pub fn add_fuel(&mut self, burn_ticks: u32) {
        self.burn_time = self.burn_time.saturating_add(burn_ticks);
    }

    /// Advance the boiler by 1 server tick. Returns mB of steam produced this tick.
    pub fn tick(&mut self) -> u32 {
        let max_t = self.pressure.max_temperature();
        if self.burn_time > 0 {
            self.burn_time -= 1;
            let gain = self.heat_step() * (1.0 - (self.temperature / (max_t * 2.0)));
            self.temperature = (self.temperature + gain.max(0.01)).min(max_t);
        } else {
            self.temperature = (self.temperature - self.heat_step()).max(BOILER_AMBIENT_TEMP);
        }

        self.cycle_ticks += 1;
        let cycle_len = self.pressure.ticks_per_cycle();
        if self.cycle_ticks < cycle_len {
            return 0;
        }
        self.cycle_ticks = 0;

        if !self.is_superheated() || self.water_mb == 0 {
            return 0;
        }

        let steam_target = self.pressure.steam_per_cycle().saturating_mul(self.tank_blocks.min(36));
        let ratio = (self.temperature / max_t).clamp(0.1, 1.0);
        let steam = ((steam_target as f32) * ratio).round().max(1.0) as u32;
        // 160 mB steam ~= 1 mB water in Railcraft boiler thermodynamics (minimum 1 mB/cycle).
        let water_cost = (steam / 160).max(1).min(self.water_mb);
        let free_steam = self.steam_capacity_mb.saturating_sub(self.steam_mb);
        let produced = steam.min(free_steam);
        if produced > 0 {
            self.water_mb -= water_cost;
            self.steam_mb += produced;
        }
        produced
    }
}

// ---------------------------------------------------------------------------
// Steam Turbine (`SteamTurbineModule.java`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct SteamTurbineState {
    pub steam_mb: u32,
    pub water_mb: u32,
    pub steam_capacity_mb: u32,
    pub rotor_durability: u32,
    pub operating_ratio: f32,
    pub charge_buffer: u32,
    pub total_charge_generated: u64,
}

impl Default for SteamTurbineState {
    fn default() -> Self {
        Self {
            steam_mb: 0,
            water_mb: 0,
            steam_capacity_mb: 16_000,
            rotor_durability: 1000,
            operating_ratio: 0.0,
            charge_buffer: 0,
            total_charge_generated: 0,
        }
    }
}

impl SteamTurbineState {
    /// Tick the turbine once. Returns charge/energy produced this tick.
    pub fn tick(&mut self, wear_roll: u32) -> u32 {
        if self.rotor_durability == 0 || self.steam_mb < TURBINE_STEAM_USAGE {
            self.operating_ratio = (self.operating_ratio - 0.02).max(0.0);
            return 0;
        }
        self.steam_mb -= TURBINE_STEAM_USAGE;
        self.water_mb = self.water_mb.saturating_add(TURBINE_STEAM_USAGE / 160);
        self.operating_ratio = (self.operating_ratio + 0.02).min(1.0);
        if wear_roll % TURBINE_ROTOR_DAMAGE_CHANCE == 0 {
            self.rotor_durability = self.rotor_durability.saturating_sub(1);
        }
        let produced = ((TURBINE_CHARGE_OUTPUT as f32) * self.operating_ratio).round() as u32;
        self.charge_buffer = self.charge_buffer.saturating_add(produced);
        self.total_charge_generated += u64::from(produced);
        produced
    }
}

// ---------------------------------------------------------------------------
// Coke Oven (`CokeOvenModule.java` & `data/railcraft/recipe/coke_oven/`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CokeRecipe {
    pub input: &'static str,
    pub output: &'static str,
    pub output_count: u32,
    pub cooking_time: u32,
    pub creosote_mb: u32,
}

pub const COKE_RECIPES: &[CokeRecipe] = &[
    CokeRecipe {
        input: "minecraft:coal",
        output: "railcraft:coal_coke",
        output_count: 1,
        cooking_time: 1800,
        creosote_mb: 500,
    },
    CokeRecipe {
        input: "minecraft:coal_block",
        output: "railcraft:coal_coke_block",
        output_count: 1,
        cooking_time: 3600,
        creosote_mb: 5000,
    },
    CokeRecipe {
        input: "minecraft:oak_log",
        output: "minecraft:charcoal",
        output_count: 1,
        cooking_time: 300,
        creosote_mb: 250,
    },
];

pub fn lookup_coke_recipe(input: &str) -> Option<CokeRecipe> {
    if input.ends_with("_log") || input.ends_with("_wood") {
        return Some(COKE_RECIPES[2]);
    }
    COKE_RECIPES.iter().copied().find(|r| r.input == input)
}

#[derive(Debug, Clone)]
pub struct CokeOvenState {
    pub progress: u32,
    pub current_input: Option<String>,
    pub creosote_mb: u32,
    pub creosote_capacity_mb: u32,
    pub total_crafted: u32,
}

impl Default for CokeOvenState {
    fn default() -> Self {
        Self {
            progress: 0,
            current_input: None,
            creosote_mb: 0,
            creosote_capacity_mb: 64_000,
            total_crafted: 0,
        }
    }
}

impl CokeOvenState {
    pub fn tick(&mut self) -> Option<CokeRecipe> {
        let input = self.current_input.as_deref()?;
        let recipe = lookup_coke_recipe(input)?;
        if self.creosote_mb + recipe.creosote_mb > self.creosote_capacity_mb {
            return None;
        }
        self.progress += 1;
        if self.progress >= recipe.cooking_time {
            self.progress = 0;
            self.creosote_mb += recipe.creosote_mb;
            self.total_crafted += recipe.output_count;
            self.current_input = None;
            Some(recipe)
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Blast Furnace (`BlastFurnaceModule.java` & `recipe/blast_furnace/`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlastRecipe {
    pub input: &'static str,
    pub output: &'static str,
    pub output_count: u32,
    pub cooking_time: u32,
    pub slag_output: u32,
}

pub const BLAST_RECIPES: &[BlastRecipe] = &[
    BlastRecipe {
        input: "minecraft:iron_ingot",
        output: "railcraft:steel_ingot",
        output_count: 1,
        cooking_time: 400,
        slag_output: 1,
    },
    BlastRecipe {
        input: "minecraft:iron_block",
        output: "railcraft:steel_block",
        output_count: 1,
        cooking_time: 3600,
        slag_output: 9,
    },
    BlastRecipe {
        input: "minecraft:bucket",
        output: "railcraft:steel_ingot",
        output_count: 3,
        cooking_time: 1200,
        slag_output: 3,
    },
    BlastRecipe {
        input: "minecraft:iron_axe",
        output: "railcraft:steel_ingot",
        output_count: 3,
        cooking_time: 1200,
        slag_output: 3,
    },
    BlastRecipe {
        input: "minecraft:iron_pickaxe",
        output: "railcraft:steel_ingot",
        output_count: 3,
        cooking_time: 1200,
        slag_output: 3,
    },
    BlastRecipe {
        input: "minecraft:iron_shovel",
        output: "railcraft:steel_ingot",
        output_count: 1,
        cooking_time: 400,
        slag_output: 1,
    },
    BlastRecipe {
        input: "minecraft:iron_hoe",
        output: "railcraft:steel_ingot",
        output_count: 2,
        cooking_time: 800,
        slag_output: 2,
    },
    BlastRecipe {
        input: "minecraft:iron_sword",
        output: "railcraft:steel_ingot",
        output_count: 2,
        cooking_time: 800,
        slag_output: 2,
    },
    BlastRecipe {
        input: "minecraft:iron_helmet",
        output: "railcraft:steel_ingot",
        output_count: 5,
        cooking_time: 2000,
        slag_output: 5,
    },
    BlastRecipe {
        input: "minecraft:iron_chestplate",
        output: "railcraft:steel_ingot",
        output_count: 8,
        cooking_time: 3200,
        slag_output: 8,
    },
    BlastRecipe {
        input: "minecraft:iron_leggings",
        output: "railcraft:steel_ingot",
        output_count: 7,
        cooking_time: 2800,
        slag_output: 7,
    },
    BlastRecipe {
        input: "minecraft:iron_boots",
        output: "railcraft:steel_ingot",
        output_count: 4,
        cooking_time: 1600,
        slag_output: 4,
    },
    BlastRecipe {
        input: "minecraft:iron_door",
        output: "railcraft:steel_ingot",
        output_count: 2,
        cooking_time: 800,
        slag_output: 2,
    },
    BlastRecipe {
        input: "minecraft:iron_trapdoor",
        output: "railcraft:steel_ingot",
        output_count: 4,
        cooking_time: 1600,
        slag_output: 4,
    },
    BlastRecipe {
        input: "minecraft:iron_horse_armor",
        output: "railcraft:steel_ingot",
        output_count: 4,
        cooking_time: 1600,
        slag_output: 4,
    },
    BlastRecipe {
        input: "minecraft:shears",
        output: "railcraft:steel_ingot",
        output_count: 2,
        cooking_time: 800,
        slag_output: 2,
    },
    BlastRecipe {
        input: "railcraft:iron_crowbar",
        output: "railcraft:steel_ingot",
        output_count: 2,
        cooking_time: 400,
        slag_output: 0,
    },
    BlastRecipe {
        input: "railcraft:steel_pickaxe",
        output: "railcraft:steel_ingot",
        output_count: 2,
        cooking_time: 400,
        slag_output: 0,
    },
    BlastRecipe {
        input: "railcraft:steel_axe",
        output: "railcraft:steel_ingot",
        output_count: 2,
        cooking_time: 400,
        slag_output: 0,
    },
    BlastRecipe {
        input: "railcraft:steel_sword",
        output: "railcraft:steel_ingot",
        output_count: 1,
        cooking_time: 200,
        slag_output: 0,
    },
    BlastRecipe {
        input: "railcraft:steel_hoe",
        output: "railcraft:steel_ingot",
        output_count: 1,
        cooking_time: 200,
        slag_output: 0,
    },
    BlastRecipe {
        input: "railcraft:steel_helmet",
        output: "railcraft:steel_ingot",
        output_count: 4,
        cooking_time: 800,
        slag_output: 0,
    },
    BlastRecipe {
        input: "railcraft:steel_chestplate",
        output: "railcraft:steel_ingot",
        output_count: 7,
        cooking_time: 1400,
        slag_output: 0,
    },
    BlastRecipe {
        input: "railcraft:steel_leggings",
        output: "railcraft:steel_ingot",
        output_count: 6,
        cooking_time: 1200,
        slag_output: 0,
    },
    BlastRecipe {
        input: "railcraft:steel_boots",
        output: "railcraft:steel_ingot",
        output_count: 3,
        cooking_time: 600,
        slag_output: 0,
    },
];

pub fn lookup_blast_recipe(input: &str) -> Option<BlastRecipe> {
    BLAST_RECIPES.iter().copied().find(|r| r.input == input)
}

#[derive(Debug, Clone)]
pub struct BlastFurnaceState {
    pub burn_time: u32,
    pub progress: u32,
    pub current_input: Option<String>,
    pub total_steel: u32,
    pub total_slag: u32,
}

impl Default for BlastFurnaceState {
    fn default() -> Self {
        Self {
            burn_time: 0,
            progress: 0,
            current_input: None,
            total_steel: 0,
            total_slag: 0,
        }
    }
}

impl BlastFurnaceState {
    pub fn tick(&mut self) -> Option<BlastRecipe> {
        let input = self.current_input.as_deref()?;
        let recipe = lookup_blast_recipe(input)?;
        if self.burn_time < BLAST_FURNACE_FUEL_PER_TICK {
            self.burn_time = 0;
            return None;
        }
        self.burn_time -= BLAST_FURNACE_FUEL_PER_TICK;
        self.progress += 1;
        if self.progress >= recipe.cooking_time {
            self.progress = 0;
            self.total_steel += recipe.output_count;
            self.total_slag += recipe.slag_output;
            self.current_input = None;
            Some(recipe)
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Crusher (`CrusherModule.java`)
// ---------------------------------------------------------------------------

/// Crusher core recipe entry matching `data/railcraft/recipe/crusher/`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrusherRecipe {
    pub input: &'static str,
    pub output: &'static str,
    pub count: u32,
    pub probability: f32,
    pub bonus_output: Option<(&'static str, u32, f32)>,
}

/// Verified upstream crusher recipes using only vanilla or declared Railcraft items.
pub const CRUSHER_RECIPES: &[CrusherRecipe] = &[
    CrusherRecipe { input: "minecraft:amethyst_block", output: "minecraft:amethyst_shard", count: 4, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "railcraft:blast_furnace_bricks", output: "minecraft:nether_brick", count: 1, probability: 0.75, bonus_output: Some(("minecraft:soul_sand", 1, 0.75)) },
    CrusherRecipe { input: "minecraft:blaze_rod", output: "minecraft:blaze_powder", count: 2, probability: 1.0, bonus_output: Some(("railcraft:sulfur_dust", 1, 0.5)) },
    CrusherRecipe { input: "minecraft:bone", output: "minecraft:bone_meal", count: 4, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:brick_slab", output: "minecraft:brick", count: 1, probability: 1.0, bonus_output: Some(("minecraft:brick", 1, 0.75)) },
    CrusherRecipe { input: "minecraft:brick_stairs", output: "minecraft:brick", count: 4, probability: 1.0, bonus_output: Some(("minecraft:brick", 1, 0.5)) },
    CrusherRecipe { input: "minecraft:bricks", output: "minecraft:brick", count: 3, probability: 1.0, bonus_output: Some(("minecraft:brick", 1, 0.5)) },
    CrusherRecipe { input: "minecraft:charcoal", output: "railcraft:charcoal_dust", count: 1, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:clay", output: "minecraft:clay_ball", count: 4, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:coal", output: "railcraft:coal_dust", count: 1, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:coal_block", output: "railcraft:coal_dust", count: 9, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:cobblestone", output: "minecraft:gravel", count: 1, probability: 1.0, bonus_output: Some(("minecraft:flint", 1, 0.1)) },
    CrusherRecipe { input: "minecraft:cobblestone_slab", output: "minecraft:gravel", count: 1, probability: 0.45, bonus_output: None },
    CrusherRecipe { input: "minecraft:cobblestone_stairs", output: "minecraft:gravel", count: 1, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "railcraft:coke_oven_bricks", output: "minecraft:brick", count: 3, probability: 1.0, bonus_output: Some(("minecraft:sand", 1, 0.25)) },
    CrusherRecipe { input: "railcraft:crushed_obsidian", output: "railcraft:obsidian_dust", count: 1, probability: 1.0, bonus_output: Some(("railcraft:obsidian_dust", 1, 0.25)) },
    CrusherRecipe { input: "minecraft:dark_prismarine", output: "minecraft:prismarine_shard", count: 8, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "railcraft:firestone_ore", output: "railcraft:raw_firestone", count: 1, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:glowstone", output: "minecraft:glowstone_dust", count: 3, probability: 1.0, bonus_output: Some(("minecraft:glowstone_dust", 1, 0.75)) },
    CrusherRecipe { input: "minecraft:gravel", output: "minecraft:sand", count: 1, probability: 1.0, bonus_output: Some(("minecraft:gold_nugget", 1, 0.001)) },
    CrusherRecipe { input: "minecraft:ice", output: "minecraft:snow_block", count: 1, probability: 0.85, bonus_output: Some(("minecraft:snowball", 1, 0.25)) },
    CrusherRecipe { input: "minecraft:mossy_cobblestone", output: "minecraft:gravel", count: 1, probability: 1.0, bonus_output: Some(("minecraft:vine", 1, 0.8)) },
    CrusherRecipe { input: "minecraft:nether_brick_fence", output: "minecraft:nether_brick", count: 1, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:nether_brick_stairs", output: "minecraft:nether_brick", count: 1, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:nether_wart_block", output: "minecraft:nether_wart", count: 9, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:obsidian", output: "railcraft:crushed_obsidian", count: 1, probability: 1.0, bonus_output: Some(("railcraft:obsidian_dust", 1, 0.25)) },
    CrusherRecipe { input: "railcraft:personal_world_spike", output: "railcraft:crushed_obsidian", count: 1, probability: 1.0, bonus_output: Some(("minecraft:gold_nugget", 16, 1.0)) },
    CrusherRecipe { input: "minecraft:prismarine", output: "minecraft:prismarine_shard", count: 4, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:prismarine_bricks", output: "minecraft:prismarine_shard", count: 9, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:quartz_block", output: "minecraft:quartz", count: 4, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:raw_gold_block", output: "minecraft:raw_gold", count: 9, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:raw_iron_block", output: "minecraft:raw_iron", count: 9, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:redstone_lamp", output: "minecraft:glowstone_dust", count: 3, probability: 1.0, bonus_output: Some(("minecraft:redstone", 3, 1.0)) },
    CrusherRecipe { input: "minecraft:sandstone_slab", output: "minecraft:sand", count: 1, probability: 0.45, bonus_output: None },
    CrusherRecipe { input: "minecraft:stone_brick_stairs", output: "minecraft:cobblestone", count: 1, probability: 1.0, bonus_output: None },
    CrusherRecipe { input: "minecraft:stone_slab", output: "minecraft:cobblestone", count: 1, probability: 0.45, bonus_output: None },
];

pub fn lookup_crusher_recipe(input: &str) -> Option<CrusherRecipe> {
    CRUSHER_RECIPES.iter().copied().find(|r| r.input == input)
}

#[derive(Debug, Clone, Default)]
pub struct CrusherState {
    pub energy: u32,
    pub energy_capacity: u32,
    pub step_energy: u32,
    pub total_crushed: u32,
}

impl CrusherState {
    pub fn new() -> Self {
        Self {
            energy: 0,
            energy_capacity: 16_000,
            step_energy: 0,
            total_crushed: 0,
        }
    }

    /// Tick crusher once. Returns true when one crushing step completes.
    pub fn tick(&mut self, has_input: bool) -> bool {
        if !has_input || self.energy < CRUSHER_COST_PER_TICK {
            return false;
        }
        self.energy -= CRUSHER_COST_PER_TICK;
        self.step_energy += CRUSHER_COST_PER_TICK;
        if self.step_energy >= CRUSHER_COST_PER_STEP {
            self.step_energy = 0;
            self.total_crushed += 1;
            true
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// Steam Oven (`SteamOvenModule.java`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct SteamOvenState {
    pub steam_mb: u32,
    pub steam_capacity_mb: u32,
    pub progress: u32,
    pub queued_items: u32,
    pub total_smelted: u32,
}

impl Default for SteamOvenState {
    fn default() -> Self {
        Self {
            steam_mb: 0,
            steam_capacity_mb: 32_000,
            progress: 0,
            queued_items: 0,
            total_smelted: 0,
        }
    }
}

impl SteamOvenState {
    /// Tick steam oven once. Returns count of items finished smelting this tick.
    pub fn tick(&mut self) -> u32 {
        if self.queued_items == 0 || self.steam_mb < STEAM_OVEN_STEAM_PER_STEP {
            return 0;
        }
        self.progress += 1;
        if self.progress >= STEAM_OVEN_TOTAL_COOK_TIME {
            self.progress = 0;
            self.steam_mb -= STEAM_OVEN_STEAM_PER_STEP;
            let batch = self.queued_items.min(STEAM_OVEN_ITEMS_SMELTED);
            self.queued_items -= batch;
            self.total_smelted += batch;
            batch
        } else {
            0
        }
    }
}

// ---------------------------------------------------------------------------
// Water Tank Siding (`WaterCollectionModule.java`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct WaterTankState {
    pub water_mb: u32,
    pub capacity_mb: u32,
    pub refill_ticks: u32,
    pub sky_blocks: u32,
}

impl Default for WaterTankState {
    fn default() -> Self {
        Self {
            water_mb: 0,
            capacity_mb: 400_000,
            refill_ticks: 0,
            sky_blocks: 9,
        }
    }
}

impl WaterTankState {
    /// Tick once. Returns mB collected this tick.
    pub fn tick(&mut self, is_raining: bool, is_frozen: bool) -> u32 {
        self.refill_ticks += 1;
        if self.refill_ticks < WATER_TANK_REFILL_INTERVAL {
            return 0;
        }
        self.refill_ticks = 0;
        let mult = if is_raining {
            WATER_TANK_RAIN_MULT
        } else if is_frozen {
            WATER_TANK_FROZEN_MULT
        } else {
            1.0
        };
        let gain = ((WATER_TANK_BASE_RATE * self.sky_blocks) as f32 * mult).round() as u32;
        let free = self.capacity_mb.saturating_sub(self.water_mb);
        let added = gain.min(free);
        self.water_mb += added;
        added
    }
}

// ---------------------------------------------------------------------------
// Multiblock Tank Capacities (`IronTankBlockEntity`, `SteelTankBlockEntity`)
// ---------------------------------------------------------------------------

/// Compute capacity in mB for an Iron or Steel multiblock tank.
pub fn multiblock_tank_capacity(width: u32, height: u32, depth: u32, steel: bool) -> u32 {
    let blocks = width.saturating_mul(height).saturating_mul(depth);
    let per_block = if steel {
        STEEL_TANK_CAPACITY_PER_BLOCK
    } else {
        IRON_TANK_CAPACITY_PER_BLOCK
    };
    blocks.saturating_mul(per_block)
}

// ---------------------------------------------------------------------------
// Registered Railcraft Block Catalog
// ---------------------------------------------------------------------------

pub const TRACK_SPECS: &[TrackSpec] = &[
    TrackSpec { id: "railcraft:strap_iron_track", family: TrackFamily::StrapIron, kind: TrackKind::Plain },
    TrackSpec { id: "railcraft:abandoned_track", family: TrackFamily::Abandoned, kind: TrackKind::Plain },
    TrackSpec { id: "railcraft:reinforced_track", family: TrackFamily::Reinforced, kind: TrackKind::Plain },
    TrackSpec { id: "railcraft:high_speed_track", family: TrackFamily::HighSpeed, kind: TrackKind::Plain },
    TrackSpec { id: "railcraft:high_speed_electric_track", family: TrackFamily::HighSpeedElectric, kind: TrackKind::Plain },
    TrackSpec { id: "railcraft:electric_track", family: TrackFamily::Electric, kind: TrackKind::Plain },
    TrackSpec { id: "railcraft:iron_activator_track", family: TrackFamily::Iron, kind: TrackKind::Activator },
    TrackSpec { id: "railcraft:iron_booster_track", family: TrackFamily::Iron, kind: TrackKind::Booster },
    TrackSpec { id: "railcraft:high_speed_booster_track", family: TrackFamily::HighSpeed, kind: TrackKind::Booster },
    TrackSpec { id: "railcraft:high_speed_transition_track", family: TrackFamily::HighSpeed, kind: TrackKind::Transition },
    TrackSpec { id: "railcraft:iron_launcher_track", family: TrackFamily::Iron, kind: TrackKind::Launcher },
    TrackSpec { id: "railcraft:iron_one_way_track", family: TrackFamily::Iron, kind: TrackKind::OneWay },
    TrackSpec { id: "railcraft:iron_locking_track", family: TrackFamily::Iron, kind: TrackKind::Locking },
    TrackSpec { id: "railcraft:iron_throttle_track", family: TrackFamily::Iron, kind: TrackKind::Throttle },
    TrackSpec { id: "railcraft:iron_buffer_stop_track", family: TrackFamily::Iron, kind: TrackKind::BufferStop },
    TrackSpec { id: "railcraft:iron_detector_track", family: TrackFamily::Iron, kind: TrackKind::Detector },
    TrackSpec { id: "railcraft:iron_control_track", family: TrackFamily::Iron, kind: TrackKind::Control },
    TrackSpec { id: "railcraft:iron_whistle_track", family: TrackFamily::Iron, kind: TrackKind::Whistle },
    TrackSpec { id: "railcraft:iron_turnout_track", family: TrackFamily::Iron, kind: TrackKind::Turnout },
    TrackSpec { id: "railcraft:iron_wye_track", family: TrackFamily::Iron, kind: TrackKind::Wye },
    TrackSpec { id: "railcraft:iron_junction_track", family: TrackFamily::Iron, kind: TrackKind::Junction },
    TrackSpec { id: "railcraft:iron_coupler_track", family: TrackFamily::Iron, kind: TrackKind::Coupler },
    TrackSpec { id: "railcraft:iron_disembarking_track", family: TrackFamily::Iron, kind: TrackKind::Disembarking },
    TrackSpec { id: "railcraft:iron_embarking_track", family: TrackFamily::Iron, kind: TrackKind::Embarking },
    TrackSpec { id: "railcraft:iron_dumping_track", family: TrackFamily::Iron, kind: TrackKind::Dumping },
    TrackSpec { id: "railcraft:iron_gated_track", family: TrackFamily::Iron, kind: TrackKind::Gated },
    TrackSpec { id: "railcraft:iron_locomotive_track", family: TrackFamily::Iron, kind: TrackKind::Locomotive },
    TrackSpec { id: "railcraft:iron_routing_track", family: TrackFamily::Iron, kind: TrackKind::Routing },
    TrackSpec { id: "railcraft:elevator_track", family: TrackFamily::Iron, kind: TrackKind::Elevator },
    TrackSpec { id: "railcraft:force_track", family: TrackFamily::Electric, kind: TrackKind::Force },
];

pub const SIGNAL_BLOCKS: &[&str] = &[
    "railcraft:block_signal",
    "railcraft:distant_signal",
    "railcraft:token_signal",
];

pub const CROWBAR_ITEMS: &[&str] = &[
    "railcraft:iron_crowbar",
    "railcraft:steel_crowbar",
    "railcraft:diamond_crowbar",
    "railcraft:seasons_crowbar",
];

pub fn find_track_spec(block_id: &str) -> Option<TrackSpec> {
    TRACK_SPECS.iter().copied().find(|s| s.id == block_id)
}

/// Deterministic detector pulse tracker keyed by `(dimension, pos)`.
#[derive(Debug, Default)]
pub struct DetectorPulses {
    pub active: BTreeMap<(String, [i32; 3]), u32>,
}

impl DetectorPulses {
    pub fn trigger(&mut self, dim: &str, pos: [i32; 3]) -> bool {
        let key = (dim.to_string(), pos);
        let was_off = !self.active.contains_key(&key);
        self.active.insert(key, DETECTOR_PULSE_TICKS);
        was_off
    }

    pub fn is_powered(&self, dim: &str, pos: [i32; 3]) -> bool {
        self.active.contains_key(&(dim.to_string(), pos))
    }

    /// Decay all pulses by 1 tick; return positions that just turned off.
    pub fn tick(&mut self) -> Vec<(String, [i32; 3])> {
        let mut expired = Vec::new();
        for (k, ttl) in &mut self.active {
            if *ttl <= 1 {
                expired.push(k.clone());
            } else {
                *ttl -= 1;
            }
        }
        for k in &expired {
            self.active.remove(k);
        }
        expired
    }
}
