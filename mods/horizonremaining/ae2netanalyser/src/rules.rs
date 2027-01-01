//! Pure domain rules for AE2NetworkAnalyzer (zero Horizon types; unit-tested in tests/logic).
//!
//! Matches the semantics, constants, thresholds, and colors of
//! `AE2NetworkAnalyzer-1.21-2.1.5-neoforge.jar` (LGPL-3.0, GlodBlock).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "ae2netanalyser";
/// Item ID for the ME Network Analyzer.
pub const ITEM_NETWORK_ANALYSER: &str = "ae2netanalyser:network_analyser";
/// Item ID for the ME Tick Profiler.
pub const ITEM_TICK_ANALYSER: &str = "ae2netanalyser:tick_analyser";
/// Data component ID storing `AnalyserConfig`.
pub const COMP_ANALYZER_CONFIG: &str = "ae2netanalyser:analyzer_config";
/// Data component ID storing `TickConfig`.
pub const COMP_TICK_CONFIG: &str = "ae2netanalyser:tick_config";
/// Data component ID storing `GlobalPos`.
pub const COMP_GLOBAL_POS: &str = "ae2netanalyser:global_pos";

/// Default node cube scale from `ItemNetworkAnalyzer.<clinit>`.
pub const DEFAULT_NODE_SIZE: f32 = 0.4;
/// Minimum configurable node cube scale (`GuiAnalyser.changeSize`).
pub const MIN_NODE_SIZE: f32 = 0.1;
/// Maximum configurable node cube scale (`GuiAnalyser.changeSize` clamps to `[0.1, 0.9]`).
pub const MAX_NODE_SIZE: f32 = 0.9;

/// Default line width for normal/compressed network links (4:1 ratio with dense links, matching `NetworkRender.drawLink` `0.025` vs `0.1`).
pub const NORMAL_LINK_WIDTH: f32 = 1.5;
/// Default line width for dense network links (4x normal link width).
pub const DENSE_LINK_WIDTH: f32 = 6.0;
/// Profile overlay cube half-extent (`ProfileRender.createVBO`: `CUBE_SIZE = 0.8f`, `drawCube` divides by 2).
pub const PROFILE_BOX_HALF_EXTENT: f64 = 0.4;

/// Default tick profiler duration in seconds (`ItemTickAnalyzer.defaultConfig`).
pub const DEFAULT_PROFILE_DURATION_SECS: u32 = 60;
/// Minimum allowed profiler duration in seconds.
pub const MIN_PROFILE_DURATION_SECS: u32 = 1;
/// Maximum allowed profiler duration in seconds.
pub const MAX_PROFILE_DURATION_SECS: u32 = 600;
/// Ticks per second for deterministic game-tick scheduling.
pub const TICKS_PER_SECOND: i64 = 20;

/// Player tracker resend throttle (`PlayerTracker.needUpdate`: `gameTime - last > 100`).
pub const TRACKER_THROTTLE_TICKS: i64 = 100;

/// Maximum adjacent-block scan radius for the Horizon fallback topology scanner.
pub const FALLBACK_SCAN_MAX_NODES: usize = 256;

/// Tick rate range boundaries in microseconds per tick (`ProfileDataHandler`).
pub const RANGE1_MAX_US: f64 = 5.0;
pub const RANGE2_MAX_US: f64 = 100.0;
pub const RANGE3_MAX_US: f64 = 500.0;

/// Valid namespaced/path identifier check.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// ARGB color with normalized `[0.0, 1.0]` components matching Glodium `ColorData`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorData {
    pub a: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl ColorData {
    /// Construct a new clamped ARGB color.
    pub fn new(a: f32, r: f32, g: f32, b: f32) -> Self {
        Self {
            a: a.clamp(0.0, 1.0),
            r: r.clamp(0.0, 1.0),
            g: g.clamp(0.0, 1.0),
            b: b.clamp(0.0, 1.0),
        }
    }

    /// Construct from packed `0xRRGGBB` hex and alpha.
    pub fn from_rgb_hex(rgb: u32, a: f32) -> Self {
        let r = ((rgb >> 16) & 0xFF) as f32 / 255.0;
        let g = ((rgb >> 8) & 0xFF) as f32 / 255.0;
        let b = (rgb & 0xFF) as f32 / 255.0;
        Self::new(a, r, g, b)
    }

    /// Parse a 6-digit (`rrggbb`, using `default_alpha`) or 8-digit (`aarrggbb`) hex color string (optional leading `#`).
    pub fn parse_hex(s: &str, default_alpha: f32) -> Option<Self> {
        let clean = s.strip_prefix('#').unwrap_or(s);
        if !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        match clean.len() {
            6 => {
                let rgb = u32::from_str_radix(clean, 16).ok()?;
                Some(Self::from_rgb_hex(rgb, default_alpha))
            }
            8 => {
                let argb = u32::from_str_radix(clean, 16).ok()?;
                let a = ((argb >> 24) & 0xFF) as f32 / 255.0;
                let rgb = argb & 0x00FF_FFFF;
                Some(Self::from_rgb_hex(rgb, a))
            }
            _ => None,
        }
    }

    /// Pack into `0xAARRGGBB`.
    pub fn to_argb_u32(self) -> u32 {
        let a = (self.a.clamp(0.0, 1.0) * 255.0).round() as u32;
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u32;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u32;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u32;
        (a << 24) | (r << 16) | (g << 8) | b
    }

    /// Format as lowercase `#rrggbb`.
    pub fn to_rgb_hex_string(self) -> String {
        let rgb = self.to_argb_u32() & 0x00FF_FFFF;
        format!("#{rgb:06x}")
    }
}

/// Overlay display mode mirroring `com.glodblock.github.ae2netanalyser.common.me.AnalyserMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[repr(u8)]
pub enum AnalyserMode {
    #[default]
    Full = 0,
    Nodes = 1,
    Channels = 2,
    NoNum = 3,
    P2p = 4,
}

impl AnalyserMode {
    pub const ALL: [AnalyserMode; 5] = [
        Self::Full,
        Self::Nodes,
        Self::Channels,
        Self::NoNum,
        Self::P2p,
    ];

    pub fn by_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or(Self::Full)
    }

    pub fn next(self) -> Self {
        Self::by_index((self as usize + 1) % Self::ALL.len())
    }

    pub fn serialized_name(self) -> &'static str {
        match self {
            Self::Full => "FULL",
            Self::Nodes => "NODES",
            Self::Channels => "CHANNELS",
            Self::NoNum => "NONUM",
            Self::P2p => "P2P",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Full => "Full",
            Self::Nodes => "Nodes",
            Self::Channels => "Links",
            Self::NoNum => "No Number",
            Self::P2p => "P2P",
        }
    }

    pub fn lang_key(self) -> &'static str {
        match self {
            Self::Full => "gui.ae2netanalyser.network_analyser.mode.FULL",
            Self::Nodes => "gui.ae2netanalyser.network_analyser.mode.NODES",
            Self::Channels => "gui.ae2netanalyser.network_analyser.mode.CHANNELS",
            Self::NoNum => "gui.ae2netanalyser.network_analyser.mode.NONUM",
            Self::P2p => "gui.ae2netanalyser.network_analyser.mode.P2P",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "full" | "0" => Some(Self::Full),
            "nodes" | "node" | "1" => Some(Self::Nodes),
            "channels" | "links" | "link" | "2" => Some(Self::Channels),
            "nonum" | "no_num" | "nonumber" | "3" => Some(Self::NoNum),
            "p2p" | "4" => Some(Self::P2p),
            _ => None,
        }
    }

    pub fn show_nodes(self) -> bool {
        matches!(self, Self::Full | Self::Nodes | Self::NoNum)
    }

    pub fn show_links(self) -> bool {
        matches!(self, Self::Full | Self::Channels | Self::NoNum | Self::P2p)
    }

    /// Channel numbers are drawn only in `AnalyserMode::Full` (matches `NetworkRender.tick`).
    pub fn show_channel_numbers(self) -> bool {
        matches!(self, Self::Full)
    }

    pub fn only_p2p(self) -> bool {
        matches!(self, Self::P2p)
    }
}

/// AE2 channel mode representation matching `en_us.json` keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ChannelMode {
    Infinite,
    #[default]
    Default,
    X2,
    X3,
    X4,
}

impl ChannelMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "infinite" | "inf" => Some(Self::Infinite),
            "default" | "x1" | "1" => Some(Self::Default),
            "x2" | "2" => Some(Self::X2),
            "x3" | "3" => Some(Self::X3),
            "x4" | "4" => Some(Self::X4),
            _ => None,
        }
    }

    pub fn serialized_name(self) -> &'static str {
        match self {
            Self::Infinite => "INFINITE",
            Self::Default => "DEFAULT",
            Self::X2 => "X2",
            Self::X3 => "X3",
            Self::X4 => "X4",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Infinite => "Channel Mode: Infinite Channel",
            Self::Default => "Channel Mode: Default",
            Self::X2 => "Channel Mode: x2 Channels",
            Self::X3 => "Channel Mode: x3 Channels",
            Self::X4 => "Channel Mode: x4 Channels",
        }
    }

    pub fn max_normal_channels(self) -> Option<u16> {
        match self {
            Self::Infinite => None,
            Self::Default => Some(8),
            Self::X2 => Some(16),
            Self::X3 => Some(24),
            Self::X4 => Some(32),
        }
    }

    pub fn max_dense_channels(self) -> Option<u16> {
        match self {
            Self::Infinite => None,
            Self::Default => Some(32),
            Self::X2 => Some(64),
            Self::X3 => Some(96),
            Self::X4 => Some(128),
        }
    }

    pub fn show_numbers(self) -> bool {
        !matches!(self, Self::Infinite)
    }
}

/// Node classification mirroring `com.glodblock.github.ae2netanalyser.common.me.netdata.NodeFlag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum NodeFlag {
    Normal = 0,
    Dense = 1,
    Missing = 2,
}

impl NodeFlag {
    pub const ALL: [NodeFlag; 3] = [Self::Normal, Self::Dense, Self::Missing];

    pub fn by_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    pub fn serialized_name(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Dense => "DENSE",
            Self::Missing => "MISSING",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "normal" => Some(Self::Normal),
            "dense" => Some(Self::Dense),
            "missing" | "offline" => Some(Self::Missing),
            _ => None,
        }
    }

    /// Default color verbatim from `ItemNetworkAnalyzer.<clinit>`.
    pub fn default_color(self) -> ColorData {
        match self {
            Self::Normal => ColorData::new(0.8, 0.0, 0.0, 1.0),  // Blue
            Self::Dense => ColorData::new(0.8, 1.0, 1.0, 0.0),   // Yellow
            Self::Missing => ColorData::new(0.8, 1.0, 0.0, 0.0), // Red
        }
    }
}

/// Link classification mirroring `com.glodblock.github.ae2netanalyser.common.me.netdata.LinkFlag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum LinkFlag {
    Normal = 0,
    Dense = 1,
    Compressed = 2,
}

impl LinkFlag {
    pub const ALL: [LinkFlag; 3] = [Self::Normal, Self::Dense, Self::Compressed];

    pub fn by_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    pub fn serialized_name(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Dense => "DENSE",
            Self::Compressed => "COMPRESSED",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "normal" => Some(Self::Normal),
            "dense" => Some(Self::Dense),
            "compressed" | "p2p" => Some(Self::Compressed),
            _ => None,
        }
    }

    /// Default color verbatim from `ItemNetworkAnalyzer.<clinit>`.
    pub fn default_color(self) -> ColorData {
        match self {
            Self::Normal => ColorData::new(0.8, 0.0, 0.0, 1.0),     // Blue
            Self::Dense => ColorData::new(0.8, 1.0, 1.0, 0.0),      // Yellow
            Self::Compressed => ColorData::new(0.8, 1.0, 0.0, 1.0), // Pink / Magenta
        }
    }
}

/// Tagged flag matching `FlagType.CODEC` bit-packing `(ordinal << 2) | type_ordinal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NetFlag {
    Link(LinkFlag),
    Node(NodeFlag),
}

impl NetFlag {
    /// Encode as `(ordinal << 2) | kind` (link=0, node=1) matching Java `FlagType`.
    pub fn encode(self) -> i32 {
        match self {
            Self::Link(f) => ((f as i32) << 2) | 0,
            Self::Node(f) => ((f as i32) << 2) | 1,
        }
    }

    /// Decode bit-packed flag from Java `FlagType.CODEC`.
    pub fn decode(raw: i32) -> Option<Self> {
        let kind = raw.rem_euclid(4);
        let ord = raw >> 2;
        if ord < 0 {
            return None;
        }
        let ord = ord as usize;
        match kind {
            0 => LinkFlag::by_index(ord).map(Self::Link),
            1 => NodeFlag::by_index(ord).map(Self::Node),
            _ => None,
        }
    }
}

/// Analyzer configuration mirroring `ItemNetworkAnalyzer.AnalyserConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct AnalyserConfig {
    pub mode: AnalyserMode,
    pub node_size: f32,
    pub node_colors: BTreeMap<NodeFlag, ColorData>,
    pub link_colors: BTreeMap<LinkFlag, ColorData>,
}

impl Default for AnalyserConfig {
    fn default() -> Self {
        let mut node_colors = BTreeMap::new();
        for flag in NodeFlag::ALL {
            node_colors.insert(flag, flag.default_color());
        }
        let mut link_colors = BTreeMap::new();
        for flag in LinkFlag::ALL {
            link_colors.insert(flag, flag.default_color());
        }
        Self {
            mode: AnalyserMode::Full,
            node_size: DEFAULT_NODE_SIZE,
            node_colors,
            link_colors,
        }
    }
}

impl AnalyserConfig {
    pub fn set_node_size(&mut self, size: f32) -> f32 {
        let clamped = if size.is_finite() {
            size.clamp(MIN_NODE_SIZE, MAX_NODE_SIZE)
        } else {
            DEFAULT_NODE_SIZE
        };
        self.node_size = clamped;
        clamped
    }

    pub fn reset_colors(&mut self) {
        self.node_colors.clear();
        for flag in NodeFlag::ALL {
            self.node_colors.insert(flag, flag.default_color());
        }
        self.link_colors.clear();
        for flag in LinkFlag::ALL {
            self.link_colors.insert(flag, flag.default_color());
        }
    }

    pub fn color_for_node(&self, flag: NodeFlag) -> ColorData {
        self.node_colors
            .get(&flag)
            .copied()
            .unwrap_or_else(|| flag.default_color())
    }

    pub fn color_for_link(&self, flag: LinkFlag) -> ColorData {
        self.link_colors
            .get(&flag)
            .copied()
            .unwrap_or_else(|| flag.default_color())
    }

    pub fn set_node_color(&mut self, flag: NodeFlag, color: ColorData) {
        self.node_colors.insert(flag, color);
    }

    pub fn set_link_color(&mut self, flag: LinkFlag, color: ColorData) {
        self.link_colors.insert(flag, color);
    }

    pub fn should_draw_node(&self, _flag: NodeFlag) -> bool {
        self.mode.show_nodes()
    }

    pub fn should_draw_link(&self, flag: LinkFlag) -> bool {
        if !self.mode.show_links() {
            return false;
        }
        if self.mode.only_p2p() {
            return flag == LinkFlag::Compressed;
        }
        true
    }
}

/// Tick profiler configuration mirroring `ItemTickAnalyzer.TickConfig`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickConfig {
    pub duration_secs: u32,
    pub op1: bool, // < 5 us/tick
    pub op2: bool, // 5..100 us/tick
    pub op3: bool, // 100..500 us/tick
    pub op4: bool, // >= 500 us/tick
}

impl Default for TickConfig {
    fn default() -> Self {
        Self {
            duration_secs: DEFAULT_PROFILE_DURATION_SECS,
            op1: true,
            op2: true,
            op3: true,
            op4: true,
        }
    }
}

impl TickConfig {
    pub fn set_duration(&mut self, secs: u32) -> u32 {
        let clamped = secs.clamp(MIN_PROFILE_DURATION_SECS, MAX_PROFILE_DURATION_SECS);
        self.duration_secs = clamped;
        clamped
    }

    pub fn set_range(&mut self, range: u8, enabled: bool) -> bool {
        match range {
            1 => self.op1 = enabled,
            2 => self.op2 = enabled,
            3 => self.op3 = enabled,
            4 => self.op4 = enabled,
            _ => return false,
        }
        true
    }

    /// Filter predicate mirroring `ProfileDataHandler.lambda$renderFilter$0`.
    pub fn matches_rate(self, us_per_tick: f64) -> bool {
        if !us_per_tick.is_finite() {
            return false;
        }
        if self.op1 && us_per_tick < RANGE1_MAX_US {
            return true;
        }
        if self.op2 && us_per_tick >= RANGE1_MAX_US && us_per_tick < RANGE2_MAX_US {
            return true;
        }
        if self.op3 && us_per_tick >= RANGE2_MAX_US && us_per_tick < RANGE3_MAX_US {
            return true;
        }
        if self.op4 && us_per_tick >= RANGE3_MAX_US {
            return true;
        }
        false
    }

    pub fn range_summary(self) -> String {
        let flag = |on: bool| if on { "ON" } else { "OFF" };
        format!(
            "<5us:{} 5-100us:{} 100-500us:{} >500us:{}",
            flag(self.op1),
            flag(self.op2),
            flag(self.op3),
            flag(self.op4)
        )
    }
}

/// Dimension-qualified block position mirroring Minecraft `GlobalPos`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GlobalPos {
    pub dimension: String,
    pub pos: [i32; 3],
}

impl GlobalPos {
    pub fn new(dimension: impl Into<String>, pos: [i32; 3]) -> Self {
        Self {
            dimension: dimension.into(),
            pos,
        }
    }
}

/// Network graph node mirroring `NetworkData.ANode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ANode {
    pub pos: [i32; 3],
    pub flag: NodeFlag,
}

/// Network graph link mirroring `NetworkData.ALink`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ALink {
    pub a: [i32; 3],
    pub b: [i32; 3],
    pub channels: u16,
    pub flag: LinkFlag,
}

/// Classify a node matching `ItemNetworkAnalyzer.wrapGridNode`.
pub fn classify_node(has_channel: bool, is_dense_capacity: bool) -> NodeFlag {
    if !has_channel {
        NodeFlag::Missing
    } else if is_dense_capacity {
        NodeFlag::Dense
    } else {
        NodeFlag::Normal
    }
}

/// Classify a link matching `ItemNetworkAnalyzer.useOn`.
pub fn classify_link(a_dense: bool, b_dense: bool, is_compressed: bool) -> LinkFlag {
    if is_compressed {
        LinkFlag::Compressed
    } else if a_dense && b_dense {
        LinkFlag::Dense
    } else {
        LinkFlag::Normal
    }
}

/// Network analysis snapshot mirroring `NetworkData`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct NetworkData {
    pub nodes: Vec<ANode>,
    pub links: Vec<ALink>,
    pub is_corrupt: bool,
}

impl NetworkData {
    pub fn new(nodes: Vec<ANode>, links: Vec<ALink>) -> Self {
        Self {
            nodes,
            links,
            is_corrupt: false,
        }
    }

    pub fn corrupt() -> Self {
        Self {
            nodes: Vec::new(),
            links: Vec::new(),
            is_corrupt: true,
        }
    }

    pub fn count_node(&self, flag: NodeFlag) -> usize {
        if self.is_corrupt {
            return 0;
        }
        self.nodes.iter().filter(|n| n.flag == flag).count()
    }

    pub fn summary_lines(&self) -> [String; 3] {
        [
            format!("Normal Nodes: {}", self.count_node(NodeFlag::Normal)),
            format!("Dense Nodes: {}", self.count_node(NodeFlag::Dense)),
            format!("Offline Nodes: {}", self.count_node(NodeFlag::Missing)),
        ]
    }
}

/// Classify a block ID for the Horizon adjacent-block fallback scanner (used when AE2's
/// native `IGridNode` API is not yet loaded). Returns `Some((NodeFlag, is_dense))` for
/// AE2-namespace cable/device blocks, or `None` for non-AE2 blocks.
pub fn classify_block_id(block_id: &str) -> Option<(NodeFlag, bool)> {
    let path = block_id.strip_prefix("ae2:")?;
    if path == "air" || path == "fluix_block" || path == "quartz_block" || path.contains("ore") {
        return None;
    }
    let is_dense = path.contains("dense") || path == "controller";
    let is_node_like = path.contains("cable")
        || path.contains("controller")
        || path.contains("drive")
        || path.contains("interface")
        || path.contains("terminal")
        || path.contains("crafting")
        || path.contains("assembler")
        || path.contains("bus")
        || path.contains("chest")
        || path.contains("charger")
        || path.contains("inscriber")
        || path.contains("energy")
        || path.contains("quantum")
        || path.contains("wireless")
        || path.contains("p2p")
        || path.contains("io_port")
        || path.contains("cell_workbench")
        || path.contains("spatial")
        || path.contains("pattern");
    if !is_node_like {
        return None;
    }
    Some((classify_node(true, is_dense), is_dense))
}

/// Build a deterministic `NetworkData` snapshot by BFS over adjacent AE2 blocks starting at `origin`.
pub fn build_network_data_from_scan<F>(
    origin: [i32; 3],
    max_nodes: usize,
    mut block_at: F,
) -> NetworkData
where
    F: FnMut([i32; 3]) -> Option<String>,
{
    let Some(start_id) = block_at(origin) else {
        return NetworkData::default();
    };
    let Some((start_flag, start_dense)) = classify_block_id(&start_id) else {
        return NetworkData::default();
    };

    const DIRS: [[i32; 3]; 6] = [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ];

    let mut visited: BTreeMap<[i32; 3], (NodeFlag, bool, bool)> = BTreeMap::new();
    let mut queue = VecDeque::new();
    let start_p2p = start_id.contains("p2p");
    visited.insert(origin, (start_flag, start_dense, start_p2p));
    queue.push_back(origin);

    let mut edge_set: BTreeSet<([i32; 3], [i32; 3])> = BTreeSet::new();
    let cap = max_nodes.max(1);

    while let Some(cur) = queue.pop_front() {
        for d in DIRS {
            let next = [cur[0] + d[0], cur[1] + d[1], cur[2] + d[2]];
            if let Some(existing) = visited.get(&next) {
                let _ = existing;
                let pair = if cur < next { (cur, next) } else { (next, cur) };
                edge_set.insert(pair);
                continue;
            }
            if visited.len() >= cap {
                continue;
            }
            let Some(id) = block_at(next) else { continue };
            let Some((flag, dense)) = classify_block_id(&id) else {
                continue;
            };
            let is_p2p = id.contains("p2p");
            visited.insert(next, (flag, dense, is_p2p));
            let pair = if cur < next { (cur, next) } else { (next, cur) };
            edge_set.insert(pair);
            queue.push_back(next);
        }
    }

    let nodes: Vec<ANode> = visited
        .iter()
        .map(|(&pos, &(flag, _, _))| ANode { pos, flag })
        .collect();
    let links: Vec<ALink> = edge_set
        .into_iter()
        .map(|(a, b)| {
            let (_, a_dense, a_p2p) = visited[&a];
            let (_, b_dense, b_p2p) = visited[&b];
            ALink {
                a,
                b,
                channels: 0,
                flag: classify_link(a_dense, b_dense, a_p2p && b_p2p),
            }
        })
        .collect();
    NetworkData::new(nodes, links)
}

/// Per-node tick accumulator mirroring `GridTickProfiler`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct GridTickProfiler {
    nanoseconds: u64,
    ticks: u64,
}

impl GridTickProfiler {
    pub fn start(&mut self) {
        self.nanoseconds = 0;
        self.ticks = 0;
    }

    pub fn update(&mut self, ticks: u64, nanoseconds: u64) {
        self.ticks = self.ticks.saturating_add(ticks);
        self.nanoseconds = self.nanoseconds.saturating_add(nanoseconds);
    }

    /// Average nanoseconds per tick (`0.0` when no ticks were recorded).
    pub fn rate_ns(&self) -> f64 {
        if self.ticks == 0 {
            0.0
        } else {
            self.nanoseconds as f64 / self.ticks as f64
        }
    }

    /// Average microseconds per tick (`ProfilerJob.generateData`: `rate / 1000.0`).
    pub fn rate_us(&self) -> f64 {
        self.rate_ns() / 1000.0
    }
}

/// Single profiled block entry mirroring `ProfileData.ATick`.
#[derive(Clone, Debug, PartialEq)]
pub struct ATick {
    pub pos: GlobalPos,
    pub us_per_tick: f64,
}

/// Profile snapshot mirroring `ProfileData`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProfileData {
    pub ticks: Vec<ATick>,
    pub is_corrupt: bool,
}

impl ProfileData {
    pub fn new(ticks: Vec<ATick>) -> Self {
        Self {
            ticks,
            is_corrupt: false,
        }
    }

    pub fn corrupt() -> Self {
        Self {
            ticks: Vec::new(),
            is_corrupt: true,
        }
    }

    /// Exact color curve from `ProfileData.getColor(double)`.
    pub fn get_color(us_per_tick: f64) -> ColorData {
        let t = (us_per_tick / 100.0).clamp(0.0, 1.0) as f32;
        let a = f64::from(t).clamp(0.07, 0.7) as f32;
        ColorData::new(a, t, 1.0 - t, 0.0)
    }

    /// Format rate string in µs/tick for HUD/world text/chat.
    pub fn format_rate(us_per_tick: f64) -> String {
        if us_per_tick >= 100.0 {
            format!("{us_per_tick:.0}μs/t")
        } else if us_per_tick >= 10.0 {
            format!("{us_per_tick:.1}μs/t")
        } else {
            format!("{us_per_tick:.2}μs/t")
        }
    }

    /// Return entries sorted hottest-first (descending `us_per_tick`).
    pub fn sorted_hottest(&self) -> Vec<&ATick> {
        let mut out: Vec<&ATick> = self.ticks.iter().collect();
        out.sort_by(|a, b| {
            b.us_per_tick
                .partial_cmp(&a.us_per_tick)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        out
    }
}

/// Active deterministic tick-based profiler job mirroring `ProfilerJob`.
#[derive(Clone, Debug)]
pub struct ProfilerJob {
    pub started_at_tick: i64,
    pub waiting_ticks: i64,
    results: BTreeMap<GlobalPos, GridTickProfiler>,
}

impl ProfilerJob {
    pub fn new(started_at_tick: i64, duration_secs: u32) -> Self {
        let secs = duration_secs.clamp(MIN_PROFILE_DURATION_SECS, MAX_PROFILE_DURATION_SECS);
        Self {
            started_at_tick,
            waiting_ticks: i64::from(secs) * TICKS_PER_SECOND,
            results: BTreeMap::new(),
        }
    }

    pub fn tick(&mut self, pos: GlobalPos, ticks: u64, nanoseconds: u64) {
        self.results.entry(pos).or_default().update(ticks, nanoseconds);
    }

    pub fn is_finished(&self, now_tick: i64) -> bool {
        now_tick.saturating_sub(self.started_at_tick) >= self.waiting_ticks
    }

    pub fn remaining_ticks(&self, now_tick: i64) -> i64 {
        (self.waiting_ticks - now_tick.saturating_sub(self.started_at_tick)).max(0)
    }

    pub fn generate_data(&self) -> ProfileData {
        let ticks = self
            .results
            .iter()
            .map(|(pos, prof)| ATick {
                pos: pos.clone(),
                us_per_tick: prof.rate_us(),
            })
            .collect();
        ProfileData::new(ticks)
    }
}

/// Request response code mirroring `RequestBox.RespondCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RespondCode {
    Ok,
    Wait,
    Deny,
}

/// Server-side profiler request coordinator mirroring `RequestBox`.
#[derive(Clone, Debug, Default)]
pub struct RequestBox {
    waiting: BTreeMap<u128, ProfilerJob>,
}

impl RequestBox {
    pub fn clear(&mut self) {
        self.waiting.clear();
    }

    pub fn remove_player(&mut self, player: u128) {
        self.waiting.remove(&player);
    }

    pub fn has_job(&self) -> bool {
        !self.waiting.is_empty()
    }

    pub fn has_player_job(&self, player: u128) -> bool {
        self.waiting.contains_key(&player)
    }

    pub fn active_remaining_ticks(&self, player: u128, now_tick: i64) -> Option<i64> {
        self.waiting.get(&player).map(|j| j.remaining_ticks(now_tick))
    }

    pub fn request_profile(
        &mut self,
        player: u128,
        duration_secs: u32,
        has_permission: bool,
        now_tick: i64,
    ) -> RespondCode {
        if self.waiting.contains_key(&player) {
            return RespondCode::Wait;
        }
        if !has_permission {
            return RespondCode::Deny;
        }
        self.waiting
            .insert(player, ProfilerJob::new(now_tick, duration_secs));
        RespondCode::Ok
    }

    pub fn cancel_profile(&mut self, player: u128) -> bool {
        self.waiting.remove(&player).is_some()
    }

    pub fn accept_tick(&mut self, pos: GlobalPos, ticks: u64, nanoseconds: u64) {
        for job in self.waiting.values_mut() {
            job.tick(pos.clone(), ticks, nanoseconds);
        }
    }

    pub fn poll_finished(&mut self, now_tick: i64) -> Vec<(u128, ProfileData)> {
        let done: Vec<u128> = self
            .waiting
            .iter()
            .filter(|(_, job)| job.is_finished(now_tick))
            .map(|(&player, _)| player)
            .collect();
        let mut finished = Vec::with_capacity(done.len());
        for player in done {
            if let Some(job) = self.waiting.remove(&player) {
                finished.push((player, job.generate_data()));
            }
        }
        finished
    }
}

/// Throttle tracker entry mirroring `PlayerTracker.Tracker`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TrackerEntry {
    pos: GlobalPos,
    time: i64,
}

/// Per-player update throttle mirroring `PlayerTracker`.
#[derive(Clone, Debug, Default)]
pub struct PlayerTracker {
    trackers: BTreeMap<u128, TrackerEntry>,
}

impl PlayerTracker {
    pub fn clear(&mut self) {
        self.trackers.clear();
    }

    pub fn remove(&mut self, player: u128) {
        self.trackers.remove(&player);
    }

    /// Returns `true` if `player` has no prior record, targeted a different `GlobalPos`,
    /// or more than `TRACKER_THROTTLE_TICKS` (100 ticks) have elapsed since last scan.
    pub fn need_update(&mut self, player: u128, pos: GlobalPos, now_tick: i64) -> bool {
        let should = match self.trackers.get(&player) {
            None => true,
            Some(entry) => {
                entry.pos != pos || now_tick.saturating_sub(entry.time) > TRACKER_THROTTLE_TICKS
            }
        };
        if should {
            self.trackers.insert(player, TrackerEntry { pos, time: now_tick });
        }
        should
    }
}

/// Pure render-element descriptors derived from `NetworkData`/`ProfileData` and configs.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayBox {
    pub center: [f64; 3],
    pub half_extent: f64,
    pub argb: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OverlayLine {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub argb: u32,
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OverlayLabel {
    pub at: [f64; 3],
    pub text: String,
    pub argb: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OverlayPlan {
    pub boxes: Vec<OverlayBox>,
    pub lines: Vec<OverlayLine>,
    pub labels: Vec<OverlayLabel>,
}

/// Build pure overlay geometry for `NetworkData` under `AnalyserConfig` and `ChannelMode`.
pub fn build_network_overlay(
    data: &NetworkData,
    cfg: &AnalyserConfig,
    channel_mode: ChannelMode,
) -> OverlayPlan {
    let mut plan = OverlayPlan::default();
    if data.is_corrupt {
        return plan;
    }
    let half = f64::from(cfg.node_size.clamp(MIN_NODE_SIZE, MAX_NODE_SIZE)) * 0.5;
    if cfg.mode.show_nodes() {
        for node in &data.nodes {
            if cfg.should_draw_node(node.flag) {
                plan.boxes.push(OverlayBox {
                    center: [
                        f64::from(node.pos[0]) + 0.5,
                        f64::from(node.pos[1]) + 0.5,
                        f64::from(node.pos[2]) + 0.5,
                    ],
                    half_extent: half,
                    argb: cfg.color_for_node(node.flag).to_argb_u32(),
                });
            }
        }
    }
    if cfg.mode.show_links() {
        let show_nums = cfg.mode.show_channel_numbers() && channel_mode.show_numbers();
        for link in &data.links {
            if !cfg.should_draw_link(link.flag) {
                continue;
            }
            let from = [
                f64::from(link.a[0]) + 0.5,
                f64::from(link.a[1]) + 0.5,
                f64::from(link.a[2]) + 0.5,
            ];
            let to = [
                f64::from(link.b[0]) + 0.5,
                f64::from(link.b[1]) + 0.5,
                f64::from(link.b[2]) + 0.5,
            ];
            let width = if link.flag == LinkFlag::Dense {
                DENSE_LINK_WIDTH
            } else {
                NORMAL_LINK_WIDTH
            };
            plan.lines.push(OverlayLine {
                from,
                to,
                argb: cfg.color_for_link(link.flag).to_argb_u32(),
                width,
            });
            if show_nums && link.channels > 0 {
                plan.labels.push(OverlayLabel {
                    at: [
                        (from[0] + to[0]) * 0.5,
                        (from[1] + to[1]) * 0.5 + 0.15,
                        (from[2] + to[2]) * 0.5,
                    ],
                    text: link.channels.to_string(),
                    argb: 0xFFFF_FFFF,
                });
            }
        }
    }
    plan
}

/// Build pure overlay labels and boxes for `ProfileData` under `TickConfig` in `dimension`.
pub fn build_profile_overlay(
    data: &ProfileData,
    cfg: TickConfig,
    dimension: &str,
) -> OverlayPlan {
    let mut plan = OverlayPlan::default();
    if data.is_corrupt {
        return plan;
    }
    for tick in &data.ticks {
        if tick.pos.dimension != dimension {
            continue;
        }
        if !cfg.matches_rate(tick.us_per_tick) {
            continue;
        }
        let color = ProfileData::get_color(tick.us_per_tick).to_argb_u32();
        let center = [
            f64::from(tick.pos.pos[0]) + 0.5,
            f64::from(tick.pos.pos[1]) + 0.5,
            f64::from(tick.pos.pos[2]) + 0.5,
        ];
        plan.boxes.push(OverlayBox {
            center,
            half_extent: PROFILE_BOX_HALF_EXTENT,
            argb: color,
        });
        plan.labels.push(OverlayLabel {
            at: [center[0], center[1] + 0.65, center[2]],
            text: ProfileData::format_rate(tick.us_per_tick),
            argb: (color & 0x00FF_FFFF) | 0xFF00_0000,
        });
    }
    plan
}

/// Parse user-visible command messages matching `assets/ae2netanalyser/lang/en_us.json`.
pub fn respond_code_message(code: RespondCode, duration_secs: u32) -> String {
    match code {
        RespondCode::Ok => format!("Run profile for {duration_secs} seconds."),
        RespondCode::Wait => "You have sent the profile request, Please wait it done.".into(),
        RespondCode::Deny => "You don't have permissions to profile in this server.".into(),
    }
}
