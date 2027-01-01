//! Pure domain rules for Wireless Chargers (`wirelesschargers`).
//!
//! Zero Horizon types — unit-tested directly in `tests/logic/`.
//! Mechanics, defaults, bounds, and state transitions match Wireless Chargers 1.0.9a (MC 1.21).

/// Mod identifier used in Horizon namespaces and registry keys.
pub const MOD_ID: &str = "wirelesschargers";

/// Number of relative block offsets scanned per server tick by block chargers.
pub const SEARCH_BLOCKS_PER_TICK: usize = 5;

/// Multiplier applied to a charger's transfer rate to compute its max energy receive per call.
pub const MAX_RECEIVE_MULTIPLIER: i32 = 100;

/// Config validation bounds (matching upstream `WirelessChargersConfig`).
pub const MIN_CAPACITY: i32 = 1_000;
pub const MAX_CAPACITY: i32 = 10_000_000;
pub const MIN_TRANSFER_RATE: i32 = 10;
pub const MAX_TRANSFER_RATE: i32 = 10_000;
pub const MIN_BLOCK_RANGE: i32 = 1;
pub const MAX_BLOCK_RANGE: i32 = 5;
pub const MIN_PLAYER_RANGE: i32 = 1;
pub const MAX_PLAYER_RANGE: i32 = 10;

/// Client ring rotation acceleration/deceleration step per tick.
pub const ROTATION_SPEED_STEP: f32 = 0.02;

/// NBT field names matching upstream `ChargerBlockEntity`.
pub mod nbt {
    pub const ENERGY: &str = "energy";
    pub const HIGHLIGHT_AREA: &str = "highlightArea";
    pub const REDSTONE_MODE: &str = "redstoneMode";
    pub const IS_REDSTONE_POWERED: &str = "isRedstonePowered";
    pub const SEARCH_X: &str = "blockSearchX";
    pub const SEARCH_Y: &str = "blockSearchY";
    pub const SEARCH_Z: &str = "blockSearchZ";
    pub const CHARGEABLE_BLOCKS: &str = "chargeableBlocks";
}

/// The four charger variants provided by Wireless Chargers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChargerKind {
    BasicBlock,
    AdvancedBlock,
    BasicPlayer,
    AdvancedPlayer,
}

/// All four charger kinds in upstream registration order.
pub const ALL_CHARGERS: [ChargerKind; 4] = [
    ChargerKind::BasicBlock,
    ChargerKind::AdvancedBlock,
    ChargerKind::BasicPlayer,
    ChargerKind::AdvancedPlayer,
];

impl ChargerKind {
    /// Registry path without namespace (e.g. `"basic_wireless_block_charger"`).
    pub const fn path(self) -> &'static str {
        match self {
            Self::BasicBlock => "basic_wireless_block_charger",
            Self::AdvancedBlock => "advanced_wireless_block_charger",
            Self::BasicPlayer => "basic_wireless_player_charger",
            Self::AdvancedPlayer => "advanced_wireless_player_charger",
        }
    }

    /// Full namespaced registry identifier (e.g. `"wirelesschargers:basic_wireless_block_charger"`).
    pub const fn id(self) -> &'static str {
        match self {
            Self::BasicBlock => "wirelesschargers:basic_wireless_block_charger",
            Self::AdvancedBlock => "wirelesschargers:advanced_wireless_block_charger",
            Self::BasicPlayer => "wirelesschargers:basic_wireless_player_charger",
            Self::AdvancedPlayer => "wirelesschargers:advanced_wireless_player_charger",
        }
    }

    /// Human-readable English display name.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::BasicBlock => "Basic Wireless Block Charger",
            Self::AdvancedBlock => "Advanced Wireless Block Charger",
            Self::BasicPlayer => "Basic Wireless Player Charger",
            Self::AdvancedPlayer => "Advanced Wireless Player Charger",
        }
    }

    /// Lookup a charger kind by full namespaced ID or bare path.
    pub fn from_id(id: &str) -> Option<Self> {
        ALL_CHARGERS
            .into_iter()
            .find(|k| k.id() == id || k.path() == id)
    }

    /// Whether this charger scans and wirelessly charges nearby energy-receiving blocks.
    pub const fn can_charge_blocks(self) -> bool {
        matches!(self, Self::BasicBlock | Self::AdvancedBlock)
    }

    /// Whether this charger wirelessly charges items carried by nearby players.
    pub const fn can_charge_players(self) -> bool {
        matches!(self, Self::BasicPlayer | Self::AdvancedPlayer)
    }

    /// Default operating radius in blocks (`range = 2` means a `5x5x5` cube).
    pub const fn default_range(self) -> i32 {
        match self {
            Self::BasicBlock => 2,
            Self::AdvancedBlock => 3,
            Self::BasicPlayer => 4,
            Self::AdvancedPlayer => 6,
        }
    }

    /// Minimum valid configured range.
    pub const fn min_range(self) -> i32 {
        if self.can_charge_blocks() {
            MIN_BLOCK_RANGE
        } else {
            MIN_PLAYER_RANGE
        }
    }

    /// Maximum valid configured range.
    pub const fn max_range(self) -> i32 {
        if self.can_charge_blocks() {
            MAX_BLOCK_RANGE
        } else {
            MAX_PLAYER_RANGE
        }
    }

    /// Default internal energy capacity in FE.
    pub const fn default_capacity(self) -> i32 {
        match self {
            Self::BasicBlock | Self::BasicPlayer => 25_000,
            Self::AdvancedBlock | Self::AdvancedPlayer => 100_000,
        }
    }

    /// Default wireless transfer rate in FE/tick per target.
    pub const fn default_transfer_rate(self) -> i32 {
        match self {
            Self::BasicBlock | Self::BasicPlayer => 50,
            Self::AdvancedBlock | Self::AdvancedPlayer => 200,
        }
    }

    /// Default config bundle for this charger kind.
    pub const fn default_config(self) -> ChargerConfig {
        ChargerConfig {
            range: self.default_range(),
            capacity: self.default_capacity(),
            transfer_rate: self.default_transfer_rate(),
        }
    }

    /// Cube side length (`2 * range + 1`) for the default range.
    pub const fn default_area_size(self) -> i32 {
        self.default_range() * 2 + 1
    }

    /// Maximum energy accepted in a single external receive call (`transfer_rate * 100`).
    pub const fn max_receive(self) -> i32 {
        self.default_transfer_rate() * MAX_RECEIVE_MULTIPLIER
    }

    /// Total number of blocks in the scan volume (`(2 * range + 1)^3`), including origin.
    pub const fn scan_volume(self) -> usize {
        let side = self.default_area_size() as usize;
        side * side * side
    }
}

/// Per-charger configuration values validated against upstream bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChargerConfig {
    pub range: i32,
    pub capacity: i32,
    pub transfer_rate: i32,
}

impl ChargerConfig {
    /// Clamp all values into upstream's valid config bounds for `kind`.
    pub fn clamped(self, kind: ChargerKind) -> Self {
        Self {
            range: self.range.clamp(kind.min_range(), kind.max_range()),
            capacity: self.capacity.clamp(MIN_CAPACITY, MAX_CAPACITY),
            transfer_rate: self.transfer_rate.clamp(MIN_TRANSFER_RATE, MAX_TRANSFER_RATE),
        }
    }

    /// Area edge length (`2 * range + 1`).
    pub const fn area_size(self) -> i32 {
        self.range * 2 + 1
    }

    /// Maximum FE accepted per `receive_energy` call (`transfer_rate * 100`).
    pub const fn max_receive(self) -> i32 {
        self.transfer_rate.saturating_mul(MAX_RECEIVE_MULTIPLIER)
    }
}

/// Redstone operating mode (`ChargerBlockEntity.RedstoneMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RedstoneMode {
    /// Operates only when receiving a redstone signal (index 0).
    High = 0,
    /// Operates only when NOT receiving a redstone signal (index 1).
    Low = 1,
    /// Ignores redstone signal; always operates (index 2, default).
    #[default]
    Disabled = 2,
}

impl RedstoneMode {
    /// Convert saved integer index into a `RedstoneMode` (unknown indices default to `Disabled`).
    pub const fn from_index(index: i32) -> Self {
        match index {
            0 => Self::High,
            1 => Self::Low,
            _ => Self::Disabled,
        }
    }

    /// Numeric index stored in NBT (`redstoneMode`).
    pub const fn index(self) -> i32 {
        self as i32
    }

    /// Cycle `High -> Low -> Disabled -> High`.
    pub const fn cycle(self) -> Self {
        Self::from_index((self.index() + 1) % 3)
    }

    /// Whether the charger may transfer energy given its current redstone power state.
    pub const fn can_operate(self, is_powered: bool) -> bool {
        match self {
            Self::Disabled => true,
            Self::High => is_powered,
            Self::Low => !is_powered,
        }
    }

    /// Lowercase machine name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Low => "low",
            Self::Disabled => "disabled",
        }
    }

    /// Human-readable label.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::High => "High (On with Signal)",
            Self::Low => "Low (On without Signal)",
            Self::Disabled => "Disabled (Always On)",
        }
    }
}

/// Incremental 3D scan cursor stepping through `[-range, range]^3` in `x -> z -> y` order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchCursor {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl SearchCursor {
    /// Return the current relative offset and advance the cursor by one step.
    ///
    /// If the cursor was out of bounds (e.g. after a range reduction or fresh initialization),
    /// it wraps naturally into `[-range, range]`.
    pub fn step(&mut self, range: i32) -> [i32; 3] {
        let r = range.max(1);
        let cur = [self.x.clamp(-r, r), self.y.clamp(-r, r), self.z.clamp(-r, r)];
        self.x = cur[0] + 1;
        self.y = cur[1];
        self.z = cur[2];
        if self.x > r {
            self.x = -r;
            self.z += 1;
            if self.z > r {
                self.z = -r;
                self.y += 1;
                if self.y > r {
                    self.y = -r;
                }
            }
        }
        cur
    }

    /// Collect up to `count` relative offsets for this tick (skipping `[0, 0, 0]`).
    pub fn next_non_origin_offsets(&mut self, range: i32, count: usize) -> Vec<[i32; 3]> {
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let off = self.step(range);
            if off != [0, 0, 0] {
                out.push(off);
            }
        }
        out
    }
}

/// Cached chargeable block entry stored in a block charger's NBT (`chargeableBlocks`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CachedTarget {
    /// Relative offset from the charger's world position.
    pub offset: [i32; 3],
    /// Direction index (`0..=5`) or `-1` for unsided (`None`).
    pub direction: i8,
}

impl CachedTarget {
    /// Encode a slice of cached targets into upstream's flat `[dx, dy, dz, dir, ...]` int array.
    pub fn encode_all(targets: &[Self]) -> Vec<i32> {
        let mut out = Vec::with_capacity(targets.len() * 4);
        for t in targets {
            out.push(t.offset[0]);
            out.push(t.offset[1]);
            out.push(t.offset[2]);
            out.push(i32::from(t.direction));
        }
        out
    }

    /// Decode upstream's flat `[dx, dy, dz, dir, ...]` int array, ignoring any trailing partial tuple.
    pub fn decode_all(raw: &[i32]) -> Vec<Self> {
        raw.chunks_exact(4)
            .filter_map(|c| {
                let offset = [c[0], c[1], c[2]];
                if offset == [0, 0, 0] {
                    return None;
                }
                let direction = if (0..=5).contains(&c[3]) {
                    c[3] as i8
                } else {
                    -1
                };
                Some(Self { offset, direction })
            })
            .collect()
    }
}

/// Pure simulation state for one Wireless Charger block entity.
#[derive(Clone, Debug, PartialEq)]
pub struct ChargerState {
    pub kind: ChargerKind,
    pub config: ChargerConfig,
    pub energy: i32,
    pub highlight_area: bool,
    pub redstone_mode: RedstoneMode,
    pub is_redstone_powered: bool,
    pub cursor: SearchCursor,
    pub chargeable_blocks: Vec<CachedTarget>,
    pub rendering_tick_count: i32,
    pub rendering_rotation_speed: f32,
    pub rendering_rotation: f32,
}

impl ChargerState {
    /// Construct a fresh charger with default upstream config and zero stored energy.
    pub fn new(kind: ChargerKind) -> Self {
        Self::with_config(kind, kind.default_config())
    }

    /// Construct a charger with a validated config.
    pub fn with_config(kind: ChargerKind, config: ChargerConfig) -> Self {
        Self {
            kind,
            config: config.clamped(kind),
            energy: 0,
            highlight_area: false,
            redstone_mode: RedstoneMode::Disabled,
            is_redstone_powered: false,
            cursor: SearchCursor::default(),
            chargeable_blocks: Vec::new(),
            rendering_tick_count: 0,
            rendering_rotation_speed: 0.0,
            rendering_rotation: 0.0,
        }
    }

    /// Normalized stored energy fraction in `0.0..=1.0`.
    pub fn energy_fill_percentage(&self) -> f32 {
        if self.config.capacity <= 0 {
            return 0.0;
        }
        (self.energy as f32 / self.config.capacity as f32).clamp(0.0, 1.0)
    }

    /// Whether the charger is allowed to output energy right now.
    pub fn can_operate(&self) -> bool {
        self.redstone_mode.can_operate(self.is_redstone_powered)
    }

    /// Insert energy respecting capacity and `transfer_rate * 100` per-call limit.
    /// Matches `ChargerBlockEntity.receiveEnergy(maxReceive, simulate)`.
    pub fn receive_energy(&mut self, max_receive: i32, simulate: bool) -> i32 {
        if max_receive <= 0 {
            return 0;
        }
        let room = (self.config.capacity - self.energy).max(0);
        let accepted = max_receive.min(room).min(self.config.max_receive());
        if !simulate && accepted > 0 {
            self.energy += accepted;
        }
        accepted
    }

    /// Consume up to `amount` stored energy internally when transferring wirelessly.
    pub fn consume_energy(&mut self, amount: i32) -> i32 {
        if amount <= 0 {
            return 0;
        }
        let taken = amount.min(self.energy).max(0);
        self.energy -= taken;
        taken
    }

    /// Energy offered per block per tick (`min(energy, transfer_rate)` when operating).
    pub fn block_charge_offer(&self) -> i32 {
        if !self.kind.can_charge_blocks() || self.energy <= 0 || !self.can_operate() {
            return 0;
        }
        self.energy.min(self.config.transfer_rate)
    }

    /// Total energy budget per player per tick (`min(energy, transfer_rate)` when operating).
    pub fn player_charge_budget(&self) -> i32 {
        if !self.kind.can_charge_players() || self.energy <= 0 || !self.can_operate() {
            return 0;
        }
        self.energy.min(self.config.transfer_rate)
    }

    /// Cycle redstone mode (`High -> Low -> Disabled -> High`).
    pub fn cycle_redstone_mode(&mut self) -> RedstoneMode {
        self.redstone_mode = self.redstone_mode.cycle();
        self.redstone_mode
    }

    /// Toggle highlight area rendering flag.
    pub fn toggle_highlight_area(&mut self) -> bool {
        self.highlight_area = !self.highlight_area;
        self.highlight_area
    }

    /// Upsert a cached chargeable block entry (ignoring self-offset).
    pub fn record_chargeable(&mut self, offset: [i32; 3], direction: i8) {
        if offset == [0, 0, 0] {
            return;
        }
        if let Some(existing) = self.chargeable_blocks.iter_mut().find(|t| t.offset == offset) {
            existing.direction = direction;
        } else {
            self.chargeable_blocks.push(CachedTarget { offset, direction });
        }
    }

    /// Remove a cached chargeable block entry by relative offset.
    pub fn remove_chargeable(&mut self, offset: [i32; 3]) {
        self.chargeable_blocks.retain(|t| t.offset != offset);
    }

    /// Whether a world position lies inside `AABB(origin).inflate(range)`.
    pub fn is_within_range(&self, origin: [i32; 3], pos: [f64; 3]) -> bool {
        let r = f64::from(self.config.range);
        let min_x = f64::from(origin[0]) - r;
        let max_x = f64::from(origin[0] + 1) + r;
        let min_y = f64::from(origin[1]) - r;
        let max_y = f64::from(origin[1] + 1) + r;
        let min_z = f64::from(origin[2]) - r;
        let max_z = f64::from(origin[2] + 1) + r;
        pos[0] >= min_x
            && pos[0] <= max_x
            && pos[1] >= min_y
            && pos[1] <= max_y
            && pos[2] >= min_z
            && pos[2] <= max_z
    }

    /// Advance client ring animation state by one tick (matches upstream `update()` client branch).
    pub fn client_tick(&mut self) {
        self.rendering_tick_count = self.rendering_tick_count.wrapping_add(1);
        if !self.can_operate() {
            self.rendering_rotation_speed =
                (self.rendering_rotation_speed - ROTATION_SPEED_STEP).max(0.0);
        } else {
            self.rendering_rotation_speed = (self.rendering_rotation_speed + ROTATION_SPEED_STEP)
                .min(self.energy_fill_percentage());
        }
        self.rendering_rotation += self.rendering_rotation_speed;
    }

    /// Probability of emitting a redstone dust particle when energy was transferred this tick.
    pub fn particle_chance(&self) -> f32 {
        self.energy_fill_percentage()
    }

    /// Whether broken-block item data should retain `energy` and `redstoneMode`.
    /// Matches `ChargerBlockEntity.writeItemStackData()`.
    pub fn should_persist_item_data(&self) -> bool {
        self.energy > 0 || self.redstone_mode != RedstoneMode::Disabled
    }

    /// Comparator signal strength (0 when empty, else `1 + floor(14 * amount / capacity)`).
    pub fn comparator_signal(&self) -> u8 {
        if self.energy <= 0 || self.config.capacity <= 0 {
            return 0;
        }
        let clamped = self.energy.min(self.config.capacity) as u64;
        let cap = self.config.capacity as u64;
        (1 + (14 * clamped) / cap) as u8
    }
}

/// Compute redstone dust spawn coordinates given block origin and three `[0.0, 1.0)` samples.
pub fn particle_position(origin: [i32; 3], r: [f32; 3]) -> [f64; 3] {
    [
        f64::from(origin[0]) + 0.5 + f64::from(r[0]) * 0.8 - 0.4,
        f64::from(origin[1]) + 0.7 + f64::from(r[1]) * 0.8 - 0.4,
        f64::from(origin[2]) + 0.5 + f64::from(r[2]) * 0.8 - 0.4,
    ]
}

/// Format an integer FE amount with thousands separators (e.g. `25000 -> "25,000 FE"`).
pub fn format_energy(amount: i32) -> String {
    let neg = amount < 0;
    let digits = amount.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 4);
    if neg {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out.push_str(" FE");
    out
}

/// Validate a Horizon identifier (namespace or path characters).
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}
