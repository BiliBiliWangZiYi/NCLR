//! Pure domain rules for Interdimensional Wireless Transmitter (zero Horizon types).
//!
//! Ported from `com.ultramega.interdimensionalwirelesstransmitter` (0.1.5, MIT) and its
//! Refined Storage 2.0.9 contract classes (`DefaultDirectionType.FACE_CLICKED`,
//! `RedstoneMode`, `ColoredConnectionStrategy`, `SimpleNetworkNode`).

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "interdimensionalwirelesstransmitter";

/// Optional upstream dependency mod ID (Refined Storage).
pub const RS_MOD_ID: &str = "refinedstorage";

/// Horizon `data_pack_files` overlay key for the main crafting recipe requiring Refined Storage.
pub const MAIN_RECIPE_KEY: &str =
    "recipe/interdimensionalwirelesstransmitter:interdimensional_wireless_transmitter";

/// Lang key for the item help tooltip (`InterdimensionalWirelessTransmitterBlock.HELP`).
pub const HELP_TOOLTIP_KEY: &str =
    "item.interdimensionalwirelesstransmitter.interdimensional_wireless_transmitter.help";

/// English fallback matching upstream `en_us.json`.
pub const HELP_TOOLTIP_FALLBACK: &str =
    "Provides wireless network access for items like the Wireless Grid. Has infinite range and is cross-dimensional.";

/// Vanilla `ChatFormatting.GRAY` (`#AAAAAA`) color for help tooltips.
pub const HELP_TOOLTIP_GRAY_COLOR: &str = "#aaaaaa";
pub const HELP_TOOLTIP_GRAY_ARGB: u32 = 0xFFAA_AAAA;

/// Default energy usage per tick (`DefaultEnergyUsage.INTERDIMENSIONAL_WIRELESS_TRANSMITTER_USAGE`).
pub const DEFAULT_ENERGY_USAGE: u64 = 100;

/// Maximum valid energy usage (`ConfigImpl`: `defineInRange("energyUsage", 100L, 0L, Long.MAX_VALUE)`).
pub const MAX_ENERGY_USAGE: u64 = i64::MAX as u64;

/// Effective wireless transmission range (`WirelessTransmitterData(Integer.MAX_VALUE, active)`).
pub const INFINITE_RANGE: i32 = i32::MAX;

/// Frames per animation step in `TransmittingIcon.TRANSMITTING_FRAMES`.
pub const TRANSMITTING_FRAMES: u32 = 20;

/// Pixel width of `TransmittingIcon` when inactive (`WIDTH_0`).
pub const ICON_WIDTH_INACTIVE: u32 = 11;

/// Pixel width of `TransmittingIcon` when active (`WIDTH_3`).
pub const ICON_WIDTH_ACTIVE: u32 = 20;

/// Status update rate limit in `InterdimensionalWirelessTransmitterContainerMenu` (updates/sec).
pub const STATUS_RATE_LIMIT_PER_SEC: f64 = 4.0;

/// All 16 Minecraft dye colors in Refined Storage `BlockColorMap` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DyeColor {
    LightBlue,
    White,
    Orange,
    Magenta,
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
}

impl DyeColor {
    /// All 16 variants (`LightBlue` is the default unprefixed block).
    pub const ALL: [DyeColor; 16] = [
        DyeColor::LightBlue,
        DyeColor::White,
        DyeColor::Orange,
        DyeColor::Magenta,
        DyeColor::Yellow,
        DyeColor::Lime,
        DyeColor::Pink,
        DyeColor::Gray,
        DyeColor::LightGray,
        DyeColor::Cyan,
        DyeColor::Purple,
        DyeColor::Blue,
        DyeColor::Brown,
        DyeColor::Green,
        DyeColor::Red,
        DyeColor::Black,
    ];

    /// The default color used for `interdimensional_wireless_transmitter`.
    pub const DEFAULT: DyeColor = DyeColor::LightBlue;

    /// Vanilla dye color name (e.g. `"light_blue"`, `"red"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            DyeColor::LightBlue => "light_blue",
            DyeColor::White => "white",
            DyeColor::Orange => "orange",
            DyeColor::Magenta => "magenta",
            DyeColor::Yellow => "yellow",
            DyeColor::Lime => "lime",
            DyeColor::Pink => "pink",
            DyeColor::Gray => "gray",
            DyeColor::LightGray => "light_gray",
            DyeColor::Cyan => "cyan",
            DyeColor::Purple => "purple",
            DyeColor::Blue => "blue",
            DyeColor::Brown => "brown",
            DyeColor::Green => "green",
            DyeColor::Red => "red",
            DyeColor::Black => "black",
        }
    }

    /// Block path registered by `Blocks.java` (`light_blue` is unprefixed).
    pub const fn block_path(self) -> &'static str {
        match self {
            DyeColor::LightBlue => "interdimensional_wireless_transmitter",
            DyeColor::White => "white_interdimensional_wireless_transmitter",
            DyeColor::Orange => "orange_interdimensional_wireless_transmitter",
            DyeColor::Magenta => "magenta_interdimensional_wireless_transmitter",
            DyeColor::Yellow => "yellow_interdimensional_wireless_transmitter",
            DyeColor::Lime => "lime_interdimensional_wireless_transmitter",
            DyeColor::Pink => "pink_interdimensional_wireless_transmitter",
            DyeColor::Gray => "gray_interdimensional_wireless_transmitter",
            DyeColor::LightGray => "light_gray_interdimensional_wireless_transmitter",
            DyeColor::Cyan => "cyan_interdimensional_wireless_transmitter",
            DyeColor::Purple => "purple_interdimensional_wireless_transmitter",
            DyeColor::Blue => "blue_interdimensional_wireless_transmitter",
            DyeColor::Brown => "brown_interdimensional_wireless_transmitter",
            DyeColor::Green => "green_interdimensional_wireless_transmitter",
            DyeColor::Red => "red_interdimensional_wireless_transmitter",
            DyeColor::Black => "black_interdimensional_wireless_transmitter",
        }
    }

    /// Full namespaced block ID (`interdimensionalwirelesstransmitter:...`).
    pub const fn block_id(self) -> &'static str {
        match self {
            DyeColor::LightBlue => "interdimensionalwirelesstransmitter:interdimensional_wireless_transmitter",
            DyeColor::White => "interdimensionalwirelesstransmitter:white_interdimensional_wireless_transmitter",
            DyeColor::Orange => "interdimensionalwirelesstransmitter:orange_interdimensional_wireless_transmitter",
            DyeColor::Magenta => "interdimensionalwirelesstransmitter:magenta_interdimensional_wireless_transmitter",
            DyeColor::Yellow => "interdimensionalwirelesstransmitter:yellow_interdimensional_wireless_transmitter",
            DyeColor::Lime => "interdimensionalwirelesstransmitter:lime_interdimensional_wireless_transmitter",
            DyeColor::Pink => "interdimensionalwirelesstransmitter:pink_interdimensional_wireless_transmitter",
            DyeColor::Gray => "interdimensionalwirelesstransmitter:gray_interdimensional_wireless_transmitter",
            DyeColor::LightGray => "interdimensionalwirelesstransmitter:light_gray_interdimensional_wireless_transmitter",
            DyeColor::Cyan => "interdimensionalwirelesstransmitter:cyan_interdimensional_wireless_transmitter",
            DyeColor::Purple => "interdimensionalwirelesstransmitter:purple_interdimensional_wireless_transmitter",
            DyeColor::Blue => "interdimensionalwirelesstransmitter:blue_interdimensional_wireless_transmitter",
            DyeColor::Brown => "interdimensionalwirelesstransmitter:brown_interdimensional_wireless_transmitter",
            DyeColor::Green => "interdimensionalwirelesstransmitter:green_interdimensional_wireless_transmitter",
            DyeColor::Red => "interdimensionalwirelesstransmitter:red_interdimensional_wireless_transmitter",
            DyeColor::Black => "interdimensionalwirelesstransmitter:black_interdimensional_wireless_transmitter",
        }
    }

    /// Parse a dye color from its vanilla name.
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "light_blue" => Some(DyeColor::LightBlue),
            "white" => Some(DyeColor::White),
            "orange" => Some(DyeColor::Orange),
            "magenta" => Some(DyeColor::Magenta),
            "yellow" => Some(DyeColor::Yellow),
            "lime" => Some(DyeColor::Lime),
            "pink" => Some(DyeColor::Pink),
            "gray" => Some(DyeColor::Gray),
            "light_gray" => Some(DyeColor::LightGray),
            "cyan" => Some(DyeColor::Cyan),
            "purple" => Some(DyeColor::Purple),
            "blue" => Some(DyeColor::Blue),
            "brown" => Some(DyeColor::Brown),
            "green" => Some(DyeColor::Green),
            "red" => Some(DyeColor::Red),
            "black" => Some(DyeColor::Black),
            _ => None,
        }
    }

    /// Parse a dye color from either a full block ID or bare block path.
    pub fn from_block_id(id: &str) -> Option<Self> {
        let path = id.strip_prefix("interdimensionalwirelesstransmitter:").unwrap_or(id);
        Self::ALL.into_iter().find(|c| c.block_path() == path)
    }

    /// Whether this color matches Refined Storage's default `canAlwaysConnect()` rule.
    pub const fn can_always_connect(self) -> bool {
        matches!(self, DyeColor::LightBlue)
    }

    /// Exact `ColoredConnectionStrategy.colorsAllowConnecting` rule.
    pub const fn allows_connecting(self, other: DyeColor) -> bool {
        matches!((self, other), (a, b) if a as u8 == b as u8)
            || self.can_always_connect()
            || other.can_always_connect()
    }
}

/// Six cardinal block directions matching `net.minecraft.core.Direction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Direction {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Direction {
    /// All six directions.
    pub const ALL: [Direction; 6] = [
        Direction::Down,
        Direction::Up,
        Direction::North,
        Direction::South,
        Direction::West,
        Direction::East,
    ];

    /// Property string value used in blockstates and Horizon block declarations.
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

    /// Parse a direction from its lowercase blockstate string.
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "down" => Some(Direction::Down),
            "up" => Some(Direction::Up),
            "north" => Some(Direction::North),
            "south" => Some(Direction::South),
            "west" => Some(Direction::West),
            "east" => Some(Direction::East),
            _ => None,
        }
    }

    /// Opposite direction (`Direction.getOpposite()`).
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

    /// Unit step vector `[dx, dy, dz]`.
    pub const fn step(self) -> [i32; 3] {
        match self {
            Direction::Down => [0, -1, 0],
            Direction::Up => [0, 1, 0],
            Direction::North => [0, 0, -1],
            Direction::South => [0, 0, 1],
            Direction::West => [-1, 0, 0],
            Direction::East => [1, 0, 0],
        }
    }

    /// Offset `pos` by one block in this direction (`BlockPos.relative(dir)`).
    pub const fn relative(self, pos: [i32; 3]) -> [i32; 3] {
        let [dx, dy, dz] = self.step();
        [pos[0] + dx, pos[1] + dy, pos[2] + dz]
    }

    /// Exact placement direction from `DefaultDirectionType.FACE_CLICKED`.
    /// Clicking a face attaches the transmitter pointing back into that face (`clicked.opposite()`).
    pub const fn from_clicked_face(clicked: Direction) -> Self {
        clicked.opposite()
    }

    /// Exact VoxelShape bounding box in pixel units `[min_x, min_y, min_z, max_x, max_y, max_z]`
    /// extracted from `InterdimensionalWirelessTransmitterBlock.class`.
    pub const fn shape_box_px(self) -> [f64; 6] {
        match self {
            Direction::Down => [6.0, 0.0, 6.0, 10.0, 11.0, 10.0],
            Direction::Up => [6.0, 5.0, 6.0, 10.0, 16.0, 10.0],
            Direction::East => [5.0, 6.0, 6.0, 16.0, 10.0, 10.0],
            Direction::West => [0.0, 6.0, 6.0, 11.0, 10.0, 10.0],
            Direction::North => [6.0, 6.0, 0.0, 10.0, 10.0, 11.0],
            Direction::South => [6.0, 6.0, 5.0, 10.0, 10.0, 16.0],
        }
    }

    /// Exact VoxelShape bounding box in block units (`0.0..=1.0`).
    pub const fn shape_box_unit(self) -> [f64; 6] {
        let b = self.shape_box_px();
        [b[0] / 16.0, b[1] / 16.0, b[2] / 16.0, b[3] / 16.0, b[4] / 16.0, b[5] / 16.0]
    }
}

/// Redstone control mode matching Refined Storage's `RedstoneMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum RedstoneMode {
    #[default]
    Ignore,
    High,
    Low,
}

impl RedstoneMode {
    /// Whether the node is allowed to run under the given redstone signal (`RedstoneMode.isActive`).
    pub const fn is_active(self, powered: bool) -> bool {
        match self {
            RedstoneMode::Ignore => true,
            RedstoneMode::High => powered,
            RedstoneMode::Low => !powered,
        }
    }

    /// Cycle mode in exact RS order (`IGNORE -> HIGH -> LOW -> IGNORE`).
    pub const fn toggle(self) -> Self {
        match self {
            RedstoneMode::Ignore => RedstoneMode::High,
            RedstoneMode::High => RedstoneMode::Low,
            RedstoneMode::Low => RedstoneMode::Ignore,
        }
    }

    /// Lowercase canonical name.
    pub const fn as_str(self) -> &'static str {
        match self {
            RedstoneMode::Ignore => "ignore",
            RedstoneMode::High => "high",
            RedstoneMode::Low => "low",
        }
    }

    /// Human-readable display label.
    pub const fn display_name(self) -> &'static str {
        match self {
            RedstoneMode::Ignore => "Ignore",
            RedstoneMode::High => "High",
            RedstoneMode::Low => "Low",
        }
    }

    /// Case-insensitive parser.
    pub fn from_name(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("ignore") {
            Some(RedstoneMode::Ignore)
        } else if s.eq_ignore_ascii_case("high") {
            Some(RedstoneMode::High)
        } else if s.eq_ignore_ascii_case("low") {
            Some(RedstoneMode::Low)
        } else {
            None
        }
    }
}

/// Mod configuration matching `ConfigImpl.InterdimensionalWirelessTransmitterEntryImpl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransmitterConfig {
    pub energy_usage: u64,
}

impl Default for TransmitterConfig {
    fn default() -> Self {
        Self { energy_usage: DEFAULT_ENERGY_USAGE }
    }
}

impl TransmitterConfig {
    /// Clamp energy usage to the valid NeoForge config range `[0, Long.MAX_VALUE]`.
    pub fn with_energy_usage(usage: u64) -> Self {
        Self { energy_usage: usage.min(MAX_ENERGY_USAGE) }
    }

    /// Default TOML config matching `ConfigImpl.InterdimensionalWirelessTransmitterEntryImpl`.
    pub fn default_toml() -> String {
        format!(
            "# Configuration for the Interdimensional Wireless Transmitter.\n\
             [interdimensionalWirelessTransmitter]\n\
             # The energy usage of the Interdimensional Wireless Transmitter.\n\
             # Range: 0 ~ {MAX_ENERGY_USAGE}\n\
             energyUsage = {DEFAULT_ENERGY_USAGE}\n"
        )
    }

    /// Parse NeoForge-style TOML config (`[interdimensionalWirelessTransmitter] energyUsage = <n>`).
    /// Also accepts snake_case `energy_usage`. Returns `(config, warnings)`.
    pub fn parse_toml(input: &str) -> (Self, Vec<String>) {
        let mut usage = DEFAULT_ENERGY_USAGE;
        let mut warnings = Vec::new();
        let mut in_section = true;

        for (idx, raw_line) in input.lines().enumerate() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some(inner) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                in_section = inner.trim() == "interdimensionalWirelessTransmitter";
                continue;
            }
            if !in_section {
                continue;
            }
            let Some((key, val)) = line.split_once('=') else {
                warnings.push(format!("line {}: malformed config entry '{line}'", idx + 1));
                continue;
            };
            let key = key.trim();
            let val = val.trim();
            if key == "energyUsage" || key == "energy_usage" {
                match val.parse::<u64>() {
                    Ok(parsed) => {
                        if parsed > MAX_ENERGY_USAGE {
                            warnings.push(format!(
                                "line {}: energyUsage {parsed} clamped to {MAX_ENERGY_USAGE}",
                                idx + 1
                            ));
                        }
                        usage = parsed.min(MAX_ENERGY_USAGE);
                    }
                    Err(err) => {
                        warnings.push(format!(
                            "line {}: invalid energyUsage '{val}': {err}",
                            idx + 1
                        ));
                    }
                }
            }
        }
        (Self { energy_usage: usage }, warnings)
    }
}

/// Exact upstream main shaped crafting recipe converted to Horizon 26.4.1 flat ingredient format.
pub fn main_recipe_json() -> String {
    r#"{
  "type": "minecraft:crafting_shaped",
  "pattern": [
    "WNW",
    "NEN",
    "WNW"
  ],
  "key": {
    "W": "refinedstorage:wireless_transmitter",
    "N": "minecraft:nether_star",
    "E": "minecraft:elytra"
  },
  "result": {
    "id": "interdimensionalwirelesstransmitter:interdimensional_wireless_transmitter"
  }
}
"#
    .to_string()
}

/// Build conditional `Hooks::data_pack_files` entries gated on `refinedstorage` availability.
/// When `refinedstorage` is absent, returns empty so Horizon logs zero `unknown item` errors.
pub fn conditional_data_pack_files(rs_available: bool) -> Vec<(String, Vec<u8>)> {
    if !rs_available {
        return Vec::new();
    }
    vec![(MAIN_RECIPE_KEY.to_string(), main_recipe_json().into_bytes())]
}

/// Unique world coordinate key for a placed transmitter.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TransmitterKey {
    pub dimension: String,
    pub pos: [i32; 3],
}

impl TransmitterKey {
    pub fn new(dimension: impl Into<String>, pos: [i32; 3]) -> Self {
        Self { dimension: dimension.into(), pos }
    }
}

/// Runtime state of one placed Interdimensional Wireless Transmitter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransmitterNode {
    pub color: DyeColor,
    pub direction: Direction,
    pub redstone_mode: RedstoneMode,
    pub powered: bool,
    /// True when attached to a powered network (or standalone mode while Refined Storage is absent).
    pub network_connected: bool,
}

impl TransmitterNode {
    /// Construct a newly placed node with default `RedstoneMode::Ignore`.
    pub fn new(color: DyeColor, direction: Direction, powered: bool) -> Self {
        Self {
            color,
            direction,
            redstone_mode: RedstoneMode::Ignore,
            powered,
            network_connected: true,
        }
    }

    /// Whether the transmitter is actively broadcasting (`node.isActive()`).
    pub const fn is_active(&self) -> bool {
        self.network_connected && self.redstone_mode.is_active(self.powered)
    }

    /// Effective range reported by `getMenuData()`.
    pub const fn range(&self) -> i32 {
        INFINITE_RANGE
    }

    /// Text displayed in the original screen (`"Infinite"` when active, `"Inactive"` otherwise).
    pub const fn distance_label(&self) -> &'static str {
        format_distance(self.is_active())
    }

    /// Outgoing network connection target (`InterdimensionalWirelessTransmitterConnectionStrategy`).
    pub const fn outgoing_connection(&self, origin: [i32; 3]) -> ([i32; 3], Direction) {
        (self.direction.relative(origin), self.direction.opposite())
    }

    /// Incoming network connection rule (`InterdimensionalWirelessTransmitterConnectionStrategy`).
    /// Accepts only from the transmitter's facing direction and when colors allow connecting.
    pub const fn can_accept_incoming(&self, incoming_side: Direction, neighbor_color: DyeColor) -> bool {
        self.color.allows_connecting(neighbor_color) && (incoming_side as u8 == self.direction as u8)
    }

    /// Wireless player validation (`InterdimensionalWirelessTransmitterNetworkNodeContainer.isValid`).
    /// Returns true whenever active, regardless of player dimension or distance.
    pub fn is_valid_for_player(&self, _player_dimension: &str, _player_pos: [f64; 3]) -> bool {
        self.is_active()
    }
}

/// Label matching `InterdimensionalWirelessTransmitterScreen`.
pub const fn format_distance(active: bool) -> &'static str {
    if active { "Infinite" } else { "Inactive" }
}

/// Exact animation state machine ported from `TransmittingIcon.class`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TransmittingIconState {
    frames: u32,
    cycle: u32,
    active: bool,
}

impl TransmittingIconState {
    pub const fn new(active: bool) -> Self {
        Self { frames: 0, cycle: 0, active }
    }

    /// Advance by one client render tick.
    pub fn tick(&mut self, active: bool) {
        self.active = active;
        if !self.active {
            self.frames = 0;
            self.cycle = 0;
            return;
        }
        self.frames += 1;
        if self.frames == TRANSMITTING_FRAMES {
            self.frames = 0;
            self.cycle = self.cycle.wrapping_add(1);
        }
    }

    /// Sprite index (`0` = not transmitting, `1..=3` = animated transmitting wave).
    pub const fn sprite_index(&self) -> u8 {
        if !self.active {
            0
        } else {
            ((self.cycle % 3) + 1) as u8
        }
    }

    /// Widget pixel width matching `TransmittingIcon.getWidth()`.
    pub const fn width(&self) -> u32 {
        if self.active { ICON_WIDTH_ACTIVE } else { ICON_WIDTH_INACTIVE }
    }
}

/// Deterministic registry of all placed Interdimensional Wireless Transmitters across dimensions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TransmitterRegistry {
    pub config: TransmitterConfig,
    nodes: BTreeMap<TransmitterKey, TransmitterNode>,
}

impl TransmitterRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register or update a placed transmitter while preserving its redstone mode if already tracked.
    pub fn place(
        &mut self,
        key: TransmitterKey,
        color: DyeColor,
        direction: Direction,
        powered: bool,
    ) -> &TransmitterNode {
        match self.nodes.get_mut(&key) {
            Some(node) => {
                node.color = color;
                node.direction = direction;
                node.powered = powered;
            }
            None => {
                self.nodes.insert(key.clone(), TransmitterNode::new(color, direction, powered));
            }
        }
        &self.nodes[&key]
    }

    /// Remove a transmitter when its block is broken or replaced.
    pub fn remove(&mut self, key: &TransmitterKey) -> Option<TransmitterNode> {
        self.nodes.remove(key)
    }

    pub fn get(&self, key: &TransmitterKey) -> Option<&TransmitterNode> {
        self.nodes.get(key)
    }

    pub fn get_mut(&mut self, key: &TransmitterKey) -> Option<&mut TransmitterNode> {
        self.nodes.get_mut(key)
    }

    /// Update the redstone powered state and return the new active flag if present.
    pub fn set_powered(&mut self, key: &TransmitterKey, powered: bool) -> Option<bool> {
        let node = self.nodes.get_mut(key)?;
        node.powered = powered;
        Some(node.is_active())
    }

    /// Toggle the redstone mode (`IGNORE -> HIGH -> LOW -> IGNORE`) and return `(mode, active)`.
    pub fn toggle_redstone_mode(&mut self, key: &TransmitterKey) -> Option<(RedstoneMode, bool)> {
        let node = self.nodes.get_mut(key)?;
        node.redstone_mode = node.redstone_mode.toggle();
        Some((node.redstone_mode, node.is_active()))
    }

    /// Set a specific redstone mode and return the new active flag.
    pub fn set_redstone_mode(&mut self, key: &TransmitterKey, mode: RedstoneMode) -> Option<bool> {
        let node = self.nodes.get_mut(key)?;
        node.redstone_mode = mode;
        Some(node.is_active())
    }

    /// Update network connectivity (for future Refined Storage integration) and return active flag.
    pub fn set_network_connected(&mut self, key: &TransmitterKey, connected: bool) -> Option<bool> {
        let node = self.nodes.get_mut(key)?;
        node.network_connected = connected;
        Some(node.is_active())
    }

    /// Update configured per-transmitter FE/t energy usage.
    pub fn set_energy_usage(&mut self, usage: u64) {
        self.config = TransmitterConfig::with_energy_usage(usage);
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Number of currently active transmitters across all dimensions.
    pub fn active_count(&self) -> usize {
        self.nodes.values().filter(|n| n.is_active()).count()
    }

    /// Sum of FE/t consumed by all active transmitters (saturating to `u64::MAX`).
    pub fn total_energy_usage(&self) -> u64 {
        let count = self.active_count() as u64;
        count.saturating_mul(self.config.energy_usage)
    }

    /// Cross-dimensional coverage check: true if any active transmitter exists in any dimension.
    pub fn has_coverage(&self, player_dimension: &str, player_pos: [f64; 3]) -> bool {
        self.nodes.values().any(|n| n.is_valid_for_player(player_dimension, player_pos))
    }

    /// Iterate all transmitters in deterministic `(dimension, [x, y, z])` order.
    pub fn iter(&self) -> impl Iterator<Item = (&TransmitterKey, &TransmitterNode)> {
        self.nodes.iter()
    }

    /// Serialize the registry to a simple, deterministic UTF-8 text format (zero external deps).
    /// Format:
    /// `v1`
    /// `energy=<u64>`
    /// `node=<dim>|<x>|<y>|<z>|<color>|<dir>|<mode>|<powered 0|1>|<connected 0|1>`
    pub fn serialize(&self) -> String {
        let mut out = String::new();
        out.push_str("v1\n");
        out.push_str(&format!("energy={}\n", self.config.energy_usage));
        for (key, node) in &self.nodes {
            let safe_dim = key.dimension.replace('|', "_").replace('\n', "");
            out.push_str(&format!(
                "node={}|{}|{}|{}|{}|{}|{}|{}|{}\n",
                safe_dim,
                key.pos[0],
                key.pos[1],
                key.pos[2],
                node.color.as_str(),
                node.direction.as_str(),
                node.redstone_mode.as_str(),
                u8::from(node.powered),
                u8::from(node.network_connected),
            ));
        }
        out
    }

    /// Deserialize from the text format written by `serialize()`.
    pub fn deserialize(input: &str) -> Result<Self, String> {
        let mut reg = Self::new();
        let mut lines = input.lines();
        let Some(header) = lines.next() else {
            return Ok(reg);
        };
        if header.trim() != "v1" {
            return Err(format!("unsupported transmitter store header: {header}"));
        }
        for line in lines {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(val) = line.strip_prefix("energy=") {
                let usage = val.parse::<u64>().map_err(|e| format!("invalid energy value '{val}': {e}"))?;
                reg.set_energy_usage(usage);
            } else if let Some(rest) = line.strip_prefix("node=") {
                let parts: Vec<&str> = rest.split('|').collect();
                if parts.len() != 9 {
                    return Err(format!("malformed node line: {line}"));
                }
                let dim = parts[0].to_string();
                let x = parts[1].parse::<i32>().map_err(|e| format!("bad x: {e}"))?;
                let y = parts[2].parse::<i32>().map_err(|e| format!("bad y: {e}"))?;
                let z = parts[3].parse::<i32>().map_err(|e| format!("bad z: {e}"))?;
                let color = DyeColor::from_name(parts[4])
                    .ok_or_else(|| format!("unknown color '{}'", parts[4]))?;
                let direction = Direction::from_name(parts[5])
                    .ok_or_else(|| format!("unknown direction '{}'", parts[5]))?;
                let redstone_mode = RedstoneMode::from_name(parts[6])
                    .ok_or_else(|| format!("unknown redstone mode '{}'", parts[6]))?;
                let powered = match parts[7] {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("bad powered flag '{other}'")),
                };
                let network_connected = match parts[8] {
                    "0" => false,
                    "1" => true,
                    other => return Err(format!("bad connected flag '{other}'")),
                };
                reg.nodes.insert(
                    TransmitterKey::new(dim, [x, y, z]),
                    TransmitterNode {
                        color,
                        direction,
                        redstone_mode,
                        powered,
                        network_connected,
                    },
                );
            }
        }
        Ok(reg)
    }
}

/// Validate a Horizon-style namespaced identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}
