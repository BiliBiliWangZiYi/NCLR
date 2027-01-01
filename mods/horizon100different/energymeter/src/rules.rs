//! Pure domain rules for Energy Meter (`energymeter`).
//!
//! Zero Horizon types; independently unit-tested in `tests/logic/`.
//! Every constant, enum, and formula matches Energy Meter 1.21.1-0.5.3 (clean-room Rust rewrite).

use std::collections::VecDeque;
use std::fmt;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "energymeter";
/// Block and item id for the Energy Meter block.
pub const METER_ID: &str = "energymeter:meter";
/// Block and item id for the External Monitor block.
pub const MONITOR_ID: &str = "energymeter:monitor";
/// Block entity type id (without namespace) for the Energy Meter.
pub const METER_BE_NAME: &str = "meter";
/// Block entity type id (without namespace) for the External Monitor.
pub const MONITOR_BE_NAME: &str = "monitor";

/// Default and minimum measurement interval in server ticks (0.25 s).
pub const DEFAULT_INTERVAL: i32 = 5;
/// Hard lower bound for measurement interval in ticks.
pub const MIN_INTERVAL: i32 = 5;
/// Upper bound for config `default_interval`.
pub const MAX_DEFAULT_INTERVAL: i32 = 200;
/// Hard lower bound for zero tolerance in ticks.
pub const MIN_TOLERANCE: i32 = 5;
/// Default value for config `allow_meter_connections`.
pub const DEFAULT_ALLOW_METER_CONNECTIONS: bool = false;
/// Maximum output priority value in Transfer mode (4 = highest, 1 = lowest).
pub const MAX_PRIORITY: u8 = 4;
/// Minimum output priority value.
pub const MIN_PRIORITY: u8 = 1;
/// Number of graph history samples (10 intervals between 11 points).
pub const GRAPH_HISTORY_SIZE: usize = 11;
/// Default max monitor multiblock width.
pub const DEFAULT_MAX_WIDTH: i32 = 32;
/// Default max monitor multiblock height.
pub const DEFAULT_MAX_HEIGHT: i32 = 18;
/// Min monitor multiblock dimension.
pub const MIN_MONITOR_SIZE: i32 = 1;
/// Max monitor multiblock dimension.
pub const MAX_MONITOR_SIZE: i32 = 128;

/// NBT keys matching upstream `Constants.java`.
pub const NBT_SIDE_CONFIG: &str = "side_config";
pub const NBT_TRANSFER_MODE: &str = "transfer_mode";
pub const NBT_MEASURE_MODE: &str = "measure_mode";
pub const NBT_MEASURE_INTERVAL: &str = "measure_interval";
pub const NBT_ZERO_TOLERANCE: &str = "zero_tolerance";
pub const NBT_TRANSFER_LIMIT: &str = "transfer_limit";
pub const NBT_ENERGY_RATE: &str = "energy_rate";
pub const NBT_TOTAL_ENERGY: &str = "total_energy";
pub const NBT_MULTIBLOCK_WIDTH: &str = "width";
pub const NBT_MULTIBLOCK_HEIGHT: &str = "height";
pub const NBT_CONTROLLER_X: &str = "ctrl_x";
pub const NBT_CONTROLLER_Y: &str = "ctrl_y";
pub const NBT_CONTROLLER_Z: &str = "ctrl_z";

/// Validates a namespaced or local lowercase resource id.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Common configuration matching `Config.CommonConfig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnergyMeterConfig {
    pub default_interval: i32,
    pub allow_meter_connections: bool,
    pub max_width: i32,
    pub max_height: i32,
}

impl Default for EnergyMeterConfig {
    fn default() -> Self {
        Self {
            default_interval: DEFAULT_INTERVAL,
            allow_meter_connections: DEFAULT_ALLOW_METER_CONNECTIONS,
            max_width: DEFAULT_MAX_WIDTH,
            max_height: DEFAULT_MAX_HEIGHT,
        }
    }
}

impl EnergyMeterConfig {
    /// Clamps all values to the upstream `defineInRange` bounds.
    pub fn clamped(self) -> Self {
        Self {
            default_interval: self.default_interval.clamp(MIN_INTERVAL, MAX_DEFAULT_INTERVAL),
            allow_meter_connections: self.allow_meter_connections,
            max_width: self.max_width.clamp(MIN_MONITOR_SIZE, MAX_MONITOR_SIZE),
            max_height: self.max_height.clamp(MIN_MONITOR_SIZE, MAX_MONITOR_SIZE),
        }
    }
}

/// Six cardinal block directions matching Minecraft's `Direction` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Direction {
    Down = 0,
    Up = 1,
    North = 2,
    South = 3,
    West = 4,
    East = 5,
}

impl Direction {
    pub const ALL: [Direction; 6] = [
        Direction::Down,
        Direction::Up,
        Direction::North,
        Direction::South,
        Direction::West,
        Direction::East,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Direction::Down => "down",
            Direction::Up => "up",
            Direction::North => "north",
            Direction::South => "south",
            Direction::West => "west",
            Direction::East => "east",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "down" | "d" => Some(Direction::Down),
            "up" | "u" => Some(Direction::Up),
            "north" | "n" => Some(Direction::North),
            "south" | "s" => Some(Direction::South),
            "west" | "w" => Some(Direction::West),
            "east" | "e" => Some(Direction::East),
            _ => None,
        }
    }

    pub const fn opposite(self) -> Self {
        match self {
            Direction::Down => Direction::Up,
            Direction::Up => Direction::Down,
            Direction::North => Direction::South,
            Direction::South => Direction::North,
            Direction::West => Direction::East,
            Direction::East => Direction::West,
        }
    }

    pub const fn offset(self) -> [i32; 3] {
        match self {
            Direction::Down => [0, -1, 0],
            Direction::Up => [0, 1, 0],
            Direction::North => [0, 0, -1],
            Direction::South => [0, 0, 1],
            Direction::West => [-1, 0, 0],
            Direction::East => [1, 0, 0],
        }
    }

    pub const fn step(self, pos: [i32; 3], dist: i32) -> [i32; 3] {
        let d = self.offset();
        [pos[0] + d[0] * dist, pos[1] + d[1] * dist, pos[2] + d[2] * dist]
    }

    pub const fn is_vertical(self) -> bool {
        matches!(self, Direction::Down | Direction::Up)
    }

    /// Rotates a horizontal direction 90° clockwise looking down from above (N->E->S->W).
    pub const fn clock_wise_y(self) -> Self {
        match self {
            Direction::North => Direction::East,
            Direction::East => Direction::South,
            Direction::South => Direction::West,
            Direction::West => Direction::North,
            other => other,
        }
    }

    /// Rotates a horizontal direction 90° counter-clockwise looking down from above (N->W->S->E).
    pub const fn counter_clock_wise_y(self) -> Self {
        match self {
            Direction::North => Direction::West,
            Direction::West => Direction::South,
            Direction::South => Direction::East,
            Direction::East => Direction::North,
            other => other,
        }
    }

    /// Maps a world direction to a block-local side given the block's front `facing`.
    pub const fn relative_side(facing: Direction, world: Direction) -> BlockSide {
        if world as u8 == facing as u8 {
            return BlockSide::Front;
        }
        if world as u8 == facing.opposite() as u8 {
            return BlockSide::Back;
        }
        match facing {
            Direction::Up => match world {
                Direction::South => BlockSide::Bottom,
                Direction::North => BlockSide::Top,
                Direction::West => BlockSide::Left,
                Direction::East => BlockSide::Right,
                _ => BlockSide::Front,
            },
            Direction::Down => match world {
                Direction::North => BlockSide::Bottom,
                Direction::South => BlockSide::Top,
                Direction::West => BlockSide::Left,
                Direction::East => BlockSide::Right,
                _ => BlockSide::Front,
            },
            horiz => match world {
                Direction::Up => BlockSide::Top,
                Direction::Down => BlockSide::Bottom,
                w if w as u8 == horiz.clock_wise_y() as u8 => BlockSide::Left,
                _ => BlockSide::Right,
            },
        }
    }

    /// Maps a block-local side back to a world direction given the block's front `facing`.
    pub const fn world_dir(facing: Direction, side: BlockSide) -> Direction {
        match side {
            BlockSide::Front => facing,
            BlockSide::Back => facing.opposite(),
            BlockSide::Top => match facing {
                Direction::Up => Direction::North,
                Direction::Down => Direction::South,
                _ => Direction::Up,
            },
            BlockSide::Bottom => match facing {
                Direction::Up => Direction::South,
                Direction::Down => Direction::North,
                _ => Direction::Down,
            },
            BlockSide::Left => match facing {
                Direction::Up | Direction::Down => Direction::West,
                horiz => horiz.clock_wise_y(),
            },
            BlockSide::Right => match facing {
                Direction::Up | Direction::Down => Direction::East,
                horiz => horiz.counter_clock_wise_y(),
            },
        }
    }

    /// Computes `(facing, bottom)` for placement from player look vector `(dx, dy, dz)`
    /// (pointing toward the player, matching `FacingEntityBlock`).
    pub fn from_look_toward_player(dx: f64, dy: f64, dz: f64) -> (Direction, Direction) {
        let ax = dx.abs();
        let ay = dy.abs();
        let az = dz.abs();
        if ay > ax && ay > az {
            let facing = if dy > 0.0 { Direction::Up } else { Direction::Down };
            let horiz = if ax >= az {
                if dx >= 0.0 { Direction::East } else { Direction::West }
            } else if dz >= 0.0 {
                Direction::South
            } else {
                Direction::North
            };
            // Bottom edge points away from the viewer when looking down/up at the face.
            let bottom = if facing == Direction::Up { horiz } else { horiz.opposite() };
            (facing, bottom)
        } else if ax >= az {
            let facing = if dx >= 0.0 { Direction::East } else { Direction::West };
            (facing, Direction::Down)
        } else {
            let facing = if dz >= 0.0 { Direction::South } else { Direction::North };
            (facing, Direction::Down)
        }
    }
}

/// Block-local side names relative to the display front.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockSide {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}

impl BlockSide {
    pub const fn as_str(self) -> &'static str {
        match self {
            BlockSide::Front => "front",
            BlockSide::Back => "back",
            BlockSide::Left => "left",
            BlockSide::Right => "right",
            BlockSide::Top => "top",
            BlockSide::Bottom => "bottom",
        }
    }
}

/// Per-side I/O setting matching `IoConfig.IoSetting`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum IoSetting {
    #[default]
    Off = 0,
    In = 1,
    Out = 2,
}

impl IoSetting {
    pub const fn as_str(self) -> &'static str {
        match self {
            IoSetting::Off => "off",
            IoSetting::In => "in",
            IoSetting::Out => "out",
        }
    }

    pub const fn upper_str(self) -> &'static str {
        match self {
            IoSetting::Off => "OFF",
            IoSetting::In => "IN",
            IoSetting::Out => "OUT",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "off" | "none" | "disabled" => Some(IoSetting::Off),
            "in" | "input" => Some(IoSetting::In),
            "out" | "output" => Some(IoSetting::Out),
            _ => None,
        }
    }

    pub const fn is_input(self) -> bool {
        matches!(self, IoSetting::In)
    }

    pub const fn is_output(self) -> bool {
        matches!(self, IoSetting::Out)
    }
}

/// Per-side I/O setting plus priority (1..=4, where 4 is highest priority).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IoSettingWithPriority {
    pub setting: IoSetting,
    pub priority: u8,
}

impl Default for IoSettingWithPriority {
    fn default() -> Self {
        Self::OFF
    }
}

impl IoSettingWithPriority {
    pub const OFF: Self = Self { setting: IoSetting::Off, priority: MIN_PRIORITY };
    pub const IN: Self = Self { setting: IoSetting::In, priority: MIN_PRIORITY };

    pub const fn out(priority: u8) -> Self {
        let p = if priority < MIN_PRIORITY {
            MIN_PRIORITY
        } else if priority > MAX_PRIORITY {
            MAX_PRIORITY
        } else {
            priority
        };
        Self { setting: IoSetting::Out, priority: p }
    }

    pub const fn new(setting: IoSetting, priority: u8) -> Self {
        match setting {
            IoSetting::Off => Self::OFF,
            IoSetting::In => Self::IN,
            IoSetting::Out => Self::out(priority),
        }
    }
}

/// Six-side I/O configuration matching `IoConfig.java`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IoConfig {
    sides: [IoSettingWithPriority; 6],
}

impl Default for IoConfig {
    fn default() -> Self {
        Self { sides: [IoSettingWithPriority::OFF; 6] }
    }
}

impl IoConfig {
    pub fn get(&self, dir: Direction) -> IoSettingWithPriority {
        self.sides[dir as usize]
    }

    /// Sets a world direction's I/O setting. Returns `true` if the value changed.
    pub fn set(&mut self, dir: Direction, val: IoSettingWithPriority) -> bool {
        let normalized = IoSettingWithPriority::new(val.setting, val.priority);
        if self.sides[dir as usize] == normalized {
            return false;
        }
        self.sides[dir as usize] = normalized;
        true
    }

    /// Sets a direction while respecting the rule that the display `front` face cannot be configured.
    pub fn set_respecting_front(
        &mut self,
        facing: Direction,
        dir: Direction,
        mode: TransferMode,
        val: IoSettingWithPriority,
    ) -> Result<bool, &'static str> {
        if dir == facing {
            return Err("front face is reserved for display");
        }
        if mode == TransferMode::Consume && val.setting == IoSetting::Out {
            return Err("outputs are disallowed in consume mode");
        }
        Ok(self.set(dir, val))
    }

    /// Resets all 6 sides to `OFF`.
    pub fn reset(&mut self) {
        self.sides = [IoSettingWithPriority::OFF; 6];
    }

    pub fn has_input(&self) -> bool {
        self.sides.iter().any(|s| s.setting.is_input())
    }

    pub fn has_output(&self) -> bool {
        self.sides.iter().any(|s| s.setting.is_output())
    }

    /// Returns output directions ordered by descending priority (4 down to 1),
    /// breaking ties deterministically in `Direction::ALL` order.
    pub fn outputs_by_priority_desc(&self) -> Vec<(Direction, u8)> {
        let mut out = Vec::new();
        for prio in (MIN_PRIORITY..=MAX_PRIORITY).rev() {
            for dir in Direction::ALL {
                let s = self.sides[dir as usize];
                if s.setting.is_output() && s.priority == prio {
                    out.push((dir, s.priority));
                }
            }
        }
        out
    }

    /// Compact deterministic string form, e.g. `"0:0,0:0,1:1,2:4,0:0,0:0"`.
    pub fn encode_compact(&self) -> String {
        self.sides
            .iter()
            .map(|s| format!("{}:{}", s.setting as u8, s.priority))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Parses compact string form back into an `IoConfig`.
    pub fn decode_compact(s: &str) -> Self {
        let mut cfg = Self::default();
        for (i, part) in s.split(',').enumerate().take(6) {
            let mut it = part.split(':');
            let setting = match it.next().and_then(|v| v.parse::<u8>().ok()) {
                Some(1) => IoSetting::In,
                Some(2) => IoSetting::Out,
                _ => IoSetting::Off,
            };
            let priority = it.next().and_then(|v| v.parse::<u8>().ok()).unwrap_or(MIN_PRIORITY);
            cfg.sides[i] = IoSettingWithPriority::new(setting, priority);
        }
        cfg
    }

    /// Human-readable summary map matching `MeterPeripheral.createIoConfigStringMap()`.
    pub fn as_upper_pairs(&self) -> [(Direction, &'static str, u8); 6] {
        [
            (Direction::Down, self.sides[0].setting.upper_str(), self.sides[0].priority),
            (Direction::Up, self.sides[1].setting.upper_str(), self.sides[1].priority),
            (Direction::North, self.sides[2].setting.upper_str(), self.sides[2].priority),
            (Direction::South, self.sides[3].setting.upper_str(), self.sides[3].priority),
            (Direction::West, self.sides[4].setting.upper_str(), self.sides[4].priority),
            (Direction::East, self.sides[5].setting.upper_str(), self.sides[5].priority),
        ]
    }
}

/// Transfer mode matching `MeterBlockEntity.TransferMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransferMode {
    #[default]
    Split = 0,
    Transfer = 1,
    Consume = 2,
}

impl TransferMode {
    pub const fn requires_input(self) -> bool {
        true
    }

    pub const fn requires_output(self) -> bool {
        !matches!(self, TransferMode::Consume)
    }

    pub const fn active_status(self) -> ConnectionStatus {
        match self {
            TransferMode::Split => ConnectionStatus::Splitting,
            TransferMode::Transfer => ConnectionStatus::Transferring,
            TransferMode::Consume => ConnectionStatus::Consuming,
        }
    }

    pub const fn is_correctly_configured(self, has_input: bool, has_output: bool) -> bool {
        (!self.requires_input() || has_input) && (!self.requires_output() || has_output)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            TransferMode::Split => "split",
            TransferMode::Transfer => "transfer",
            TransferMode::Consume => "consume",
        }
    }

    pub const fn upper_str(self) -> &'static str {
        match self {
            TransferMode::Split => "SPLIT",
            TransferMode::Transfer => "TRANSFER",
            TransferMode::Consume => "CONSUME",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "split" | "0" => Some(TransferMode::Split),
            "transfer" | "1" => Some(TransferMode::Transfer),
            "consume" | "2" => Some(TransferMode::Consume),
            _ => None,
        }
    }

    pub const fn from_ordinal(v: i32) -> Self {
        match v {
            1 => TransferMode::Transfer,
            2 => TransferMode::Consume,
            _ => TransferMode::Split,
        }
    }
}

/// Measurement mode matching `MeterBlockEntity.MeasureMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MeasureMode {
    #[default]
    Instant = 0,
    Smoothed = 1,
}

impl MeasureMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            MeasureMode::Instant => "instant",
            MeasureMode::Smoothed => "smoothed",
        }
    }

    pub const fn upper_str(self) -> &'static str {
        match self {
            MeasureMode::Instant => "INSTANT",
            MeasureMode::Smoothed => "SMOOTHED",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "instant" | "0" => Some(MeasureMode::Instant),
            "smoothed" | "smooth" | "1" => Some(MeasureMode::Smoothed),
            _ => None,
        }
    }

    pub const fn from_ordinal(v: i32) -> Self {
        match v {
            1 => MeasureMode::Smoothed,
            _ => MeasureMode::Instant,
        }
    }
}

/// Connection status matching `MeterBlockEntity.ConnectionStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionStatus {
    #[default]
    Disconnected = 0,
    Idle = 1,
    Splitting = 2,
    Transferring = 3,
    Consuming = 4,
}

impl ConnectionStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            ConnectionStatus::Disconnected => "disconnected",
            ConnectionStatus::Idle => "idle",
            ConnectionStatus::Splitting => "splitting",
            ConnectionStatus::Transferring => "transferring",
            ConnectionStatus::Consuming => "consuming",
        }
    }

    pub const fn upper_str(self) -> &'static str {
        match self {
            ConnectionStatus::Disconnected => "DISCONNECTED",
            ConnectionStatus::Idle => "IDLE",
            ConnectionStatus::Splitting => "SPLITTING",
            ConnectionStatus::Transferring => "TRANSFERRING",
            ConnectionStatus::Consuming => "CONSUMING",
        }
    }
}

/// Result of ending a measurement cycle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeasuredEnergy {
    pub total_in_interval: i64,
    pub average_rate: f64,
}

/// Core energy accounting and distribution engine matching `EnergyHandler.java`.
#[derive(Debug, Clone, Default)]
pub struct EnergyHandlerState {
    pub energy_per_tick: i64,
    pub energy_per_interval: i64,
    pub last_interval_average: f64,
    pub ticks_without_energy: i32,
}

impl EnergyHandlerState {
    /// Ends the current interval and returns the measured energy and rate.
    ///
    /// Exact upstream formula:
    /// - `smoothed`: `(energy_per_interval + last_interval_average) / (measure_interval + 1)`
    /// - `instant`:  `energy_per_interval / measure_interval`
    pub fn calculate_and_restart_cycle(
        &mut self,
        measure_interval: i32,
        smoothed: bool,
    ) -> MeasuredEnergy {
        let interval = measure_interval.max(MIN_INTERVAL) as f64;
        let avg = if smoothed {
            (self.energy_per_interval as f64 + self.last_interval_average) / (interval + 1.0)
        } else {
            self.energy_per_interval as f64 / interval
        };
        self.last_interval_average = avg;
        let measured = MeasuredEnergy {
            total_in_interval: self.energy_per_interval,
            average_rate: avg,
        };
        self.energy_per_interval = 0;
        self.energy_per_tick = 0;
        self.ticks_without_energy = 0;
        measured
    }

    /// Resets per-tick/interval accumulators without touching `last_interval_average`.
    pub fn reset_accumulators(&mut self) {
        self.energy_per_interval = 0;
        self.energy_per_tick = 0;
        self.ticks_without_energy = 0;
    }

    /// Advances the zero-tolerance watchdog by one server tick.
    /// Tolerance is inclusive: if `zero_tolerance == 5`, 5 silent ticks are allowed
    /// and the 6th tick ends the cycle early with 0 rate.
    pub fn tick(&mut self, zero_tolerance: i32, measure_interval: i32) -> Option<MeasuredEnergy> {
        if self.energy_per_tick > 0 {
            self.ticks_without_energy = 0;
            self.energy_per_tick = 0;
            return None;
        }
        self.ticks_without_energy = self.ticks_without_energy.saturating_add(1);
        if self.ticks_without_energy > zero_tolerance.max(MIN_TOLERANCE) {
            self.energy_per_interval = 0;
            return Some(self.calculate_and_restart_cycle(measure_interval, false));
        }
        None
    }

    /// Forwards `amount` energy according to `mode`, `transfer_limit`, and per-output `capacities`.
    /// Returns `(accepted_total, sent_per_output)`.
    /// When `transfer_limit <= 0`, transfer is unlimited.
    pub fn forward_energy(
        &mut self,
        mode: TransferMode,
        transfer_limit: i64,
        amount: i32,
        capacities: &[i32],
        simulate: bool,
        seed: u64,
    ) -> (i32, Vec<i32>) {
        if amount <= 0 {
            return (0, vec![0; capacities.len()]);
        }
        if mode == TransferMode::Consume {
            if !simulate {
                self.energy_per_interval = self.energy_per_interval.saturating_add(amount as i64);
                self.energy_per_tick = self.energy_per_tick.saturating_add(amount as i64);
            }
            return (amount, vec![0; capacities.len()]);
        }

        let mut capped = amount;
        if transfer_limit > 0 {
            let remaining_limit = transfer_limit.saturating_sub(self.energy_per_tick);
            if remaining_limit <= 0 {
                return (0, vec![0; capacities.len()]);
            }
            capped = capped.min(remaining_limit.min(i32::MAX as i64) as i32);
        }

        let clean_caps: Vec<i32> = capacities.iter().map(|&c| c.max(0).min(capped)).collect();
        let cap_sum: i64 = clean_caps.iter().map(|&c| c as i64).sum();
        if cap_sum <= 0 {
            return (0, vec![0; capacities.len()]);
        }

        if simulate {
            let accepted = cap_sum.min(capped as i64) as i32;
            return (accepted, vec![0; capacities.len()]);
        }

        let alloc = if cap_sum <= capped as i64 {
            clean_caps
        } else {
            match mode {
                TransferMode::Split => split_energy(&clean_caps, capped, seed),
                TransferMode::Transfer => transfer_energy(&clean_caps, capped),
                TransferMode::Consume => vec![0; capacities.len()],
            }
        };

        let accepted: i32 = alloc.iter().copied().sum();
        self.energy_per_interval = self.energy_per_interval.saturating_add(accepted as i64);
        self.energy_per_tick = self.energy_per_tick.saturating_add(accepted as i64);
        (accepted, alloc)
    }
}

/// Deterministic water-filling even split matching `EnergyHandler.splitEnergyBetweenOutputs`.
/// Remainder units are distributed using a deterministic SplitMix64 shuffle driven by `seed`.
pub fn split_energy(capacities: &[i32], total_energy: i32, seed: u64) -> Vec<i32> {
    let n = capacities.len();
    let mut alloc = vec![0i32; n];
    if n == 0 || total_energy <= 0 {
        return alloc;
    }

    let mut remaining = total_energy;
    let mut active: Vec<usize> = (0..n).filter(|&i| capacities[i] > 0).collect();

    while !active.is_empty() && remaining > 0 {
        let share = (remaining / active.len() as i32).max(1);
        let mut any_satisfied = false;
        let mut next_active = Vec::with_capacity(active.len());

        for idx in active.iter().copied() {
            let cap = capacities[idx];
            if cap <= share {
                alloc[idx] = cap;
                remaining -= cap;
                any_satisfied = true;
            } else {
                next_active.push(idx);
            }
        }

        if !any_satisfied {
            let mut given_this_round = 0i32;
            for idx in next_active.iter().copied() {
                let left = capacities[idx] - alloc[idx];
                let give = share.min(left).min(remaining - given_this_round);
                alloc[idx] += give;
                given_this_round += give;
            }
            remaining -= given_this_round;
            active = next_active;
            break;
        }
        active = next_active;
    }

    // Distribute any leftover remainder across outputs that still have capacity.
    if remaining > 0 && !active.is_empty() {
        let mut order = active;
        let mut rng = seed ^ 0x9E37_79B9_7F4A_7C15;
        for i in (1..order.len()).rev() {
            rng = splitmix64(rng);
            let j = (rng as usize) % (i + 1);
            order.swap(i, j);
        }
        for idx in order {
            if remaining <= 0 {
                break;
            }
            let left = capacities[idx] - alloc[idx];
            if left <= 0 {
                continue;
            }
            let give = left.min(remaining);
            alloc[idx] += give;
            remaining -= give;
        }
    }

    alloc
}

/// Priority-ordered greedy transfer matching `EnergyHandler.transferEnergyToOutputs`.
/// `capacities` must already be sorted in descending output priority order.
pub fn transfer_energy(capacities: &[i32], total_energy: i32) -> Vec<i32> {
    let mut alloc = vec![0i32; capacities.len()];
    let mut remaining = total_energy.max(0);
    for (i, &cap) in capacities.iter().enumerate() {
        if remaining <= 0 {
            break;
        }
        let give = remaining.min(cap.max(0));
        alloc[i] = give;
        remaining -= give;
    }
    alloc
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Formatted energy value and unit suffix matching `NumberFormatter.java`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatResult {
    pub value: String,
    pub unit: String,
}

impl FormatResult {
    pub fn energy_with_unit(&self) -> String {
        format!("{} {}", self.value, self.unit)
    }
}

/// Formats energy values using SI prefixes, dividing by 1000.0, rounding DOWN (truncation),
/// with 1..=3 fractional digits — matching upstream `NumberFormatter.formatEnergy`.
pub fn format_energy(raw: f64) -> FormatResult {
    const PREFIXES: [&str; 9] = ["", "k", "M", "G", "T", "P", "E", "Z", "Y"];
    let negative = raw < 0.0;
    let mut val = if raw.is_finite() { raw.abs() } else { 0.0 };
    let mut idx = 0usize;
    while val >= 1000.0 && idx < PREFIXES.len() - 1 {
        val /= 1000.0;
        idx += 1;
    }
    // RoundingMode.DOWN to 3 decimal places.
    let scaled = (val * 1000.0).floor() / 1000.0;
    let mut formatted = format!("{scaled:.3}");
    // Trim trailing zeros while preserving at least 1 fractional digit.
    if let Some(dot) = formatted.find('.') {
        while formatted.len() > dot + 2 && formatted.ends_with('0') {
            formatted.pop();
        }
    }
    if negative && scaled > 0.0 {
        formatted.insert(0, '-');
    }
    FormatResult { value: formatted, unit: format!("{}FE/t", PREFIXES[idx]) }
}

/// Single normalized point on the 10-interval graph.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GraphPoint {
    pub x: f32,
    pub y: f32,
    pub rate: f64,
}

/// Rolling graph history matching `GraphHandler.java`.
#[derive(Debug, Clone, Default)]
pub struct GraphHandler {
    history: VecDeque<f64>,
    points: Vec<GraphPoint>,
    y_label: String,
    last_snapshot_time: i64,
    new_rate_after_snapshot: bool,
    pub paused: bool,
    pub progress: f32,
}

impl GraphHandler {
    pub fn clear(&mut self) {
        self.history.clear();
        self.points.clear();
        self.y_label.clear();
        self.last_snapshot_time = 0;
        self.new_rate_after_snapshot = false;
        self.paused = false;
        self.progress = 0.0;
    }

    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
    }

    pub fn track_rate(&mut self, rate: f64) {
        if self.history.len() == GRAPH_HISTORY_SIZE {
            self.history.pop_front();
        }
        self.history.push_back(rate.max(0.0));
        self.new_rate_after_snapshot = true;
    }

    pub fn tick(&mut self, now_tick: i64, interval_ticks: i64) {
        if self.paused {
            return;
        }
        if self.new_rate_after_snapshot {
            let max_rate = self.history.iter().copied().fold(0.0_f64, f64::max);
            let max_y = max_rate * 1.1;
            let scale = if max_rate > 0.0 { max_y } else { 1.0 };
            self.y_label = if max_y > 0.0 {
                format_energy(max_y).energy_with_unit()
            } else {
                String::new()
            };
            let len = self.history.len();
            self.points = self
                .history
                .iter()
                .enumerate()
                .map(|(i, &rate)| {
                    let x = if len == 1 {
                        0.5
                    } else {
                        i as f32 / (len - 1) as f32
                    };
                    let y = (rate / scale) as f32;
                    GraphPoint { x, y, rate }
                })
                .collect();
            self.last_snapshot_time = now_tick;
            self.new_rate_after_snapshot = false;
        }
        if interval_ticks > 0 {
            let p = (now_tick - self.last_snapshot_time) as f32 / interval_ticks as f32;
            self.progress = p.clamp(0.0, 1.0);
        }
    }

    pub fn points(&self) -> &[GraphPoint] {
        &self.points
    }

    pub fn y_label(&self) -> &str {
        &self.y_label
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }
}

/// Errors returned by `eval_math_expression`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MathError {
    Empty,
    UnexpectedChar(char),
    UnexpectedToken,
    UnmatchedParen,
    DivisionByZero,
    NonFiniteResult,
}

impl fmt::Display for MathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MathError::Empty => write!(f, "empty expression"),
            MathError::UnexpectedChar(c) => write!(f, "unexpected character '{c}'"),
            MathError::UnexpectedToken => write!(f, "unexpected token"),
            MathError::UnmatchedParen => write!(f, "unmatched parenthesis"),
            MathError::DivisionByZero => write!(f, "division by zero"),
            MathError::NonFiniteResult => write!(f, "result is not finite"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tok {
    Num(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    LParen,
    RParen,
}

fn tokenize_math(input: &str) -> Result<Vec<Tok>, MathError> {
    let mut out = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match c {
            '+' => {
                out.push(Tok::Plus);
                i += 1;
            }
            '-' => {
                out.push(Tok::Minus);
                i += 1;
            }
            '*' => {
                out.push(Tok::Star);
                i += 1;
            }
            '/' => {
                out.push(Tok::Slash);
                i += 1;
            }
            '^' => {
                out.push(Tok::Caret);
                i += 1;
            }
            '(' => {
                out.push(Tok::LParen);
                i += 1;
            }
            ')' => {
                out.push(Tok::RParen);
                i += 1;
            }
            '0'..='9' | '.' => {
                let mut buf = String::new();
                let mut seen_dot = false;
                while i < chars.len() {
                    let ch = chars[i];
                    if ch.is_ascii_digit() {
                        buf.push(ch);
                        i += 1;
                    } else if ch == '.' && !seen_dot {
                        seen_dot = true;
                        buf.push(ch);
                        i += 1;
                    } else if ch == ',' || ch == '_' {
                        i += 1;
                    } else {
                        break;
                    }
                }
                let n = buf.parse::<f64>().map_err(|_| MathError::UnexpectedToken)?;
                out.push(Tok::Num(n));
            }
            other => return Err(MathError::UnexpectedChar(other)),
        }
    }
    Ok(out)
}

struct MathParser<'a> {
    tokens: &'a [Tok],
    pos: usize,
}

impl<'a> MathParser<'a> {
    fn peek(&self) -> Option<Tok> {
        self.tokens.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.peek()?;
        self.pos += 1;
        Some(t)
    }

    fn parse_expr(&mut self) -> Result<f64, MathError> {
        let mut lhs = self.parse_term()?;
        while let Some(t) = self.peek() {
            match t {
                Tok::Plus => {
                    self.next();
                    lhs += self.parse_term()?;
                }
                Tok::Minus => {
                    self.next();
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_term(&mut self) -> Result<f64, MathError> {
        let mut lhs = self.parse_unary()?;
        while let Some(t) = self.peek() {
            match t {
                Tok::Star => {
                    self.next();
                    lhs *= self.parse_unary()?;
                }
                Tok::Slash => {
                    self.next();
                    let rhs = self.parse_unary()?;
                    if rhs == 0.0 {
                        return Err(MathError::DivisionByZero);
                    }
                    lhs /= rhs;
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<f64, MathError> {
        match self.peek() {
            Some(Tok::Plus) => {
                self.next();
                self.parse_unary()
            }
            Some(Tok::Minus) => {
                self.next();
                Ok(-self.parse_unary()?)
            }
            _ => self.parse_power(),
        }
    }

    fn parse_power(&mut self) -> Result<f64, MathError> {
        let base = self.parse_primary()?;
        if let Some(Tok::Caret) = self.peek() {
            self.next();
            let exp = self.parse_unary()?;
            let res = base.powf(exp);
            if !res.is_finite() {
                return Err(MathError::NonFiniteResult);
            }
            Ok(res)
        } else {
            Ok(base)
        }
    }

    fn parse_primary(&mut self) -> Result<f64, MathError> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(n),
            Some(Tok::LParen) => {
                let v = self.parse_expr()?;
                match self.next() {
                    Some(Tok::RParen) => Ok(v),
                    _ => Err(MathError::UnmatchedParen),
                }
            }
            _ => Err(MathError::UnexpectedToken),
        }
    }
}

/// Evaluates an arithmetic expression (`+ - * / ^` and parentheses) and rounds to the nearest integer,
/// matching `MathExpressionParser.java`.
pub fn eval_math_expression(input: &str) -> Result<i64, MathError> {
    let tokens = tokenize_math(input)?;
    if tokens.is_empty() {
        return Err(MathError::Empty);
    }
    let mut parser = MathParser { tokens: &tokens, pos: 0 };
    let val = parser.parse_expr()?;
    if parser.pos != tokens.len() {
        return Err(MathError::UnexpectedToken);
    }
    if !val.is_finite() {
        return Err(MathError::NonFiniteResult);
    }
    let rounded = val.round();
    if rounded > i64::MAX as f64 {
        Ok(i64::MAX)
    } else if rounded < i64::MIN as f64 {
        Ok(i64::MIN)
    } else {
        Ok(rounded as i64)
    }
}

/// Pure NBT snapshot struct matching `MeterBlockEntity.saveAdditional`/`loadAdditional`.
#[derive(Debug, Clone, PartialEq)]
pub struct MeterNbt {
    pub side_config: String,
    pub transfer_mode: i32,
    pub measure_mode: i32,
    pub measure_interval: i32,
    pub zero_tolerance: i32,
    pub transfer_limit: i64,
    pub energy_rate: f64,
    pub total_energy: i64,
}

/// Structured snapshot matching all 11 fields of `MeterPeripheral.getData()`.
#[derive(Debug, Clone, PartialEq)]
pub struct MeterSnapshot {
    pub transfer_mode: &'static str,
    pub measure_mode: &'static str,
    pub measure_interval: i32,
    pub zero_tolerance: i32,
    pub transfer_limit: i64,
    pub energy_rate: f64,
    pub total_energy: i64,
    pub connection_status: &'static str,
    pub has_input: bool,
    pub has_output: bool,
    pub io_config: [(Direction, &'static str, u8); 6],
}

/// Full runtime state of an Energy Meter block entity.
#[derive(Debug, Clone)]
pub struct MeterState {
    pub io_config: IoConfig,
    pub transfer_mode: TransferMode,
    pub measure_mode: MeasureMode,
    pub measure_interval: i32,
    pub zero_tolerance: i32,
    pub transfer_limit: i64,
    pub energy_rate: f64,
    pub total_energy: i64,
    pub connection_status: ConnectionStatus,
    pub energy_handler: EnergyHandlerState,
    pub graph_handler: GraphHandler,
    pub last_interval_tick: i64,
}

impl Default for MeterState {
    fn default() -> Self {
        Self::new(EnergyMeterConfig::default())
    }
}

impl MeterState {
    pub fn new(cfg: EnergyMeterConfig) -> Self {
        let cfg = cfg.clamped();
        Self {
            io_config: IoConfig::default(),
            transfer_mode: TransferMode::Split,
            measure_mode: MeasureMode::Instant,
            measure_interval: cfg.default_interval,
            zero_tolerance: cfg.default_interval,
            transfer_limit: 0,
            energy_rate: 0.0,
            total_energy: 0,
            connection_status: ConnectionStatus::Disconnected,
            energy_handler: EnergyHandlerState::default(),
            graph_handler: GraphHandler::default(),
            last_interval_tick: 0,
        }
    }

    pub fn from_nbt(nbt: &MeterNbt) -> Self {
        let mut s = Self::default();
        s.io_config = IoConfig::decode_compact(&nbt.side_config);
        s.transfer_mode = TransferMode::from_ordinal(nbt.transfer_mode);
        s.measure_mode = MeasureMode::from_ordinal(nbt.measure_mode);
        s.measure_interval = nbt.measure_interval.max(MIN_INTERVAL);
        s.zero_tolerance = nbt.zero_tolerance.max(MIN_TOLERANCE);
        s.transfer_limit = nbt.transfer_limit.max(0);
        s.energy_rate = if nbt.energy_rate.is_finite() { nbt.energy_rate.max(0.0) } else { 0.0 };
        s.total_energy = nbt.total_energy.max(0);
        s.update_connection_status();
        s
    }

    pub fn to_nbt(&self) -> MeterNbt {
        MeterNbt {
            side_config: self.io_config.encode_compact(),
            transfer_mode: self.transfer_mode as i32,
            measure_mode: self.measure_mode as i32,
            measure_interval: self.measure_interval,
            zero_tolerance: self.zero_tolerance,
            transfer_limit: self.transfer_limit,
            energy_rate: self.energy_rate,
            total_energy: self.total_energy,
        }
    }

    pub fn set_measure_interval(&mut self, interval: i32) {
        self.measure_interval = interval.max(MIN_INTERVAL);
        self.graph_handler.clear();
    }

    pub fn set_zero_tolerance(&mut self, tolerance: i32) {
        self.zero_tolerance = tolerance.max(MIN_TOLERANCE);
    }

    pub fn set_transfer_limit(&mut self, limit: i64) {
        self.transfer_limit = limit.max(0);
    }

    pub fn set_transfer_mode(&mut self, mode: TransferMode) {
        self.transfer_mode = mode;
        self.energy_handler.reset_accumulators();
        self.energy_rate = 0.0;
        self.update_connection_status();
    }

    pub fn set_measure_mode(&mut self, mode: MeasureMode) {
        self.measure_mode = mode;
    }

    pub fn reset_total(&mut self) {
        self.total_energy = 0;
        self.graph_handler.clear();
    }

    /// Recomputes `connection_status` matching `MeterBlockEntity.updateConnectionStatus()`.
    /// Returns `true` if status changed.
    pub fn update_connection_status(&mut self) -> bool {
        let next = if !self
            .transfer_mode
            .is_correctly_configured(self.io_config.has_input(), self.io_config.has_output())
        {
            ConnectionStatus::Disconnected
        } else if self.energy_rate > 0.0 || self.energy_handler.energy_per_interval > 0 {
            self.transfer_mode.active_status()
        } else {
            ConnectionStatus::Idle
        };
        let changed = self.connection_status != next;
        self.connection_status = next;
        changed
    }

    /// Advances the meter by one server tick at `game_time`. Returns `true` if persistent state changed.
    pub fn tick(&mut self, game_time: i64) -> bool {
        let mut dirty = false;
        let prev_status = self.connection_status;

        if !self
            .transfer_mode
            .is_correctly_configured(self.io_config.has_input(), self.io_config.has_output())
        {
            self.connection_status = ConnectionStatus::Disconnected;
            self.energy_handler.reset_accumulators();
            return prev_status != self.connection_status;
        }

        if let Some(early) = self.energy_handler.tick(self.zero_tolerance, self.measure_interval) {
            self.energy_rate = early.average_rate;
            self.graph_handler.track_rate(early.average_rate);
            self.last_interval_tick = game_time;
            dirty = true;
        } else if game_time.saturating_sub(self.last_interval_tick) >= self.measure_interval as i64 {
            let measured = self
                .energy_handler
                .calculate_and_restart_cycle(self.measure_interval, self.measure_mode == MeasureMode::Smoothed);
            self.energy_rate = measured.average_rate;
            if measured.total_in_interval > 0 {
                self.total_energy = self.total_energy.saturating_add(measured.total_in_interval);
            }
            self.graph_handler.track_rate(measured.average_rate);
            self.last_interval_tick = game_time;
            dirty = true;
        }

        self.graph_handler.tick(game_time, self.measure_interval as i64);
        if self.update_connection_status() {
            dirty = true;
        }
        dirty
    }

    /// Injects energy into the meter directly (for testing/commands or capability forwarding).
    pub fn inject(&mut self, amount: i32, simulate: bool, capacities: &[i32], seed: u64) -> (i32, Vec<i32>) {
        let (accepted, alloc) = self.energy_handler.forward_energy(
            self.transfer_mode,
            self.transfer_limit,
            amount,
            capacities,
            simulate,
            seed,
        );
        if !simulate && accepted > 0 {
            self.update_connection_status();
        }
        (accepted, alloc)
    }

    /// Comparator signal (0..=15): linear ratio when `transfer_limit > 0`, otherwise log10 scale.
    pub fn analog_signal(&self) -> i32 {
        if self.energy_rate <= 0.0 {
            return 0;
        }
        if self.transfer_limit > 0 {
            ((self.energy_rate / self.transfer_limit as f64) * 15.0)
                .ceil()
                .clamp(1.0, 15.0) as i32
        } else {
            (self.energy_rate.log10() * 2.0 + 1.0).floor().clamp(1.0, 15.0) as i32
        }
    }

    pub fn snapshot(&self) -> MeterSnapshot {
        MeterSnapshot {
            transfer_mode: self.transfer_mode.upper_str(),
            measure_mode: self.measure_mode.upper_str(),
            measure_interval: self.measure_interval,
            zero_tolerance: self.zero_tolerance,
            transfer_limit: self.transfer_limit,
            energy_rate: self.energy_rate,
            total_energy: self.total_energy,
            connection_status: self.connection_status.upper_str(),
            has_input: self.io_config.has_input(),
            has_output: self.io_config.has_output(),
            io_config: self.io_config.as_upper_pairs(),
        }
    }

    pub fn format_status_line(&self) -> String {
        let rate = format_energy(self.energy_rate).energy_with_unit();
        let total = format_energy(self.total_energy as f64);
        let pending_suffix = if self.energy_handler.energy_per_interval > 0 {
            let p = format_energy(self.energy_handler.energy_per_interval as f64);
            format!(" | Pending: {} {}FE", p.value, p.unit.trim_end_matches("FE/t"))
        } else {
            String::new()
        };
        format!(
            "Rate: {rate} | Total: {} {}FE{pending_suffix} | Status: {} | Mode: {}/{} | Int: {}t Tol: {}t Lim: {}",
            total.value,
            total.unit.trim_end_matches("FE/t"),
            self.connection_status.upper_str(),
            self.transfer_mode.upper_str(),
            self.measure_mode.upper_str(),
            self.measure_interval,
            self.zero_tolerance,
            self.transfer_limit
        )
    }
}

/// Pure NBT snapshot struct matching `MonitorBlockEntity.saveAdditional`/`loadAdditional`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MonitorNbt {
    pub width: i32,
    pub height: i32,
}

/// Returns all block positions belonging to a formed `width x height` monitor rectangle
/// anchored at `controller` (bottom-left cell in screen space).
pub fn monitor_cells_in_rect(
    controller: [i32; 3],
    width: i32,
    height: i32,
    facing: Direction,
    bottom: Direction,
) -> Vec<[i32; 3]> {
    if width <= 0 || height <= 0 {
        return Vec::new();
    }
    let (right, up) = monitor_screen_axes(facing, bottom);
    let mut out = Vec::with_capacity((width * height) as usize);
    for row in 0..height {
        let row_start = up.step(controller, row);
        for col in 0..width {
            out.push(right.step(row_start, col));
        }
    }
    out
}

/// All 18 multiblock frame variants matching `MultiblockType.java`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MultiblockType {
    None,
    SelfOnly,
    Normal,
    Middle,
    Vertical,
    Horizontal,
    SideU,
    SideD,
    SideL,
    SideR,
    CornerU,
    CornerD,
    CornerL,
    CornerR,
    CornerUL,
    CornerUR,
    CornerDL,
    CornerDR,
}

impl MultiblockType {
    pub const fn as_str(self) -> &'static str {
        match self {
            MultiblockType::None => "none",
            MultiblockType::SelfOnly => "self",
            MultiblockType::Normal => "normal",
            MultiblockType::Middle => "middle",
            MultiblockType::Vertical => "vertical",
            MultiblockType::Horizontal => "horizontal",
            MultiblockType::SideU => "side_u",
            MultiblockType::SideD => "side_d",
            MultiblockType::SideL => "side_l",
            MultiblockType::SideR => "side_r",
            MultiblockType::CornerU => "corner_u",
            MultiblockType::CornerD => "corner_d",
            MultiblockType::CornerL => "corner_l",
            MultiblockType::CornerR => "corner_r",
            MultiblockType::CornerUL => "corner_ul",
            MultiblockType::CornerUR => "corner_ur",
            MultiblockType::CornerDL => "corner_dl",
            MultiblockType::CornerDR => "corner_dr",
        }
    }

    /// Computes border frame variant from whether each screen-space edge is an outer border.
    /// Matches upstream `MultiblockType` edge codes (`L`, `R`, `U`, `D`).
    pub const fn from_outer_borders(left: bool, right: bool, up: bool, down: bool) -> Self {
        match (left, right, up, down) {
            (true, true, true, true) => MultiblockType::Normal,
            (false, false, false, false) => MultiblockType::Middle,
            (true, true, false, false) => MultiblockType::Vertical,
            (false, false, true, true) => MultiblockType::Horizontal,
            (false, false, true, false) => MultiblockType::SideU,
            (false, false, false, true) => MultiblockType::SideD,
            (true, false, false, false) => MultiblockType::SideL,
            (false, true, false, false) => MultiblockType::SideR,
            (true, true, true, false) => MultiblockType::CornerU,
            (true, true, false, true) => MultiblockType::CornerD,
            (true, false, true, true) => MultiblockType::CornerL,
            (false, true, true, true) => MultiblockType::CornerR,
            (true, false, true, false) => MultiblockType::CornerUL,
            (false, true, true, false) => MultiblockType::CornerUR,
            (true, false, false, true) => MultiblockType::CornerDL,
            (false, true, false, true) => MultiblockType::CornerDR,
        }
    }
}

/// Computes `(right_dir, up_dir)` in world space for a monitor screen facing `facing` with bottom edge `bottom`.
pub const fn monitor_screen_axes(facing: Direction, bottom: Direction) -> (Direction, Direction) {
    let up = bottom.opposite();
    let right = match facing {
        Direction::North => Direction::West,
        Direction::South => Direction::East,
        Direction::East => Direction::North,
        Direction::West => Direction::South,
        Direction::Up => match up {
            Direction::North => Direction::East,
            Direction::South => Direction::West,
            Direction::East => Direction::South,
            Direction::West => Direction::North,
            _ => Direction::East,
        },
        Direction::Down => match up {
            Direction::North => Direction::West,
            Direction::South => Direction::East,
            Direction::East => Direction::North,
            Direction::West => Direction::South,
            _ => Direction::East,
        },
    };
    (right, up)
}

/// Computes the `MultiblockType` for cell `(col, row)` in a `width x height` monitor rectangle.
/// `(col=0, row=0)` is the bottom-left corner (controller).
pub const fn compute_multiblock_type(col: i32, row: i32, width: i32, height: i32) -> MultiblockType {
    MultiblockType::from_outer_borders(
        col == 0,
        col == width - 1,
        row == height - 1,
        row == 0,
    )
}

/// Validated rectangular monitor multiblock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorRect {
    pub controller: [i32; 3],
    pub width: i32,
    pub height: i32,
    pub cells: Vec<([i32; 3], MultiblockType, bool)>,
}

/// Scans outward from `origin` along `monitor_screen_axes(facing, bottom)` to find the largest
/// complete rectangular monitor grid within `(max_width, max_height)`.
pub fn find_monitor_rectangle<F>(
    origin: [i32; 3],
    facing: Direction,
    bottom: Direction,
    cfg: EnergyMeterConfig,
    is_monitor: F,
) -> MonitorRect
where
    F: Fn([i32; 3]) -> bool,
{
    let cfg = cfg.clamped();
    let (right, up) = monitor_screen_axes(facing, bottom);
    let left = right.opposite();
    let down = up.opposite();

    let mut left_ext = 0;
    while left_ext + 1 < cfg.max_width && is_monitor(left.step(origin, left_ext + 1)) {
        left_ext += 1;
    }
    let mut right_ext = 0;
    while left_ext + right_ext + 1 < cfg.max_width
        && is_monitor(right.step(origin, right_ext + 1))
    {
        right_ext += 1;
    }
    let width = left_ext + right_ext + 1;
    let base_left = left.step(origin, left_ext);

    let row_complete = |row_start: [i32; 3]| -> bool {
        (0..width).all(|col| is_monitor(right.step(row_start, col)))
    };

    let mut down_ext = 0;
    while down_ext + 1 < cfg.max_height && row_complete(down.step(base_left, down_ext + 1)) {
        down_ext += 1;
    }
    let mut up_ext = 0;
    while down_ext + up_ext + 1 < cfg.max_height && row_complete(up.step(base_left, up_ext + 1)) {
        up_ext += 1;
    }
    let height = down_ext + up_ext + 1;
    let controller = down.step(base_left, down_ext);

    let mut cells = Vec::with_capacity((width * height) as usize);
    for row in 0..height {
        let row_start = up.step(controller, row);
        for col in 0..width {
            let pos = right.step(row_start, col);
            let mtype = compute_multiblock_type(col, row, width, height);
            let is_ctrl = col == 0 && row == 0;
            cells.push((pos, mtype, is_ctrl));
        }
    }
    MonitorRect { controller, width, height, cells }
}

/// Parsed `/energymeter` command variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeterCommand {
    Status { pos: [i32; 3] },
    Set { pos: [i32; 3], key: String, value: String },
    Io { pos: [i32; 3], dir: Direction, setting: IoSetting, priority: u8 },
    Inject { pos: [i32; 3], amount: i32 },
    Reset { pos: [i32; 3] },
    Calc { expr: String },
    Format { value: String },
    Monitor { pos: [i32; 3] },
}

fn parse_pos(parts: &[&str], idx: usize) -> Option<[i32; 3]> {
    Some([
        parts.get(idx)?.parse().ok()?,
        parts.get(idx + 1)?.parse().ok()?,
        parts.get(idx + 2)?.parse().ok()?,
    ])
}

/// Parses a command line starting with `energymeter` or `/energymeter`.
pub fn parse_command(raw: &str) -> Option<MeterCommand> {
    let trimmed = raw.trim().trim_start_matches('/');
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.first().copied()? != MOD_ID {
        return None;
    }
    match parts.get(1).copied()? {
        "status" => Some(MeterCommand::Status { pos: parse_pos(&parts, 2)? }),
        "reset" => Some(MeterCommand::Reset { pos: parse_pos(&parts, 2)? }),
        "monitor" => Some(MeterCommand::Monitor { pos: parse_pos(&parts, 2)? }),
        "inject" => {
            let pos = parse_pos(&parts, 2)?;
            let amount = parts.get(5)?.parse().ok()?;
            Some(MeterCommand::Inject { pos, amount })
        }
        "set" => {
            let pos = parse_pos(&parts, 2)?;
            let key = parts.get(5)?.to_ascii_lowercase();
            let value = parts.get(6..)?.join(" ");
            if value.is_empty() {
                return None;
            }
            Some(MeterCommand::Set { pos, key, value })
        }
        "io" => {
            let pos = parse_pos(&parts, 2)?;
            let dir = Direction::parse(parts.get(5)?)?;
            let setting = IoSetting::parse(parts.get(6)?)?;
            let priority = parts
                .get(7)
                .and_then(|p| p.parse::<u8>().ok())
                .unwrap_or(MIN_PRIORITY)
                .clamp(MIN_PRIORITY, MAX_PRIORITY);
            Some(MeterCommand::Io { pos, dir, setting, priority })
        }
        "calc" => {
            let expr = parts.get(2..)?.join(" ");
            (!expr.is_empty()).then_some(MeterCommand::Calc { expr })
        }
        "format" => {
            let value = parts.get(2)?.to_string();
            Some(MeterCommand::Format { value })
        }
        _ => None,
    }
}
