//! Pure domain rules for Item Collectors (`itemcollectors`).
//!
//! Zero Horizon types live in this module so every rule, range clamp, filter
//! check, AABB computation, color seed, and button encoding is unit-tested
//! standalone in `tests/logic`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "itemcollectors";

/// Block/item ID for the basic collector.
pub const BASIC_COLLECTOR: &str = "itemcollectors:basic_collector";

/// Block/item ID for the advanced collector.
pub const ADVANCED_COLLECTOR: &str = "itemcollectors:advanced_collector";

/// Block-state facing property name.
pub const FACING_PROPERTY: &str = "facing";

/// Minimum configurable per-axis collection radius.
pub const MIN_RANGE: i32 = 1;

/// Maximum range allowed by config bounds.
pub const MAX_CONFIG_RANGE: i32 = 10;

/// Default maximum radius of the basic collector (`ItemCollectorsConfig.basicCollectorMaxRange`).
pub const BASIC_DEFAULT_MAX_RANGE: i32 = 5;

/// Default whether the basic collector has a filter (`ItemCollectorsConfig.basicCollectorFilter`).
pub const BASIC_DEFAULT_FILTER: bool = false;

/// Default maximum radius of the advanced collector (`ItemCollectorsConfig.advancedCollectorMaxRange`).
pub const ADVANCED_DEFAULT_MAX_RANGE: i32 = 7;

/// Default whether the advanced collector has a filter (`ItemCollectorsConfig.advancedCollectorFilter`).
pub const ADVANCED_DEFAULT_FILTER: bool = true;

/// Number of filter slots on a collector.
pub const FILTER_SLOTS: usize = 9;

/// NBT keys matching `CollectorBlockEntity.writeData` / `readData`.
pub const NBT_RANGE_X: &str = "rangeX";
pub const NBT_RANGE_Y: &str = "rangeY";
pub const NBT_RANGE_Z: &str = "rangeZ";
pub const NBT_FILTER_WHITELIST: &str = "filterWhitelist";
pub const NBT_FILTER_DURABILITY: &str = "filterDurability";
pub const NBT_SHOW_AREA: &str = "showArea";
pub const NBT_FILTER_PREFIX: &str = "filter";
pub const NBT_FILTER_ID_PREFIX: &str = "filterId";
pub const NBT_FILTER_SIG_PREFIX: &str = "filterSig";

/// Menu data slot indices (`ContainerData`).
pub const DATA_RANGE_X: usize = 0;
pub const DATA_RANGE_Y: usize = 1;
pub const DATA_RANGE_Z: usize = 2;
pub const DATA_FLAGS: usize = 3;
pub const DATA_SLOT_COUNT: usize = 4;

/// Bit flags packed into `DATA_FLAGS`.
pub const FLAG_WHITELIST: i32 = 1 << 0;
pub const FLAG_DURABILITY: i32 = 1 << 1;
pub const FLAG_SHOW_AREA: i32 = 1 << 2;
pub const FLAG_HAS_FILTER: i32 = 1 << 3;

/// Menu button IDs for server-authoritative UI actions.
pub const BTN_X_DEC: i32 = 1;
pub const BTN_X_INC: i32 = 2;
pub const BTN_Y_DEC: i32 = 3;
pub const BTN_Y_INC: i32 = 4;
pub const BTN_Z_DEC: i32 = 5;
pub const BTN_Z_INC: i32 = 6;
pub const BTN_TOGGLE_SHOW_AREA: i32 = 7;
pub const BTN_TOGGLE_WHITELIST: i32 = 8;
pub const BTN_TOGGLE_DURABILITY: i32 = 9;

/// Checks whether a string is a valid namespaced or bare lowercase identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Collection axis for range adjustments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// UI button actions mapped deterministically to integer menu button IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectorAction {
    AdjustRange(Axis, i32),
    ToggleShowArea,
    ToggleWhitelist,
    ToggleDurability,
}

impl CollectorAction {
    /// Encode to a Horizon menu button ID.
    pub fn to_button_id(self) -> i32 {
        match self {
            Self::AdjustRange(Axis::X, -1) => BTN_X_DEC,
            Self::AdjustRange(Axis::X, 1) => BTN_X_INC,
            Self::AdjustRange(Axis::Y, -1) => BTN_Y_DEC,
            Self::AdjustRange(Axis::Y, 1) => BTN_Y_INC,
            Self::AdjustRange(Axis::Z, -1) => BTN_Z_DEC,
            Self::AdjustRange(Axis::Z, 1) => BTN_Z_INC,
            Self::ToggleShowArea => BTN_TOGGLE_SHOW_AREA,
            Self::ToggleWhitelist => BTN_TOGGLE_WHITELIST,
            Self::ToggleDurability => BTN_TOGGLE_DURABILITY,
            Self::AdjustRange(Axis::X, d) if d < 0 => BTN_X_DEC,
            Self::AdjustRange(Axis::X, _) => BTN_X_INC,
            Self::AdjustRange(Axis::Y, d) if d < 0 => BTN_Y_DEC,
            Self::AdjustRange(Axis::Y, _) => BTN_Y_INC,
            Self::AdjustRange(Axis::Z, d) if d < 0 => BTN_Z_DEC,
            Self::AdjustRange(Axis::Z, _) => BTN_Z_INC,
        }
    }

    /// Decode from a Horizon menu button ID.
    pub fn from_button_id(id: i32) -> Option<Self> {
        match id {
            BTN_X_DEC => Some(Self::AdjustRange(Axis::X, -1)),
            BTN_X_INC => Some(Self::AdjustRange(Axis::X, 1)),
            BTN_Y_DEC => Some(Self::AdjustRange(Axis::Y, -1)),
            BTN_Y_INC => Some(Self::AdjustRange(Axis::Y, 1)),
            BTN_Z_DEC => Some(Self::AdjustRange(Axis::Z, -1)),
            BTN_Z_INC => Some(Self::AdjustRange(Axis::Z, 1)),
            BTN_TOGGLE_SHOW_AREA => Some(Self::ToggleShowArea),
            BTN_TOGGLE_WHITELIST => Some(Self::ToggleWhitelist),
            BTN_TOGGLE_DURABILITY => Some(Self::ToggleDurability),
            _ => None,
        }
    }
}

/// Six-way attachment facing matching `CollectorBlock.DIRECTION` (`BlockStateProperties.FACING`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Facing {
    #[default]
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Facing {
    /// Lowercase block-state property value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Up => "up",
            Self::North => "north",
            Self::South => "south",
            Self::West => "west",
            Self::East => "east",
        }
    }

    /// Parse from block-state property value.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "down" => Some(Self::Down),
            "up" => Some(Self::Up),
            "north" => Some(Self::North),
            "south" => Some(Self::South),
            "west" => Some(Self::West),
            "east" => Some(Self::East),
            _ => None,
        }
    }

    /// Opposite direction.
    pub fn opposite(self) -> Self {
        match self {
            Self::Down => Self::Up,
            Self::Up => Self::Down,
            Self::North => Self::South,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::East => Self::West,
        }
    }

    /// Unit block offset vector `[dx, dy, dz]`.
    pub fn offset(self) -> [i32; 3] {
        match self {
            Self::Down => [0, -1, 0],
            Self::Up => [0, 1, 0],
            Self::North => [0, 0, -1],
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
            Self::East => [1, 0, 0],
        }
    }

    /// Placement rule matching `CollectorBlock.getStateForPlacement`:
    /// attach facing into the clicked block (`clicked_face.getOpposite()`).
    pub fn from_clicked_face(face: [i32; 3]) -> Self {
        match face {
            [0, -1, 0] => Self::Up,
            [0, 1, 0] => Self::Down,
            [0, 0, -1] => Self::South,
            [0, 0, 1] => Self::North,
            [-1, 0, 0] => Self::East,
            [1, 0, 0] => Self::West,
            _ => Self::Down,
        }
    }

    /// Position of the output inventory attached to the collector at `pos`.
    pub fn output_pos(self, pos: [i32; 3]) -> [i32; 3] {
        let o = self.offset();
        [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]]
    }
}

/// Configuration matching `ItemCollectorsConfig`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollectorConfig {
    pub basic_max_range: i32,
    pub basic_filter: bool,
    pub advanced_max_range: i32,
    pub advanced_filter: bool,
}

impl Default for CollectorConfig {
    fn default() -> Self {
        Self {
            basic_max_range: BASIC_DEFAULT_MAX_RANGE,
            basic_filter: BASIC_DEFAULT_FILTER,
            advanced_max_range: ADVANCED_DEFAULT_MAX_RANGE,
            advanced_filter: ADVANCED_DEFAULT_FILTER,
        }
    }
}

impl CollectorConfig {
    /// Clamp max ranges into `[MIN_RANGE, MAX_CONFIG_RANGE]`.
    pub fn normalized(self) -> Self {
        Self {
            basic_max_range: self.basic_max_range.clamp(MIN_RANGE, MAX_CONFIG_RANGE),
            basic_filter: self.basic_filter,
            advanced_max_range: self.advanced_max_range.clamp(MIN_RANGE, MAX_CONFIG_RANGE),
            advanced_filter: self.advanced_filter,
        }
    }
}

/// Tier of item collector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectorKind {
    Basic,
    Advanced,
}

impl CollectorKind {
    /// Block/item ID.
    pub fn id(self) -> &'static str {
        match self {
            Self::Basic => BASIC_COLLECTOR,
            Self::Advanced => ADVANCED_COLLECTOR,
        }
    }

    /// Identify from a block ID string.
    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            BASIC_COLLECTOR => Some(Self::Basic),
            ADVANCED_COLLECTOR => Some(Self::Advanced),
            _ => None,
        }
    }

    /// Maximum per-axis range under the given config.
    pub fn max_range(self, cfg: CollectorConfig) -> i32 {
        let cfg = cfg.normalized();
        match self {
            Self::Basic => cfg.basic_max_range,
            Self::Advanced => cfg.advanced_max_range,
        }
    }

    /// Whether filtering is enabled under the given config.
    pub fn has_filter(self, cfg: CollectorConfig) -> bool {
        match self {
            Self::Basic => cfg.basic_filter,
            Self::Advanced => cfg.advanced_filter,
        }
    }

    /// Initial per-axis range: `ceil(max_range / 2.0)` (basic=3, advanced=4).
    pub fn initial_range(self, cfg: CollectorConfig) -> i32 {
        let max = self.max_range(cfg);
        (max + 1) / 2
    }
}

/// A single filter entry matching an item ID and optional component/durability signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterEntry {
    pub item_id: String,
    pub components_sig: String,
}

impl FilterEntry {
    pub fn new(item_id: impl Into<String>, components_sig: impl Into<String>) -> Self {
        Self { item_id: item_id.into(), components_sig: components_sig.into() }
    }

    pub fn simple(item_id: impl Into<String>) -> Self {
        Self::new(item_id, "")
    }
}

/// Full runtime/persistent state of a `CollectorBlockEntity`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectorState {
    pub kind: CollectorKind,
    pub range_x: i32,
    pub range_y: i32,
    pub range_z: i32,
    pub filter: [Option<FilterEntry>; FILTER_SLOTS],
    pub filter_whitelist: bool,
    pub filter_durability: bool,
    pub show_area: bool,
}

impl CollectorState {
    /// Construct a fresh collector matching `CollectorBlockEntity` constructor defaults.
    pub fn new(kind: CollectorKind) -> Self {
        Self::with_config(kind, CollectorConfig::default())
    }

    /// Construct a fresh collector using explicit config bounds.
    pub fn with_config(kind: CollectorKind, cfg: CollectorConfig) -> Self {
        let init = kind.initial_range(cfg);
        Self {
            kind,
            range_x: init,
            range_y: init,
            range_z: init,
            filter: std::array::from_fn(|_| None),
            filter_whitelist: false,
            filter_durability: true,
            show_area: false,
        }
    }

    /// Clamp a single range value against `[MIN_RANGE, max_range]`.
    pub fn clamp_range(&self, value: i32, cfg: CollectorConfig) -> i32 {
        value.clamp(MIN_RANGE, self.kind.max_range(cfg))
    }

    /// Set X radius, returning `true` if changed.
    pub fn set_range_x(&mut self, value: i32, cfg: CollectorConfig) -> bool {
        let next = self.clamp_range(value, cfg);
        let changed = next != self.range_x;
        self.range_x = next;
        changed
    }

    /// Set Y radius, returning `true` if changed.
    pub fn set_range_y(&mut self, value: i32, cfg: CollectorConfig) -> bool {
        let next = self.clamp_range(value, cfg);
        let changed = next != self.range_y;
        self.range_y = next;
        changed
    }

    /// Set Z radius, returning `true` if changed.
    pub fn set_range_z(&mut self, value: i32, cfg: CollectorConfig) -> bool {
        let next = self.clamp_range(value, cfg);
        let changed = next != self.range_z;
        self.range_z = next;
        changed
    }

    /// Adjust one axis radius by `delta`, returning `true` if changed.
    pub fn adjust_range(&mut self, axis: Axis, delta: i32, cfg: CollectorConfig) -> bool {
        match axis {
            Axis::X => self.set_range_x(self.range_x.saturating_add(delta), cfg),
            Axis::Y => self.set_range_y(self.range_y.saturating_add(delta), cfg),
            Axis::Z => self.set_range_z(self.range_z.saturating_add(delta), cfg),
        }
    }

    /// Toggle whitelist/blacklist mode; returns new value.
    pub fn toggle_whitelist(&mut self) -> bool {
        self.filter_whitelist = !self.filter_whitelist;
        self.filter_whitelist
    }

    /// Toggle durability/component matching; returns new value.
    pub fn toggle_durability(&mut self) -> bool {
        self.filter_durability = !self.filter_durability;
        self.filter_durability
    }

    /// Toggle area visualization; returns new value.
    pub fn toggle_show_area(&mut self) -> bool {
        self.show_area = !self.show_area;
        self.show_area
    }

    /// Apply a UI/command action, returning `true` if state changed.
    pub fn apply_action(&mut self, action: CollectorAction, cfg: CollectorConfig) -> bool {
        match action {
            CollectorAction::AdjustRange(axis, delta) => self.adjust_range(axis, delta, cfg),
            CollectorAction::ToggleShowArea => {
                self.toggle_show_area();
                true
            }
            CollectorAction::ToggleWhitelist if self.kind.has_filter(cfg) => {
                self.toggle_whitelist();
                true
            }
            CollectorAction::ToggleDurability if self.kind.has_filter(cfg) => {
                self.toggle_durability();
                true
            }
            CollectorAction::ToggleWhitelist | CollectorAction::ToggleDurability => false,
        }
    }

    /// Set or clear a filter slot (`0..9`), returning `true` if changed.
    pub fn set_filter_slot(&mut self, slot: usize, entry: Option<FilterEntry>) -> bool {
        if slot >= FILTER_SLOTS {
            return false;
        }
        let changed = self.filter[slot] != entry;
        self.filter[slot] = entry;
        changed
    }

    /// Clear all filter slots.
    pub fn clear_filter(&mut self) {
        self.filter = std::array::from_fn(|_| None);
    }

    /// Whether a dropped item with `item_id` and `components_sig` passes this collector's filter.
    ///
    /// Matches `CollectorBlockEntity.lambda$update$0`:
    /// - If the collector has no filter, always returns `true`.
    /// - Scans all 9 slots; if any non-empty slot has the same item ID (and if `filter_durability`
    ///   is enabled, the same component/durability signature), returns `filter_whitelist`.
    /// - If no slot matched, returns `!filter_whitelist`.
    pub fn matches_filter(&self, item_id: &str, components_sig: &str, cfg: CollectorConfig) -> bool {
        if item_id.is_empty() {
            return false;
        }
        if !self.kind.has_filter(cfg) {
            return true;
        }
        for slot in &self.filter {
            let Some(entry) = slot else { continue };
            if entry.item_id == item_id {
                if !self.filter_durability || entry.components_sig == components_sig {
                    return self.filter_whitelist;
                }
            }
        }
        !self.filter_whitelist
    }

    /// Collection volume bounding box matching `AABB.encapsulatingFullBlocks(pos - r, pos + r)`.
    pub fn affected_area(&self, pos: [i32; 3]) -> ([f64; 3], [f64; 3]) {
        let min = [
            f64::from(pos[0] - self.range_x),
            f64::from(pos[1] - self.range_y),
            f64::from(pos[2] - self.range_z),
        ];
        let max = [
            f64::from(pos[0] + self.range_x + 1),
            f64::from(pos[1] + self.range_y + 1),
            f64::from(pos[2] + self.range_z + 1),
        ];
        (min, max)
    }

    /// Pack synced menu data slots `[rangeX, rangeY, rangeZ, flags]`.
    pub fn to_data_slots(&self, cfg: CollectorConfig) -> [i32; DATA_SLOT_COUNT] {
        let mut flags = 0;
        if self.filter_whitelist {
            flags |= FLAG_WHITELIST;
        }
        if self.filter_durability {
            flags |= FLAG_DURABILITY;
        }
        if self.show_area {
            flags |= FLAG_SHOW_AREA;
        }
        if self.kind.has_filter(cfg) {
            flags |= FLAG_HAS_FILTER;
        }
        [self.range_x, self.range_y, self.range_z, flags]
    }

    /// Human-readable one-line status summary for `/itemcollectors info`.
    pub fn summary(&self, pos: [i32; 3], facing: Facing, cfg: CollectorConfig) -> String {
        let mode = if self.filter_whitelist { "whitelist" } else { "blacklist" };
        let filters = self.filter.iter().filter(|s| s.is_some()).count();
        if self.kind.has_filter(cfg) {
            format!(
                "{} @ ({}, {}, {}) facing={} range=({}, {}, {}) max={} mode={} match_data={} show_area={} filters={}/{}",
                self.kind.id(),
                pos[0],
                pos[1],
                pos[2],
                facing.as_str(),
                self.range_x,
                self.range_y,
                self.range_z,
                self.kind.max_range(cfg),
                mode,
                self.filter_durability,
                self.show_area,
                filters,
                FILTER_SLOTS,
            )
        } else {
            format!(
                "{} @ ({}, {}, {}) facing={} range=({}, {}, {}) max={} show_area={}",
                self.kind.id(),
                pos[0],
                pos[1],
                pos[2],
                facing.as_str(),
                self.range_x,
                self.range_y,
                self.range_z,
                self.kind.max_range(cfg),
                self.show_area,
            )
        }
    }
}

/// Checks Forge/NeoForge remote-movement marker tags on dropped item entities:
/// if `PreventRemoteMovement` is present without `AllowMachineRemoteMovement`, do not collect.
pub fn allows_remote_movement(prevent_remote: bool, allow_machine_remote: bool) -> bool {
    !prevent_remote || allow_machine_remote
}

/// Deterministic RGB color (`0x00RRGGBB`) seeded from block position, keeping each collector's
/// area preview visually distinct (analogous to `new Random(pos.hashCode())`).
pub fn area_color(pos: [i32; 3]) -> u32 {
    let mut h = (pos[0] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (pos[1] as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (pos[2] as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    // Keep channels bright enough to stay clearly legible against dark blocks.
    let r = 80 + ((h & 0xFF) as u32 * 175 / 255);
    let g = 80 + (((h >> 8) & 0xFF) as u32 * 175 / 255);
    let b = 80 + (((h >> 16) & 0xFF) as u32 * 175 / 255);
    (r << 16) | (g << 8) | b
}

/// Inflate an AABB symmetrically on every axis (matches `AABB.inflate(0.05)` in renderer).
pub fn inflate_box(min: [f64; 3], max: [f64; 3], amount: f64) -> ([f64; 3], [f64; 3]) {
    (
        [min[0] - amount, min[1] - amount, min[2] - amount],
        [max[0] + amount, max[1] + amount, max[2] + amount],
    )
}

/// The 12 wireframe edges of an axis-aligned box.
pub fn box_edges(min: [f64; 3], max: [f64; 3]) -> [([f64; 3], [f64; 3]); 12] {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    [
        ([x0, y0, z0], [x1, y0, z0]),
        ([x1, y0, z0], [x1, y0, z1]),
        ([x1, y0, z1], [x0, y0, z1]),
        ([x0, y0, z1], [x0, y0, z0]),
        ([x0, y1, z0], [x1, y1, z0]),
        ([x1, y1, z0], [x1, y1, z1]),
        ([x1, y1, z1], [x0, y1, z1]),
        ([x0, y1, z1], [x0, y1, z0]),
        ([x0, y0, z0], [x0, y1, z0]),
        ([x1, y0, z0], [x1, y1, z0]),
        ([x1, y0, z1], [x1, y1, z1]),
        ([x0, y0, z1], [x0, y1, z1]),
    ]
}

/// The 6 faces of an axis-aligned box (counter-clockwise quads).
pub fn box_faces(min: [f64; 3], max: [f64; 3]) -> [[[f64; 3]; 4]; 6] {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    [
        [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], // down
        [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]], // up
        [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]], // north
        [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], // south
        [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], // west
        [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]], // east
    ]
}

/// Parse a boolean argument accepting `true`/`false`/`on`/`off`/`1`/`0`.
pub fn parse_bool(s: &str) -> Option<bool> {
    match s {
        "true" | "on" | "1" | "yes" => Some(true),
        "false" | "off" | "0" | "no" => Some(false),
        _ => None,
    }
}

/// Base 13-box pedestal + crystal cage shape in pixel units (0..16) for `facing=down`,
/// matching `CollectorBlock.SHAPE` in upstream Item Collectors 1.1.10.
pub const BASE_COLLECTOR_BOXES_PX: [[f64; 6]; 13] = [
    [3.0, 0.0, 3.0, 13.0, 1.0, 13.0],
    [5.0, 1.0, 5.0, 11.0, 2.0, 11.0],
    [6.0, 2.0, 6.0, 10.0, 5.0, 10.0],
    [5.0, 5.0, 5.0, 11.0, 6.0, 11.0],
    [5.0, 6.0, 5.0, 6.0, 11.0, 6.0],
    [5.0, 6.0, 10.0, 6.0, 11.0, 11.0],
    [10.0, 6.0, 5.0, 11.0, 11.0, 6.0],
    [10.0, 6.0, 10.0, 11.0, 11.0, 11.0],
    [6.0, 10.0, 5.0, 10.0, 11.0, 6.0],
    [6.0, 10.0, 10.0, 10.0, 11.0, 11.0],
    [5.0, 10.0, 6.0, 6.0, 11.0, 10.0],
    [10.0, 10.0, 6.0, 11.0, 11.0, 10.0],
    [6.0, 6.0, 6.0, 10.0, 10.0, 10.0],
];

/// Rotate a pixel-space AABB `[x0,y0,z0,x1,y1,z1]` from `facing=down` to `facing`,
/// returning block-space coordinates `[0.0, 1.0]`.
pub fn collector_boxes(facing: Facing) -> [[f64; 6]; 13] {
    BASE_COLLECTOR_BOXES_PX.map(|[x0, y0, z0, x1, y1, z1]| {
        let (rx0, ry0, rz0, rx1, ry1, rz1) = match facing {
            Facing::Down => (x0, y0, z0, x1, y1, z1),
            Facing::Up => (x0, 16.0 - y1, z0, x1, 16.0 - y0, z1),
            Facing::North => (x0, z0, y0, x1, z1, y1),
            Facing::South => (x0, z0, 16.0 - y1, x1, z1, 16.0 - y0),
            Facing::West => (y0, x0, z0, y1, x1, z1),
            Facing::East => (16.0 - y1, x0, z0, 16.0 - y0, x1, z1),
        };
        [
            rx0 / 16.0,
            ry0 / 16.0,
            rz0 / 16.0,
            rx1 / 16.0,
            ry1 / 16.0,
            rz1 / 16.0,
        ]
    })
}

/// Extract an item's filter count from a list of slot entries.
pub fn active_filter_count(filter: &[Option<FilterEntry>]) -> usize {
    filter.iter().filter(|e| e.is_some()).count()
}
