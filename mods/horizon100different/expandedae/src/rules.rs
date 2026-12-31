//! Pure domain rules, math, catalogs, and state machines for Expanded AE (`expandedae`).
//!
//! Zero Horizon types — independently unit-tested in `tests/logic/`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "expandedae";

/// Base transfer budget per tick for the ME Expanded IO Port (matching `ExpIOPortBlockEntity`).
pub const IO_PORT_BASE_BYTES_PER_TICK: u128 = 4_194_303;

/// Number of input and output cell slots in the ME Expanded IO Port.
pub const IO_PORT_CELL_SLOTS: usize = 6;

/// Maximum upgrade slots in the ME Expanded IO Port.
pub const IO_PORT_MAX_UPGRADE_SLOTS: usize = 5;

/// Number of pattern slots in the ME Expanded Pattern Provider (2x vanilla AE2's 36).
pub const EXP_PATTERN_PROVIDER_SLOTS: usize = 72;

/// Number of storage cell slots in the ME Colorable Drive.
pub const COLORABLE_DRIVE_SLOTS: usize = 10;

/// Maximum upgrade slots in a Pattern Provider (for the Auto Complete Card).
pub const PATTERN_PROVIDER_UPGRADE_SLOTS: usize = 1;

/// Maximum stack size for AE2 blank patterns during auto-refill.
pub const BLANK_PATTERN_STACK_SIZE: u32 = 64;

/// Default maximum ME controller bounding-box axis length (`ExpConfig.maxControllerSize`).
pub const DEFAULT_MAX_CONTROLLER_SIZE: i32 = 7;

/// Upper bound used by `ExpEncodingTerminalMenu.isValid` when multiplying pattern stacks.
pub const MAX_PATTERN_STACK_AMOUNT: i64 = i32::MAX as i64;

/// SI / extended unit suffixes matching `NumberUtil.UNITS`.
pub const NUMBER_UNITS: [&str; 11] = ["", "K", "M", "G", "T", "P", "E", "Y", "Z", "R", "Q"];

/// Check whether an identifier string is valid lowercase resource-location style.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Exact taxicab (Manhattan) distance matching `Maths.getTaxicabDistance`.
pub fn taxicab_distance(a: [i32; 3], b: [i32; 3]) -> i64 {
    (a[0] as i64 - b[0] as i64).abs()
        + (a[1] as i64 - b[1] as i64).abs()
        + (a[2] as i64 - b[2] as i64).abs()
}

/// Clamp helper matching `Maths.clamp`.
pub fn clamp_i32(value: i32, min: i32, max: i32) -> i32 {
    value.max(min).min(max)
}

/// Clamp helper for `f64` matching `Maths.clamp`.
pub fn clamp_f64(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

/// Format large quantities compactly using `NumberUtil.UNITS` (`#.##` precision).
pub fn format_compact_number(value: u128) -> String {
    if value < 1_000 {
        return value.to_string();
    }
    let mut scaled = value as f64;
    let mut unit_idx = 0usize;
    while scaled >= 1_000.0 && unit_idx + 1 < NUMBER_UNITS.len() {
        scaled /= 1_000.0;
        unit_idx += 1;
    }
    if value >= 1_000_000_000_000_000_000_000_000_000_000_000u128 || scaled >= 1_000.0 {
        // Beyond Q (10^30), emit scientific notation like NumberUtil fallback.
        return format!("{:.2e}", value as f64);
    }
    let formatted = format!("{scaled:.2}");
    let trimmed = formatted
        .trim_end_matches('0')
        .trim_end_matches('.');
    format!("{trimmed}{}", NUMBER_UNITS[unit_idx])
}

/// All 21 crafting unit / co-processing unit tiers defined in `ExpTiers.java`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ExpTier {
    Unit,
    Tier2,
    Tier4,
    Tier8,
    Tier16,
    Tier32,
    Tier64,
    Tier128,
    Tier256,
    Tier512,
    Tier1K,
    Tier2K,
    Tier4K,
    Tier8K,
    Tier16K,
    Tier32K,
    Tier64K,
    Tier128K,
    Tier256K,
    Tier512K,
    Tier1M,
}

impl ExpTier {
    /// Complete ordered list of all 21 tiers.
    pub const ALL: [ExpTier; 21] = [
        Self::Unit,
        Self::Tier2,
        Self::Tier4,
        Self::Tier8,
        Self::Tier16,
        Self::Tier32,
        Self::Tier64,
        Self::Tier128,
        Self::Tier256,
        Self::Tier512,
        Self::Tier1K,
        Self::Tier2K,
        Self::Tier4K,
        Self::Tier8K,
        Self::Tier16K,
        Self::Tier32K,
        Self::Tier64K,
        Self::Tier128K,
        Self::Tier256K,
        Self::Tier512K,
        Self::Tier1M,
    ];

    /// Accelerator threads provided by this crafting unit (`ExpTiers.getAcceleratorThreads`).
    pub const fn threads(self) -> u32 {
        match self {
            Self::Unit => 0,
            Self::Tier2 => 2,
            Self::Tier4 => 4,
            Self::Tier8 => 8,
            Self::Tier16 => 16,
            Self::Tier32 => 32,
            Self::Tier64 => 64,
            Self::Tier128 => 128,
            Self::Tier256 => 256,
            Self::Tier512 => 512,
            Self::Tier1K => 1_024,
            Self::Tier2K => 2_048,
            Self::Tier4K => 4_096,
            Self::Tier8K => 8_192,
            Self::Tier16K => 16_384,
            Self::Tier32K => 32_768,
            Self::Tier64K => 65_536,
            Self::Tier128K => 131_072,
            Self::Tier256K => 262_144,
            Self::Tier512K => 524_288,
            Self::Tier1M => 1_048_576,
        }
    }

    /// Storage bytes (Expanded AE accelerators provide 0 storage bytes).
    pub const fn storage_bytes(self) -> u64 {
        0
    }

    /// Whether this tier is a co-processing CPU unit (false for the base `Unit`).
    pub const fn is_cpu(self) -> bool {
        !matches!(self, Self::Unit)
    }

    /// Block path without namespace.
    pub const fn block_path(self) -> &'static str {
        match self {
            Self::Unit => "exp_crafting_unit",
            Self::Tier2 => "exp_crafting_accelerator_2",
            Self::Tier4 => "exp_crafting_accelerator_4",
            Self::Tier8 => "exp_crafting_accelerator_8",
            Self::Tier16 => "exp_crafting_accelerator_16",
            Self::Tier32 => "exp_crafting_accelerator_32",
            Self::Tier64 => "exp_crafting_accelerator_64",
            Self::Tier128 => "exp_crafting_accelerator_128",
            Self::Tier256 => "exp_crafting_accelerator_256",
            Self::Tier512 => "exp_crafting_accelerator_512",
            Self::Tier1K => "exp_crafting_accelerator_1k",
            Self::Tier2K => "exp_crafting_accelerator_2k",
            Self::Tier4K => "exp_crafting_accelerator_4k",
            Self::Tier8K => "exp_crafting_accelerator_8k",
            Self::Tier16K => "exp_crafting_accelerator_16k",
            Self::Tier32K => "exp_crafting_accelerator_32k",
            Self::Tier64K => "exp_crafting_accelerator_64k",
            Self::Tier128K => "exp_crafting_accelerator_128k",
            Self::Tier256K => "exp_crafting_accelerator_256k",
            Self::Tier512K => "exp_crafting_accelerator_512k",
            Self::Tier1M => "exp_crafting_accelerator_1m",
        }
    }

    /// Full namespaced block ID.
    pub const fn block_id(self) -> &'static str {
        match self {
            Self::Unit => "expandedae:exp_crafting_unit",
            Self::Tier2 => "expandedae:exp_crafting_accelerator_2",
            Self::Tier4 => "expandedae:exp_crafting_accelerator_4",
            Self::Tier8 => "expandedae:exp_crafting_accelerator_8",
            Self::Tier16 => "expandedae:exp_crafting_accelerator_16",
            Self::Tier32 => "expandedae:exp_crafting_accelerator_32",
            Self::Tier64 => "expandedae:exp_crafting_accelerator_64",
            Self::Tier128 => "expandedae:exp_crafting_accelerator_128",
            Self::Tier256 => "expandedae:exp_crafting_accelerator_256",
            Self::Tier512 => "expandedae:exp_crafting_accelerator_512",
            Self::Tier1K => "expandedae:exp_crafting_accelerator_1k",
            Self::Tier2K => "expandedae:exp_crafting_accelerator_2k",
            Self::Tier4K => "expandedae:exp_crafting_accelerator_4k",
            Self::Tier8K => "expandedae:exp_crafting_accelerator_8k",
            Self::Tier16K => "expandedae:exp_crafting_accelerator_16k",
            Self::Tier32K => "expandedae:exp_crafting_accelerator_32k",
            Self::Tier64K => "expandedae:exp_crafting_accelerator_64k",
            Self::Tier128K => "expandedae:exp_crafting_accelerator_128k",
            Self::Tier256K => "expandedae:exp_crafting_accelerator_256k",
            Self::Tier512K => "expandedae:exp_crafting_accelerator_512k",
            Self::Tier1M => "expandedae:exp_crafting_accelerator_1m",
        }
    }

    /// Short tier suffix (`2`, `4`, ..., `1k`, ..., `1m`).
    pub const fn affix(self) -> &'static str {
        match self {
            Self::Unit => "exp_crafting_unit",
            Self::Tier2 => "2",
            Self::Tier4 => "4",
            Self::Tier8 => "8",
            Self::Tier16 => "16",
            Self::Tier32 => "32",
            Self::Tier64 => "64",
            Self::Tier128 => "128",
            Self::Tier256 => "256",
            Self::Tier512 => "512",
            Self::Tier1K => "1k",
            Self::Tier2K => "2k",
            Self::Tier4K => "4k",
            Self::Tier8K => "8k",
            Self::Tier16K => "16k",
            Self::Tier32K => "32k",
            Self::Tier64K => "64k",
            Self::Tier128K => "128k",
            Self::Tier256K => "256k",
            Self::Tier512K => "512k",
            Self::Tier1M => "1m",
        }
    }

    /// Display name matching Expanded AE.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Unit => "Expanded Crafting Unit",
            Self::Tier2 => "2x Crafting Co-Processing Unit",
            Self::Tier4 => "4x Crafting Co-Processing Unit",
            Self::Tier8 => "8x Crafting Co-Processing Unit",
            Self::Tier16 => "16x Crafting Co-Processing Unit",
            Self::Tier32 => "32x Crafting Co-Processing Unit",
            Self::Tier64 => "64x Crafting Co-Processing Unit",
            Self::Tier128 => "128x Crafting Co-Processing Unit",
            Self::Tier256 => "256x Crafting Co-Processing Unit",
            Self::Tier512 => "512x Crafting Co-Processing Unit",
            Self::Tier1K => "1K Crafting Co-Processing Unit",
            Self::Tier2K => "2K Crafting Co-Processing Unit",
            Self::Tier4K => "4K Crafting Co-Processing Unit",
            Self::Tier8K => "8K Crafting Co-Processing Unit",
            Self::Tier16K => "16K Crafting Co-Processing Unit",
            Self::Tier32K => "32K Crafting Co-Processing Unit",
            Self::Tier64K => "64K Crafting Co-Processing Unit",
            Self::Tier128K => "128K Crafting Co-Processing Unit",
            Self::Tier256K => "256K Crafting Co-Processing Unit",
            Self::Tier512K => "512K Crafting Co-Processing Unit",
            Self::Tier1M => "1M Crafting Co-Processing Unit",
        }
    }

    /// Look up a tier by full block id or unnamespaced block path.
    pub fn from_block_id(id: &str) -> Option<Self> {
        let path = id.strip_prefix("expandedae:").unwrap_or(id);
        Self::ALL.into_iter().find(|t| t.block_path() == path)
    }

    /// Previous tier in the doubling crafting progression, if any.
    pub const fn prev_tier(self) -> Option<Self> {
        match self {
            Self::Unit | Self::Tier2 => None,
            Self::Tier4 => Some(Self::Tier2),
            Self::Tier8 => Some(Self::Tier4),
            Self::Tier16 => Some(Self::Tier8),
            Self::Tier32 => Some(Self::Tier16),
            Self::Tier64 => Some(Self::Tier32),
            Self::Tier128 => Some(Self::Tier64),
            Self::Tier256 => Some(Self::Tier128),
            Self::Tier512 => Some(Self::Tier256),
            Self::Tier1K => Some(Self::Tier512),
            Self::Tier2K => Some(Self::Tier1K),
            Self::Tier4K => Some(Self::Tier2K),
            Self::Tier8K => Some(Self::Tier4K),
            Self::Tier16K => Some(Self::Tier8K),
            Self::Tier32K => Some(Self::Tier16K),
            Self::Tier64K => Some(Self::Tier32K),
            Self::Tier128K => Some(Self::Tier64K),
            Self::Tier256K => Some(Self::Tier128K),
            Self::Tier512K => Some(Self::Tier256K),
            Self::Tier1M => Some(Self::Tier512K),
        }
    }
}

/// Complete catalog of all 24 blocks registered by `ExpBlocks`.
pub const ALL_BLOCKS: [&str; 24] = [
    "expandedae:exp_pattern_provider",
    "expandedae:exp_io_port",
    "expandedae:colorable_drive",
    "expandedae:exp_crafting_unit",
    "expandedae:exp_crafting_accelerator_2",
    "expandedae:exp_crafting_accelerator_4",
    "expandedae:exp_crafting_accelerator_8",
    "expandedae:exp_crafting_accelerator_16",
    "expandedae:exp_crafting_accelerator_32",
    "expandedae:exp_crafting_accelerator_64",
    "expandedae:exp_crafting_accelerator_128",
    "expandedae:exp_crafting_accelerator_256",
    "expandedae:exp_crafting_accelerator_512",
    "expandedae:exp_crafting_accelerator_1k",
    "expandedae:exp_crafting_accelerator_2k",
    "expandedae:exp_crafting_accelerator_4k",
    "expandedae:exp_crafting_accelerator_8k",
    "expandedae:exp_crafting_accelerator_16k",
    "expandedae:exp_crafting_accelerator_32k",
    "expandedae:exp_crafting_accelerator_64k",
    "expandedae:exp_crafting_accelerator_128k",
    "expandedae:exp_crafting_accelerator_256k",
    "expandedae:exp_crafting_accelerator_512k",
    "expandedae:exp_crafting_accelerator_1m",
];

/// Complete catalog of all 7 standalone items registered by `ExpItems`.
pub const ALL_ITEMS: [&str; 7] = [
    "expandedae:exp_pattern_provider_part",
    "expandedae:exp_encoding_terminal",
    "expandedae:exp_pattern_provider_upgrade",
    "expandedae:auto_complete_card",
    "expandedae:pattern_refiller_card",
    "expandedae:greater_accel_card",
    "expandedae:wireless_exp_encoding_terminal",
];

/// Blocking mode enum matching `lu.kolja.expandedae.enums.BlockingMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlockingMode {
    #[default]
    Default,
    All,
    Smart,
}

impl BlockingMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::All => "all",
            Self::Smart => "smart",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Default => "Blocks if target contains any pattern input",
            Self::All => "Blocks if target contains anything",
            Self::Smart => "Allows same pattern to be pushed",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Default => Self::All,
            Self::All => Self::Smart,
            Self::Smart => Self::Default,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "default" | "0" => Some(Self::Default),
            "all" | "1" => Some(Self::All),
            "smart" | "2" => Some(Self::Smart),
            _ => None,
        }
    }
}

/// Evaluate whether pushing a pattern to a target inventory should be blocked.
///
/// Exact parity with `MixinPatternProviderLogic.pushPattern` + `PatternProviderTarget`:
/// - `All`: blocks whenever the target contains *any* stack at all.
/// - `Default`: blocks when the target contains *any* stack that is in `pattern_inputs`
///   (`target.containsPatternInput(patternInputs)`).
/// - `Smart`: allows pushing the *same* pattern even if its inputs are still in the target,
///   blocking only if the target contains an item outside `pattern_inputs`
///   (`!target.onlyHasPatternInput(patternInputs)`).
pub fn should_block_push(mode: BlockingMode, target_items: &[&str], pattern_inputs: &[&str]) -> bool {
    if target_items.is_empty() {
        return false;
    }
    match mode {
        BlockingMode::All => true,
        BlockingMode::Default => target_items.iter().any(|item| pattern_inputs.contains(item)),
        BlockingMode::Smart => target_items.iter().any(|item| !pattern_inputs.contains(item)),
    }
}

/// Push direction matching AE2 `PushDirection`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PushDirection {
    #[default]
    All,
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl PushDirection {
    pub const ALL_DIRS: [PushDirection; 7] = [
        Self::All,
        Self::Down,
        Self::Up,
        Self::North,
        Self::South,
        Self::West,
        Self::East,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Down => "down",
            Self::Up => "up",
            Self::North => "north",
            Self::South => "south",
            Self::West => "west",
            Self::East => "east",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::All => Self::Down,
            Self::Down => Self::Up,
            Self::Up => Self::North,
            Self::North => Self::South,
            Self::South => Self::West,
            Self::West => Self::East,
            Self::East => Self::All,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "all" => Some(Self::All),
            "down" => Some(Self::Down),
            "up" => Some(Self::Up),
            "north" => Some(Self::North),
            "south" => Some(Self::South),
            "west" => Some(Self::West),
            "east" => Some(Self::East),
            _ => None,
        }
    }
}

/// Persistent state for a single ME Expanded Pattern Provider (72 pattern slots).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternProviderState {
    pub blocking_mode: BlockingMode,
    pub push_direction: PushDirection,
    pub auto_complete_card: bool,
    pub occupied_slots: u8,
    pub round_robin_index: usize,
    pub pushes_completed: u64,
    pub auto_completions: u64,
}

impl Default for PatternProviderState {
    fn default() -> Self {
        Self {
            blocking_mode: BlockingMode::Default,
            push_direction: PushDirection::All,
            auto_complete_card: false,
            occupied_slots: 0,
            round_robin_index: 0,
            pushes_completed: 0,
            auto_completions: 0,
        }
    }
}

impl PatternProviderState {
    /// Install an Auto Complete Card (max 1 slot). Returns `true` if newly installed.
    pub fn install_auto_complete(&mut self) -> bool {
        if self.auto_complete_card {
            return false;
        }
        self.auto_complete_card = true;
        true
    }

    /// Select the next eligible target index using round-robin starting at `round_robin_index`.
    /// Returns the chosen target index and advances the cursor.
    pub fn select_round_robin_target(&mut self, target_count: usize, allowed: &[bool]) -> Option<usize> {
        if target_count == 0 || allowed.len() < target_count {
            return None;
        }
        for offset in 0..target_count {
            let idx = (self.round_robin_index + offset) % target_count;
            if allowed[idx] {
                self.round_robin_index = (idx + 1) % target_count;
                self.pushes_completed = self.pushes_completed.saturating_add(1);
                if self.auto_complete_card {
                    self.auto_completions = self.auto_completions.saturating_add(1);
                }
                return Some(idx);
            }
        }
        None
    }

    /// Encode to compact deterministic key=value string for NBT persistence.
    pub fn encode(&self) -> String {
        format!(
            "bm={};pd={};ac={};occ={};rr={};pc={};comp={}",
            self.blocking_mode.as_str(),
            self.push_direction.as_str(),
            if self.auto_complete_card { 1 } else { 0 },
            self.occupied_slots.min(EXP_PATTERN_PROVIDER_SLOTS as u8),
            self.round_robin_index,
            self.pushes_completed,
            self.auto_completions,
        )
    }

    /// Decode from a string produced by [`Self::encode`].
    pub fn decode(raw: &str) -> Self {
        let mut s = Self::default();
        for part in raw.split(';') {
            let Some((k, v)) = part.split_once('=') else { continue };
            match k {
                "bm" => {
                    if let Some(bm) = BlockingMode::parse(v) {
                        s.blocking_mode = bm;
                    }
                }
                "pd" => {
                    if let Some(pd) = PushDirection::parse(v) {
                        s.push_direction = pd;
                    }
                }
                "ac" => s.auto_complete_card = v == "1" || v == "true",
                "occ" => {
                    if let Ok(n) = v.parse::<u8>() {
                        s.occupied_slots = n.min(EXP_PATTERN_PROVIDER_SLOTS as u8);
                    }
                }
                "rr" => {
                    if let Ok(n) = v.parse::<usize>() {
                        s.round_robin_index = n;
                    }
                }
                "pc" => {
                    if let Ok(n) = v.parse::<u64>() {
                        s.pushes_completed = n;
                    }
                }
                "comp" => {
                    if let Ok(n) = v.parse::<u64>() {
                        s.auto_completions = n;
                    }
                }
                _ => {}
            }
        }
        s
    }
}

/// Fullness move condition for the ME Expanded IO Port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FullnessMode {
    #[default]
    Empty,
    Half,
    Full,
}

impl FullnessMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Half => "half",
            Self::Full => "full",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Empty => Self::Half,
            Self::Half => Self::Full,
            Self::Full => Self::Empty,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "empty" => Some(Self::Empty),
            "half" => Some(Self::Half),
            "full" => Some(Self::Full),
            _ => None,
        }
    }

    /// Whether a cell with `used` out of `capacity` bytes satisfies the move rule.
    pub const fn matches(self, used: u64, capacity: u64) -> bool {
        match self {
            Self::Empty => used == 0,
            Self::Half => used * 2 >= capacity,
            Self::Full => used >= capacity,
        }
    }
}

/// Exact IO Port transfer rate formula from `ExpIOPortBlockEntity.tickingRequest`:
///
/// ```text
/// rate = 4_194_303
///      * (speed > 0   ? 2^(2*speed - 1)   : 1)
///      * (greater > 0 ? 2^(3*greater - 1) : 1)
/// ```
///
/// Card counts are clamped to `0..=5` (matching `UpgradeInventories.forMachine(..., 5)`).
pub fn io_port_transfer_rate(speed_cards: u8, greater_accel_cards: u8) -> u128 {
    let s = speed_cards.min(IO_PORT_MAX_UPGRADE_SLOTS as u8) as u32;
    let g = greater_accel_cards.min(IO_PORT_MAX_UPGRADE_SLOTS as u8) as u32;
    let speed_mult: u128 = if s > 0 { 1u128 << (2 * s - 1) } else { 1 };
    let greater_mult: u128 = if g > 0 { 1u128 << (3 * g - 1) } else { 1 };
    IO_PORT_BASE_BYTES_PER_TICK
        .saturating_mul(speed_mult)
        .saturating_mul(greater_mult)
}

/// Estimated idle/active AE/t power draw for the Expanded IO Port given installed cards.
/// Greater Acceleration Cards are explicitly noted as "Very power hungry!".
pub fn io_port_power_draw_ae_t(speed_cards: u8, greater_accel_cards: u8) -> u64 {
    let s = speed_cards.min(IO_PORT_MAX_UPGRADE_SLOTS as u8) as u64;
    let g = greater_accel_cards.min(IO_PORT_MAX_UPGRADE_SLOTS as u8) as u64;
    let base = 5u64;
    let speed_cost = s * 10;
    let greater_cost = if g > 0 { 128u64 << (g - 1) } else { 0 };
    base.saturating_add(speed_cost).saturating_add(greater_cost)
}

/// Persistent state for a single ME Expanded IO Port block entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IoPortState {
    pub speed_cards: u8,
    pub greater_accel_cards: u8,
    pub redstone_card: bool,
    pub fullness_mode: FullnessMode,
    /// Simulated buffered byte counts in the 6 input cell slots.
    pub input_bytes: [u64; IO_PORT_CELL_SLOTS],
    /// Completed cells moved to the 6 output cell slots.
    pub output_ready: u8,
    pub total_transferred: u128,
}

impl Default for IoPortState {
    fn default() -> Self {
        Self {
            speed_cards: 0,
            greater_accel_cards: 0,
            redstone_card: false,
            fullness_mode: FullnessMode::Empty,
            input_bytes: [0; IO_PORT_CELL_SLOTS],
            output_ready: 0,
            total_transferred: 0,
        }
    }
}

impl IoPortState {
    pub fn transfer_rate(&self) -> u128 {
        io_port_transfer_rate(self.speed_cards, self.greater_accel_cards)
    }

    pub fn power_draw(&self) -> u64 {
        io_port_power_draw_ae_t(self.speed_cards, self.greater_accel_cards)
    }

    /// Total upgrade cards currently installed across the 5 shared upgrade slots.
    pub fn used_upgrade_slots(&self) -> u8 {
        self.speed_cards
            .saturating_add(self.greater_accel_cards)
            .saturating_add(u8::from(self.redstone_card))
    }

    pub fn install_speed_card(&mut self) -> bool {
        if self.used_upgrade_slots() >= IO_PORT_MAX_UPGRADE_SLOTS as u8 {
            return false;
        }
        self.speed_cards += 1;
        true
    }

    pub fn install_greater_accel_card(&mut self) -> bool {
        if self.used_upgrade_slots() >= IO_PORT_MAX_UPGRADE_SLOTS as u8 {
            return false;
        }
        self.greater_accel_cards += 1;
        true
    }

    pub fn install_redstone_card(&mut self) -> bool {
        if self.redstone_card || self.used_upgrade_slots() >= IO_PORT_MAX_UPGRADE_SLOTS as u8 {
            return false;
        }
        self.redstone_card = true;
        true
    }

    /// Execute one transfer tick across all 6 input slots, returning bytes moved.
    pub fn tick_transfer(&mut self) -> u128 {
        let mut budget = self.transfer_rate();
        let mut moved = 0u128;
        for slot in &mut self.input_bytes {
            if *slot == 0 || budget == 0 {
                continue;
            }
            let take = (*slot as u128).min(budget);
            *slot -= take as u64;
            budget -= take;
            moved += take;
            if *slot == 0 && (self.output_ready as usize) < IO_PORT_CELL_SLOTS {
                self.output_ready += 1;
            }
        }
        self.total_transferred = self.total_transferred.saturating_add(moved);
        moved
    }

    pub fn encode(&self) -> String {
        let slots = self
            .input_bytes
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "sc={};gc={};rc={};fm={};out={};tot={};in={}",
            self.speed_cards,
            self.greater_accel_cards,
            if self.redstone_card { 1 } else { 0 },
            self.fullness_mode.as_str(),
            self.output_ready,
            self.total_transferred,
            slots,
        )
    }

    pub fn decode(raw: &str) -> Self {
        let mut s = Self::default();
        for part in raw.split(';') {
            let Some((k, v)) = part.split_once('=') else { continue };
            match k {
                "sc" => s.speed_cards = v.parse::<u8>().unwrap_or(0).min(5),
                "gc" => s.greater_accel_cards = v.parse::<u8>().unwrap_or(0).min(5),
                "rc" => s.redstone_card = v == "1" || v == "true",
                "fm" => {
                    if let Some(fm) = FullnessMode::parse(v) {
                        s.fullness_mode = fm;
                    }
                }
                "out" => s.output_ready = v.parse::<u8>().unwrap_or(0).min(6),
                "tot" => s.total_transferred = v.parse::<u128>().unwrap_or(0),
                "in" => {
                    for (idx, tok) in v.split(',').enumerate().take(IO_PORT_CELL_SLOTS) {
                        s.input_bytes[idx] = tok.parse::<u64>().unwrap_or(0);
                    }
                }
                _ => {}
            }
        }
        s
    }
}

/// 16 AE colors + Transparent matching `AEColor` for `ColorableDriveBlockEntity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AeColor {
    White,
    Orange,
    Magenta,
    LightBlue,
    Yellow,
    Lime,
    Pink,
    Gray,
    LightGray,
    Cyan,
    Purple,
    Blue,
    Brown,
    Green,
    Red,
    Black,
    #[default]
    Transparent,
}

impl AeColor {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::White => "white",
            Self::Orange => "orange",
            Self::Magenta => "magenta",
            Self::LightBlue => "light_blue",
            Self::Yellow => "yellow",
            Self::Lime => "lime",
            Self::Pink => "pink",
            Self::Gray => "gray",
            Self::LightGray => "light_gray",
            Self::Cyan => "cyan",
            Self::Purple => "purple",
            Self::Blue => "blue",
            Self::Brown => "brown",
            Self::Green => "green",
            Self::Red => "red",
            Self::Black => "black",
            Self::Transparent => "transparent",
        }
    }

    pub fn from_dye_item_id(id: &str) -> Option<Self> {
        let path = id.strip_prefix("minecraft:").unwrap_or(id);
        let color = path.strip_suffix("_dye")?;
        Self::parse(color)
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "white" => Some(Self::White),
            "orange" => Some(Self::Orange),
            "magenta" => Some(Self::Magenta),
            "light_blue" => Some(Self::LightBlue),
            "yellow" => Some(Self::Yellow),
            "lime" => Some(Self::Lime),
            "pink" => Some(Self::Pink),
            "gray" | "grey" => Some(Self::Gray),
            "light_gray" | "light_grey" => Some(Self::LightGray),
            "cyan" => Some(Self::Cyan),
            "purple" => Some(Self::Purple),
            "blue" => Some(Self::Blue),
            "brown" => Some(Self::Brown),
            "green" => Some(Self::Green),
            "red" => Some(Self::Red),
            "black" => Some(Self::Black),
            "transparent" | "fluix" => Some(Self::Transparent),
            _ => None,
        }
    }
}

/// Persistent state for `ColorableDriveBlockEntity`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ColorableDriveState {
    pub color: AeColor,
    pub cells_installed: u8,
}

impl ColorableDriveState {
    pub fn recolor(&mut self, color: AeColor) -> bool {
        if self.color == color {
            return false;
        }
        self.color = color;
        true
    }

    pub fn encode(&self) -> String {
        format!(
            "c={};cells={}",
            self.color.as_str(),
            self.cells_installed.min(COLORABLE_DRIVE_SLOTS as u8)
        )
    }

    pub fn decode(raw: &str) -> Self {
        let mut s = Self::default();
        for part in raw.split(';') {
            let Some((k, v)) = part.split_once('=') else { continue };
            match k {
                "c" => {
                    if let Some(c) = AeColor::parse(v) {
                        s.color = c;
                    }
                }
                "cells" => {
                    s.cells_installed = v
                        .parse::<u8>()
                        .unwrap_or(0)
                        .min(COLORABLE_DRIVE_SLOTS as u8);
                }
                _ => {}
            }
        }
        s
    }
}

/// Scale factor modifier matching `ModifyPatterns` tooltip (`Shift 2x, Ctrl 8x`).
pub const fn modify_multiplier(shift: bool, ctrl: bool) -> i32 {
    match (shift, ctrl) {
        (false, false) => 1,
        (true, false) => 2,
        (false, true) => 8,
        (true, true) => 16,
    }
}

/// Exact pattern scaling rule from `ExpEncodingTerminalMenu.isValid`.
///
/// - Positive `factor`: multiplies every non-zero entry by `factor`, returning `None` if any
///   entry would exceed `i32::MAX` (`2_147_483_647`).
/// - Negative `factor`: divides every non-zero entry by `|factor|`, returning `None` if any
///   entry is not evenly divisible by `|factor|`.
/// - `factor == 0`: rejected (`None`).
pub fn scale_pattern_amounts(amounts: &[i64], factor: i32) -> Option<Vec<i64>> {
    if factor == 0 || factor == i32::MIN {
        return None;
    }
    let multiply = factor > 0;
    let mag = factor.unsigned_abs() as i64;
    let mut out = Vec::with_capacity(amounts.len());
    for &amt in amounts {
        if amt <= 0 {
            return None;
        }
        if multiply {
            let scaled = amt.checked_mul(mag)?;
            if scaled > MAX_PATTERN_STACK_AMOUNT {
                return None;
            }
            out.push(scaled);
        } else {
            if amt % mag != 0 {
                return None;
            }
            out.push(amt / mag);
        }
    }
    Some(out)
}

/// Compute blank pattern refill transfer count for `PatternRefillerCard`.
/// Returns `(pulled_from_network, new_slot_count)`.
pub fn compute_pattern_refill(current_slot: u32, network_available: u64) -> (u32, u32) {
    if current_slot >= BLANK_PATTERN_STACK_SIZE {
        return (0, current_slot);
    }
    let needed = (BLANK_PATTERN_STACK_SIZE - current_slot) as u64;
    let pull = needed.min(network_available) as u32;
    (pull, current_slot + pull)
}

/// Controller validator configuration matching `ExpConfig` & `MixinControllerValidator`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControllerConfig {
    pub max_controller_size: i32,
    pub ignore_controller_rules: bool,
}

impl Default for ControllerConfig {
    fn default() -> Self {
        Self {
            max_controller_size: DEFAULT_MAX_CONTROLLER_SIZE,
            ignore_controller_rules: false,
        }
    }
}

impl ControllerConfig {
    pub fn set_max_size(&mut self, max_size: i32) {
        self.max_controller_size = clamp_i32(max_size, 1, i32::MAX);
    }
}

/// Validate a set of ME Controller block coordinates against `ControllerConfig`.
///
/// Checks bounding-box span along X, Y, Z against `config.max_controller_size`, and unless
/// `config.ignore_controller_rules` is true, rejects any controller block with >= 2 neighbors on
/// more than one axis (classic AE2 cross rule suppressed by `MixinControllerValidator`).
pub fn validate_controller_shape(blocks: &[[i32; 3]], config: ControllerConfig) -> Result<(), &'static str> {
    if blocks.is_empty() {
        return Ok(());
    }
    let (mut min_x, mut max_x) = (blocks[0][0], blocks[0][0]);
    let (mut min_y, mut max_y) = (blocks[0][1], blocks[0][1]);
    let (mut min_z, mut max_z) = (blocks[0][2], blocks[0][2]);
    for &[x, y, z] in blocks {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
        min_z = min_z.min(z);
        max_z = max_z.max(z);
    }
    let max_span = (max_x as i64 - min_x as i64 + 1)
        .max(max_y as i64 - min_y as i64 + 1)
        .max(max_z as i64 - min_z as i64 + 1);
    if max_span > config.max_controller_size as i64 {
        return Err("controller exceeds maxControllerSize");
    }
    if !config.ignore_controller_rules {
        for &[x, y, z] in blocks {
            let x_neighbors = blocks.contains(&[x - 1, y, z]) as u8 + blocks.contains(&[x + 1, y, z]) as u8;
            let y_neighbors = blocks.contains(&[x, y - 1, z]) as u8 + blocks.contains(&[x, y + 1, z]) as u8;
            let z_neighbors = blocks.contains(&[x, y, z - 1]) as u8 + blocks.contains(&[x, y, z + 1]) as u8;
            let full_axes = (x_neighbors == 2) as u8 + (y_neighbors == 2) as u8 + (z_neighbors == 2) as u8;
            if full_axes >= 2 {
                return Err("controller violates cross forming rule");
            }
        }
    }
    Ok(())
}

/// Exact upgrade compatibility entry matching `ExpUpgrades.java`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradeRule {
    pub card_id: &'static str,
    pub machine_id: &'static str,
    pub max_count: u8,
}

pub const UPGRADE_RULES: [UpgradeRule; 9] = [
    UpgradeRule {
        card_id: "expandedae:auto_complete_card",
        machine_id: "expandedae:exp_pattern_provider",
        max_count: 1,
    },
    UpgradeRule {
        card_id: "expandedae:auto_complete_card",
        machine_id: "expandedae:exp_pattern_provider_part",
        max_count: 1,
    },
    UpgradeRule {
        card_id: "expandedae:auto_complete_card",
        machine_id: "ae2:pattern_provider",
        max_count: 1,
    },
    UpgradeRule {
        card_id: "expandedae:auto_complete_card",
        machine_id: "ae2:cable_pattern_provider",
        max_count: 1,
    },
    UpgradeRule {
        card_id: "ae2:speed_card",
        machine_id: "expandedae:exp_io_port",
        max_count: 5,
    },
    UpgradeRule {
        card_id: "ae2:redstone_card",
        machine_id: "expandedae:exp_io_port",
        max_count: 1,
    },
    UpgradeRule {
        card_id: "expandedae:greater_accel_card",
        machine_id: "expandedae:exp_io_port",
        max_count: 5,
    },
    UpgradeRule {
        card_id: "expandedae:pattern_refiller_card",
        machine_id: "expandedae:wireless_exp_encoding_terminal",
        max_count: 1,
    },
    UpgradeRule {
        card_id: "expandedae:pattern_refiller_card",
        machine_id: "ae2wtlib:wireless_universal_terminal",
        max_count: 1,
    },
];

/// Look up all compatible upgrade cards for a machine id (namespaced or short).
pub fn upgrades_for_machine(machine_id: &str) -> Vec<UpgradeRule> {
    let needle = machine_id.to_ascii_lowercase();
    UPGRADE_RULES
        .iter()
        .copied()
        .filter(|r| {
            r.machine_id == needle
                || r.machine_id
                    .split_once(':')
                    .is_some_and(|(_, p)| p == needle)
        })
        .collect()
}

/// Sum co-processor threads across a slice of crafting unit/accelerator tiers.
pub fn cluster_total_threads(tiers: &[ExpTier]) -> u64 {
    tiers.iter().map(|t| u64::from(t.threads())).sum()
}

/// Parallel crafting operations allowed by a CPU cluster (`1 + total_threads`, matching AE2).
pub fn cluster_parallel_ops(tiers: &[ExpTier]) -> u64 {
    1u64.saturating_add(cluster_total_threads(tiers))
}
