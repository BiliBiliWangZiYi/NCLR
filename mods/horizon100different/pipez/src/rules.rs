//! Pure domain rules for Pipez (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Matches ATM10 Aeronautics `pipez-neoforge-1.21.1-1.2.31` transfer rates,
//! upgrade capability gating, redstone modes, distribution strategies,
//! filter matching, wrench transitions, and BFS network routing.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "pipez";

// Block IDs
pub const ITEM_PIPE: &str = "pipez:item_pipe";
pub const FLUID_PIPE: &str = "pipez:fluid_pipe";
pub const ENERGY_PIPE: &str = "pipez:energy_pipe";
pub const GAS_PIPE: &str = "pipez:gas_pipe";
pub const UNIVERSAL_PIPE: &str = "pipez:universal_pipe";

pub const PIPE_BLOCKS: [&str; 5] = [
    ITEM_PIPE,
    FLUID_PIPE,
    ENERGY_PIPE,
    GAS_PIPE,
    UNIVERSAL_PIPE,
];

// Item IDs
pub const BASIC_UPGRADE: &str = "pipez:basic_upgrade";
pub const IMPROVED_UPGRADE: &str = "pipez:improved_upgrade";
pub const ADVANCED_UPGRADE: &str = "pipez:advanced_upgrade";
pub const ULTIMATE_UPGRADE: &str = "pipez:ultimate_upgrade";
pub const INFINITY_UPGRADE: &str = "pipez:infinity_upgrade";
pub const WRENCH: &str = "pipez:wrench";
pub const FILTER_DESTINATION_TOOL: &str = "pipez:filter_destination_tool";

pub const UPGRADE_ITEMS: [&str; 5] = [
    BASIC_UPGRADE,
    IMPROVED_UPGRADE,
    ADVANCED_UPGRADE,
    ULTIMATE_UPGRADE,
    INFINITY_UPGRADE,
];

/// Validate a Horizon resource identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Cardinal directions in Minecraft's `Direction.get3DDataValue()` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Dir {
    Down = 0,
    Up = 1,
    North = 2,
    South = 3,
    West = 4,
    East = 5,
}

impl Dir {
    pub const ALL: [Dir; 6] = [
        Dir::Down,
        Dir::Up,
        Dir::North,
        Dir::South,
        Dir::West,
        Dir::East,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(i: usize) -> Option<Dir> {
        match i {
            0 => Some(Dir::Down),
            1 => Some(Dir::Up),
            2 => Some(Dir::North),
            3 => Some(Dir::South),
            4 => Some(Dir::West),
            5 => Some(Dir::East),
            _ => None,
        }
    }

    pub const fn offset(self) -> [i32; 3] {
        match self {
            Dir::Down => [0, -1, 0],
            Dir::Up => [0, 1, 0],
            Dir::North => [0, 0, -1],
            Dir::South => [0, 0, 1],
            Dir::West => [-1, 0, 0],
            Dir::East => [1, 0, 0],
        }
    }

    pub const fn opposite(self) -> Dir {
        match self {
            Dir::Down => Dir::Up,
            Dir::Up => Dir::Down,
            Dir::North => Dir::South,
            Dir::South => Dir::North,
            Dir::West => Dir::East,
            Dir::East => Dir::West,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Dir::Down => "down",
            Dir::Up => "up",
            Dir::North => "north",
            Dir::South => "south",
            Dir::West => "west",
            Dir::East => "east",
        }
    }

    pub fn parse(s: &str) -> Option<Dir> {
        match s.to_ascii_lowercase().as_str() {
            "down" | "d" => Some(Dir::Down),
            "up" | "u" => Some(Dir::Up),
            "north" | "n" => Some(Dir::North),
            "south" | "s" => Some(Dir::South),
            "west" | "w" => Some(Dir::West),
            "east" | "e" => Some(Dir::East),
            _ => None,
        }
    }

    pub const fn step(self, pos: [i32; 3]) -> [i32; 3] {
        let o = self.offset();
        [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]]
    }
}

/// Pipe transfer media supported by Pipez.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum PipeKind {
    Item = 0,
    Fluid = 1,
    Energy = 2,
    Gas = 3,
}

impl PipeKind {
    pub const ALL: [PipeKind; 4] = [
        PipeKind::Item,
        PipeKind::Fluid,
        PipeKind::Energy,
        PipeKind::Gas,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn name(self) -> &'static str {
        match self {
            PipeKind::Item => "item",
            PipeKind::Fluid => "fluid",
            PipeKind::Energy => "energy",
            PipeKind::Gas => "gas",
        }
    }

    pub fn parse(s: &str) -> Option<PipeKind> {
        let raw = s.strip_prefix("pipez:").unwrap_or(s);
        match raw.to_ascii_lowercase().as_str() {
            "item" | "item_pipe" => Some(PipeKind::Item),
            "fluid" | "fluid_pipe" => Some(PipeKind::Fluid),
            "energy" | "energy_pipe" => Some(PipeKind::Energy),
            "gas" | "gas_pipe" => Some(PipeKind::Gas),
            _ => None,
        }
    }

    /// Default distribution strategy (`ItemPipeType` uses `NEAREST`; others use `ROUND_ROBIN`).
    pub const fn default_distribution(self) -> Distribution {
        match self {
            PipeKind::Item => Distribution::Nearest,
            PipeKind::Fluid | PipeKind::Energy | PipeKind::Gas => Distribution::RoundRobin,
        }
    }

    /// Pipe types carried by a given Pipez block ID.
    pub fn for_block(block_id: &str) -> &'static [PipeKind] {
        match block_id {
            ITEM_PIPE => &[PipeKind::Item],
            FLUID_PIPE => &[PipeKind::Fluid],
            ENERGY_PIPE => &[PipeKind::Energy],
            GAS_PIPE => &[PipeKind::Gas],
            UNIVERSAL_PIPE => &[
                PipeKind::Item,
                PipeKind::Fluid,
                PipeKind::Energy,
                PipeKind::Gas,
            ],
            _ => &[],
        }
    }

    /// Whether a block ID carries this pipe kind.
    pub fn block_accepts(block_id: &str, kind: PipeKind) -> bool {
        Self::for_block(block_id).contains(&kind)
    }

    /// Whether two pipe blocks can connect structurally.
    pub fn blocks_can_connect(a: &str, b: &str) -> bool {
        if !PIPE_BLOCKS.contains(&a) || !PIPE_BLOCKS.contains(&b) {
            return false;
        }
        a == b || a == UNIVERSAL_PIPE || b == UNIVERSAL_PIPE
    }

    /// Item transfer tick interval (ticks between transfers). Non-item pipes always run every tick.
    pub const fn speed(self, upgrade: Option<Upgrade>) -> u32 {
        match self {
            PipeKind::Item => match upgrade {
                None => 20,
                Some(Upgrade::Basic) => 15,
                Some(Upgrade::Improved) => 10,
                Some(Upgrade::Advanced) => 5,
                Some(Upgrade::Ultimate) => 1,
                Some(Upgrade::Infinity) => 1,
            },
            PipeKind::Fluid | PipeKind::Energy | PipeKind::Gas => 1,
        }
    }

    /// Amount transferred per cycle (items, mB, FE, or gas mB).
    /// Matches `ServerConfig.java` defaults in `pipez-neoforge-1.21.1-1.2.31`.
    pub const fn rate(self, upgrade: Option<Upgrade>) -> u32 {
        match (self, upgrade) {
            // Item Pipe (items per speed interval)
            (PipeKind::Item, None) => 4,
            (PipeKind::Item, Some(Upgrade::Basic)) => 8,
            (PipeKind::Item, Some(Upgrade::Improved)) => 16,
            (PipeKind::Item, Some(Upgrade::Advanced)) => 32,
            (PipeKind::Item, Some(Upgrade::Ultimate)) => 64,
            (PipeKind::Item, Some(Upgrade::Infinity)) => i32::MAX as u32,

            // Fluid Pipe (mB per tick)
            (PipeKind::Fluid, None) => 50,
            (PipeKind::Fluid, Some(Upgrade::Basic)) => 100,
            (PipeKind::Fluid, Some(Upgrade::Improved)) => 500,
            (PipeKind::Fluid, Some(Upgrade::Advanced)) => 2_000,
            (PipeKind::Fluid, Some(Upgrade::Ultimate)) => 10_000,
            (PipeKind::Fluid, Some(Upgrade::Infinity)) => i32::MAX as u32,

            // Energy Pipe (FE per tick)
            (PipeKind::Energy, None) => 256,
            (PipeKind::Energy, Some(Upgrade::Basic)) => 1_024,
            (PipeKind::Energy, Some(Upgrade::Improved)) => 8_192,
            (PipeKind::Energy, Some(Upgrade::Advanced)) => 32_768,
            (PipeKind::Energy, Some(Upgrade::Ultimate)) => 131_072,
            (PipeKind::Energy, Some(Upgrade::Infinity)) => i32::MAX as u32,

            // Gas Pipe (mB per tick, requires chemical capability provider)
            (PipeKind::Gas, None) => 200,
            (PipeKind::Gas, Some(Upgrade::Basic)) => 400,
            (PipeKind::Gas, Some(Upgrade::Improved)) => 2_000,
            (PipeKind::Gas, Some(Upgrade::Advanced)) => 8_000,
            (PipeKind::Gas, Some(Upgrade::Ultimate)) => 40_000,
            (PipeKind::Gas, Some(Upgrade::Infinity)) => i32::MAX as u32,
        }
    }

    pub const fn unit_label(self) -> &'static str {
        match self {
            PipeKind::Item => "items",
            PipeKind::Fluid => "mB",
            PipeKind::Energy => "FE",
            PipeKind::Gas => "mB gas",
        }
    }
}

/// Pipe upgrade tiers from `de.maxhenkel.pipez.Upgrade`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Upgrade {
    Basic = 0,
    Improved = 1,
    Advanced = 2,
    Ultimate = 3,
    Infinity = 4,
}

impl Upgrade {
    pub const ALL: [Upgrade; 5] = [
        Upgrade::Basic,
        Upgrade::Improved,
        Upgrade::Advanced,
        Upgrade::Ultimate,
        Upgrade::Infinity,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Upgrade::Basic => "basic",
            Upgrade::Improved => "improved",
            Upgrade::Advanced => "advanced",
            Upgrade::Ultimate => "ultimate",
            Upgrade::Infinity => "infinity",
        }
    }

    pub const fn item_id(self) -> &'static str {
        match self {
            Upgrade::Basic => BASIC_UPGRADE,
            Upgrade::Improved => IMPROVED_UPGRADE,
            Upgrade::Advanced => ADVANCED_UPGRADE,
            Upgrade::Ultimate => ULTIMATE_UPGRADE,
            Upgrade::Infinity => INFINITY_UPGRADE,
        }
    }

    pub fn from_item_id(id: &str) -> Option<Upgrade> {
        match id {
            BASIC_UPGRADE => Some(Upgrade::Basic),
            IMPROVED_UPGRADE => Some(Upgrade::Improved),
            ADVANCED_UPGRADE => Some(Upgrade::Advanced),
            ULTIMATE_UPGRADE => Some(Upgrade::Ultimate),
            INFINITY_UPGRADE => Some(Upgrade::Infinity),
            _ => None,
        }
    }

    pub fn parse(s: &str) -> Option<Upgrade> {
        let raw = s.strip_prefix("pipez:").unwrap_or(s);
        let raw = raw.strip_suffix("_upgrade").unwrap_or(raw);
        match raw.to_ascii_lowercase().as_str() {
            "basic" => Some(Upgrade::Basic),
            "improved" => Some(Upgrade::Improved),
            "advanced" => Some(Upgrade::Advanced),
            "ultimate" => Some(Upgrade::Ultimate),
            "infinity" => Some(Upgrade::Infinity),
            _ => None,
        }
    }

    pub const fn can_change_redstone_mode(upgrade: Option<Upgrade>) -> bool {
        matches!(upgrade, Some(_))
    }

    pub const fn can_change_distribution_mode(upgrade: Option<Upgrade>) -> bool {
        matches!(
            upgrade,
            Some(
                Upgrade::Improved | Upgrade::Advanced | Upgrade::Ultimate | Upgrade::Infinity
            )
        )
    }

    pub const fn can_change_filter(upgrade: Option<Upgrade>) -> bool {
        matches!(
            upgrade,
            Some(Upgrade::Advanced | Upgrade::Ultimate | Upgrade::Infinity)
        )
    }
}

/// Whitelist/Blacklist filter mode (`UpgradeTileEntity.FilterMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum FilterMode {
    #[default]
    Whitelist = 0,
    Blacklist = 1,
}

impl FilterMode {
    pub const fn name(self) -> &'static str {
        match self {
            FilterMode::Whitelist => "whitelist",
            FilterMode::Blacklist => "blacklist",
        }
    }

    pub const fn cycle(self) -> Self {
        match self {
            FilterMode::Whitelist => FilterMode::Blacklist,
            FilterMode::Blacklist => FilterMode::Whitelist,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "whitelist" | "white" | "allow" => Some(FilterMode::Whitelist),
            "blacklist" | "black" | "deny" => Some(FilterMode::Blacklist),
            _ => None,
        }
    }
}

/// Redstone activation mode (`UpgradeTileEntity.RedstoneMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum RedstoneMode {
    #[default]
    Ignored = 0,
    OffWhenPowered = 1,
    OnWhenPowered = 2,
    AlwaysOff = 3,
}

impl RedstoneMode {
    pub const fn name(self) -> &'static str {
        match self {
            RedstoneMode::Ignored => "ignored",
            RedstoneMode::OffWhenPowered => "off_when_powered",
            RedstoneMode::OnWhenPowered => "on_when_powered",
            RedstoneMode::AlwaysOff => "always_off",
        }
    }

    pub const fn cycle(self) -> Self {
        match self {
            RedstoneMode::Ignored => RedstoneMode::OffWhenPowered,
            RedstoneMode::OffWhenPowered => RedstoneMode::OnWhenPowered,
            RedstoneMode::OnWhenPowered => RedstoneMode::AlwaysOff,
            RedstoneMode::AlwaysOff => RedstoneMode::Ignored,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "ignored" | "ignore" => Some(RedstoneMode::Ignored),
            "off_when_powered" | "off" | "low" => Some(RedstoneMode::OffWhenPowered),
            "on_when_powered" | "on" | "high" => Some(RedstoneMode::OnWhenPowered),
            "always_off" | "disabled" | "never" => Some(RedstoneMode::AlwaysOff),
            _ => None,
        }
    }

    pub const fn is_enabled(self) -> bool {
        !matches!(self, RedstoneMode::AlwaysOff)
    }

    /// Whether the pipe side should extract given whether it has a neighbor redstone signal.
    pub const fn should_work(self, powered: bool) -> bool {
        match self {
            RedstoneMode::Ignored => true,
            RedstoneMode::OffWhenPowered => !powered,
            RedstoneMode::OnWhenPowered => powered,
            RedstoneMode::AlwaysOff => false,
        }
    }
}

/// Destination distribution mode (`UpgradeTileEntity.Distribution`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Distribution {
    #[default]
    Nearest = 0,
    Furthest = 1,
    RoundRobin = 2,
    Random = 3,
}

impl Distribution {
    pub const fn name(self) -> &'static str {
        match self {
            Distribution::Nearest => "nearest",
            Distribution::Furthest => "furthest",
            Distribution::RoundRobin => "round_robin",
            Distribution::Random => "random",
        }
    }

    pub const fn cycle(self) -> Self {
        match self {
            Distribution::Nearest => Distribution::Furthest,
            Distribution::Furthest => Distribution::RoundRobin,
            Distribution::RoundRobin => Distribution::Random,
            Distribution::Random => Distribution::Nearest,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "nearest" | "near" | "closest" => Some(Distribution::Nearest),
            "furthest" | "far" | "farthest" => Some(Distribution::Furthest),
            "round_robin" | "rr" | "robin" => Some(Distribution::RoundRobin),
            "random" | "rand" => Some(Distribution::Random),
            _ => None,
        }
    }
}

/// One filter rule matching a resource ID (or `#tag`), optionally exact-component, inverted,
/// and optionally scoped to a specific `(pos, access_face)` destination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterRule {
    /// Entry identifier (`minecraft:diamond`) or tag with leading `#` (`#minecraft:logs`),
    /// or empty string to match any resource (useful for destination-only filters).
    pub target: String,
    pub invert: bool,
    pub exact_components: bool,
    pub destination: Option<([i32; 3], Dir)>,
}

impl FilterRule {
    pub fn item(target: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            invert: false,
            exact_components: false,
            destination: None,
        }
    }

    pub fn is_tag(&self) -> bool {
        self.target.starts_with('#')
    }

    pub fn matches_resource(
        &self,
        resource_id: &str,
        resource_tags: &[&str],
        has_extra_components: bool,
    ) -> bool {
        if self.target.is_empty() || self.target == "*" {
            return true;
        }
        if let Some(tag) = self.target.strip_prefix('#') {
            resource_tags.iter().any(|t| *t == tag)
        } else {
            if self.target != resource_id {
                return false;
            }
            if self.exact_components && has_extra_components {
                return false;
            }
            true
        }
    }

    pub fn matches_destination(&self, pos: [i32; 3], face: Dir) -> bool {
        match self.destination {
            None => true,
            Some((dp, df)) => dp == pos && df == face,
        }
    }

    pub fn matches(
        &self,
        resource_id: &str,
        resource_tags: &[&str],
        has_extra_components: bool,
        dest_pos: [i32; 3],
        dest_face: Dir,
    ) -> bool {
        self.matches_destination(dest_pos, dest_face)
            && self.matches_resource(resource_id, resource_tags, has_extra_components)
    }
}

/// Evaluates upstream Pipez's `PipeType.canInsert` filter semantics:
/// - If filter mode cannot be used (no Advanced+ upgrade) or filter list is empty, allow all.
/// - First check inverted filters scoped to `(dest_pos, dest_face)`: if any matches, `matched = false`.
/// - Next collect normal (non-inverted) filters scoped to `(dest_pos, dest_face)`:
///   if none apply to this destination, `matched = true`; else `matched = any matches`.
/// - WHITELIST inserts when `matched`; BLACKLIST inserts when `!matched`.
pub fn can_insert(
    upgrade: Option<Upgrade>,
    mode: FilterMode,
    filters: &[FilterRule],
    resource_id: &str,
    resource_tags: &[&str],
    has_extra_components: bool,
    dest_pos: [i32; 3],
    dest_face: Dir,
) -> bool {
    if !Upgrade::can_change_filter(upgrade) || filters.is_empty() {
        return true;
    }

    let matched_any_invert = filters
        .iter()
        .filter(|f| f.invert && f.matches_destination(dest_pos, dest_face))
        .any(|f| f.matches_resource(resource_id, resource_tags, has_extra_components));

    let matched = if matched_any_invert {
        false
    } else {
        let mut has_normal_for_dest = false;
        let mut matched_any_normal = false;
        for f in filters
            .iter()
            .filter(|f| !f.invert && f.matches_destination(dest_pos, dest_face))
        {
            has_normal_for_dest = true;
            if f.matches_resource(resource_id, resource_tags, has_extra_components) {
                matched_any_normal = true;
                break;
            }
        }
        if has_normal_for_dest {
            matched_any_normal
        } else {
            true
        }
    };

    match mode {
        FilterMode::Whitelist => matched,
        FilterMode::Blacklist => !matched,
    }
}

/// Per-side, per-`PipeKind` configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideConfig {
    pub kind: PipeKind,
    pub filter_mode: FilterMode,
    pub redstone_mode: RedstoneMode,
    pub distribution: Distribution,
    pub filters: Vec<FilterRule>,
    pub rr_index: usize,
}

impl SideConfig {
    pub fn default_for(kind: PipeKind) -> Self {
        Self {
            kind,
            filter_mode: FilterMode::Whitelist,
            redstone_mode: RedstoneMode::Ignored,
            distribution: kind.default_distribution(),
            filters: Vec::new(),
            rr_index: 0,
        }
    }

    pub fn effective_redstone_mode(&self, upgrade: Option<Upgrade>) -> RedstoneMode {
        if Upgrade::can_change_redstone_mode(upgrade) {
            self.redstone_mode
        } else {
            RedstoneMode::Ignored
        }
    }

    pub fn effective_distribution(&self, upgrade: Option<Upgrade>) -> Distribution {
        if Upgrade::can_change_distribution_mode(upgrade) {
            self.distribution
        } else {
            self.kind.default_distribution()
        }
    }

    pub fn effective_filter_mode(&self, upgrade: Option<Upgrade>) -> FilterMode {
        if Upgrade::can_change_filter(upgrade) {
            self.filter_mode
        } else {
            FilterMode::Whitelist
        }
    }
}

/// Complete state of a single Pipez block entity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PipeData {
    pub extracting: [bool; 6],
    pub disconnected: [bool; 6],
    pub upgrade: Option<Upgrade>,
    pub configs: [Vec<SideConfig>; 6],
}

impl PipeData {
    pub fn new_for_block(block_id: &str) -> Self {
        let kinds = PipeKind::for_block(block_id);
        let mk = || kinds.iter().map(|&k| SideConfig::default_for(k)).collect();
        Self {
            extracting: [false; 6],
            disconnected: [false; 6],
            upgrade: None,
            configs: [mk(), mk(), mk(), mk(), mk(), mk()],
        }
    }

    pub fn has_any_extracting(&self) -> bool {
        self.extracting.iter().any(|&v| v)
    }

    pub fn has_data(&self) -> bool {
        self.upgrade.is_some()
            || self.has_any_extracting()
            || self.disconnected.iter().any(|&v| v)
            || self
                .configs
                .iter()
                .flatten()
                .any(|c| {
                    !c.filters.is_empty()
                        || c.redstone_mode != RedstoneMode::Ignored
                        || c.filter_mode != FilterMode::Whitelist
                        || c.distribution != c.kind.default_distribution()
                })
    }

    pub fn config(&self, side: Dir, kind: PipeKind) -> Option<&SideConfig> {
        self.configs[side.index()].iter().find(|c| c.kind == kind)
    }

    pub fn config_mut(&mut self, side: Dir, kind: PipeKind) -> Option<&mut SideConfig> {
        self.configs[side.index()]
            .iter_mut()
            .find(|c| c.kind == kind)
    }

    /// Encode into a compact deterministic string suitable for NBT storage.
    pub fn encode_compact(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "ext={};disc={};upg={}",
            encode_bool6(self.extracting),
            encode_bool6(self.disconnected),
            self.upgrade.map_or("none", Upgrade::name)
        ));
        for side in Dir::ALL {
            for cfg in &self.configs[side.index()] {
                let filters: Vec<String> = cfg
                    .filters
                    .iter()
                    .map(|f| {
                        let inv = if f.invert { "1" } else { "0" };
                        let ex = if f.exact_components { "1" } else { "0" };
                        let dst = match f.destination {
                            None => String::new(),
                            Some(([x, y, z], d)) => format!("{x},{y},{z},{}", d.index()),
                        };
                        format!("{inv}:{ex}:{dst}:{}", f.target.replace([';', '|', '\n'], ""))
                    })
                    .collect();
                out.push_str(&format!(
                    "\n{}|{}|{}|{}|{}|{}|{}",
                    side.index(),
                    cfg.kind.name(),
                    cfg.filter_mode.name(),
                    cfg.redstone_mode.name(),
                    cfg.distribution.name(),
                    cfg.rr_index,
                    filters.join(";")
                ));
            }
        }
        out
    }

    /// Decode from `encode_compact`, falling back to defaults for missing fields.
    pub fn decode_compact(s: &str, block_id: &str) -> Self {
        let mut data = Self::new_for_block(block_id);
        let mut lines = s.lines();
        if let Some(header) = lines.next() {
            for kv in header.split(';') {
                if let Some((k, v)) = kv.split_once('=') {
                    match k {
                        "ext" => data.extracting = decode_bool6(v),
                        "disc" => data.disconnected = decode_bool6(v),
                        "upg" => data.upgrade = Upgrade::parse(v),
                        _ => {}
                    }
                }
            }
        }
        for line in lines {
            let parts: Vec<&str> = line.splitn(7, '|').collect();
            if parts.len() < 7 {
                continue;
            }
            let Some(side) = parts[0].parse::<usize>().ok().and_then(Dir::from_index) else {
                continue;
            };
            let Some(kind) = PipeKind::parse(parts[1]) else {
                continue;
            };
            let Some(cfg) = data.config_mut(side, kind) else {
                continue;
            };
            if let Some(fm) = FilterMode::parse(parts[2]) {
                cfg.filter_mode = fm;
            }
            if let Some(rm) = RedstoneMode::parse(parts[3]) {
                cfg.redstone_mode = rm;
            }
            if let Some(dist) = Distribution::parse(parts[4]) {
                cfg.distribution = dist;
            }
            if let Ok(rr) = parts[5].parse::<usize>() {
                cfg.rr_index = rr;
            }
            if !parts[6].is_empty() {
                cfg.filters.clear();
                for entry in parts[6].split(';') {
                    let fparts: Vec<&str> = entry.splitn(4, ':').collect();
                    if fparts.len() == 4 {
                        let destination = if fparts[2].is_empty() {
                            None
                        } else {
                            let dp: Vec<&str> = fparts[2].split(',').collect();
                            if dp.len() == 4 {
                                match (
                                    dp[0].parse::<i32>(),
                                    dp[1].parse::<i32>(),
                                    dp[2].parse::<i32>(),
                                    dp[3].parse::<usize>().ok().and_then(Dir::from_index),
                                ) {
                                    (Ok(x), Ok(y), Ok(z), Some(d)) => Some(([x, y, z], d)),
                                    _ => None,
                                }
                            } else {
                                None
                            }
                        };
                        cfg.filters.push(FilterRule {
                            invert: fparts[0] == "1",
                            exact_components: fparts[1] == "1",
                            destination,
                            target: fparts[3].to_owned(),
                        });
                    }
                }
            }
        }
        data
    }
}

fn encode_bool6(arr: [bool; 6]) -> String {
    arr.iter().map(|&b| if b { '1' } else { '0' }).collect()
}

fn decode_bool6(s: &str) -> [bool; 6] {
    let mut out = [false; 6];
    for (i, b) in s.bytes().take(6).enumerate() {
        out[i] = b == b'1';
    }
    out
}

/// Resulting state change of sneak-clicking a pipe side with `pipez:wrench`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrenchTransition {
    pub extracting: bool,
    pub disconnected: bool,
}

/// Exact `PipeBlock.onWrenchClicked` state transition rules.
pub const fn wrench_transition(
    sneaking: bool,
    neighbor_is_same_pipe: bool,
    currently_extracting: bool,
    currently_disconnected: bool,
) -> Option<WrenchTransition> {
    if !sneaking {
        return None;
    }
    if neighbor_is_same_pipe {
        return Some(WrenchTransition {
            extracting: false,
            disconnected: !currently_disconnected,
        });
    }
    if currently_extracting {
        Some(WrenchTransition {
            extracting: false,
            disconnected: true,
        })
    } else if currently_disconnected {
        Some(WrenchTransition {
            extracting: false,
            disconnected: false,
        })
    } else {
        Some(WrenchTransition {
            extracting: true,
            disconnected: false,
        })
    }
}

/// Computes visual connection booleans for the 6 pipe arms.
pub const fn connection_mask(neighbor_connects: [bool; 6], disconnected: [bool; 6]) -> [bool; 6] {
    [
        neighbor_connects[0] && !disconnected[0],
        neighbor_connects[1] && !disconnected[1],
        neighbor_connects[2] && !disconnected[2],
        neighbor_connects[3] && !disconnected[3],
        neighbor_connects[4] && !disconnected[4],
        neighbor_connects[5] && !disconnected[5],
    ]
}

/// A reachable insertion target found by BFS through a connected pipe network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Destination {
    /// Position of the target block (container/tank/battery).
    pub target_pos: [i32; 3],
    /// Face on `target_pos` that the pipe inserts into (`pipe_to_target.opposite()`).
    pub access_face: Dir,
    /// Pipe hop distance from the extracting pipe (1 = adjacent to extracting pipe).
    pub distance: u32,
}

/// Deterministic BFS over a connected pipe network of `kind`.
///
/// Never traverses disconnected sides, never routes into an extracting face,
/// and enforces deterministic visitation order (`Dir::ALL`).
pub fn bfs_destinations(
    start_pos: [i32; 3],
    source_side: Dir,
    kind: PipeKind,
    max_nodes: usize,
    mut pipe_block_at: impl FnMut([i32; 3]) -> Option<String>,
    mut is_disconnected: impl FnMut([i32; 3], Dir) -> bool,
    mut is_extracting: impl FnMut([i32; 3], Dir) -> bool,
    mut has_target_capability: impl FnMut([i32; 3], Dir, PipeKind) -> bool,
) -> (Vec<Destination>, usize) {
    let source_pos = source_side.step(start_pos);
    let mut visited_pipes: BTreeSet<[i32; 3]> = BTreeSet::new();
    let mut best_dests: BTreeMap<([i32; 3], Dir), u32> = BTreeMap::new();
    let mut queue: VecDeque<([i32; 3], u32)> = VecDeque::new();

    visited_pipes.insert(start_pos);
    queue.push_back((start_pos, 0));

    while let Some((pipe_pos, dist)) = queue.pop_front() {
        for dir in Dir::ALL {
            if is_disconnected(pipe_pos, dir) {
                continue;
            }
            let neighbor = dir.step(pipe_pos);
            let access_face = dir.opposite();

            if let Some(neighbor_block) = pipe_block_at(neighbor) {
                if PipeKind::block_accepts(&neighbor_block, kind) {
                    if !is_disconnected(neighbor, access_face)
                        && visited_pipes.len() < max_nodes
                        && visited_pipes.insert(neighbor)
                    {
                        queue.push_back((neighbor, dist + 1));
                    }
                    continue;
                }
            }

            // Never insert back into an extracting pipe face (including our own source).
            if is_extracting(pipe_pos, dir) {
                continue;
            }
            if pipe_pos == start_pos && neighbor == source_pos && dir == source_side {
                continue;
            }
            if has_target_capability(neighbor, access_face, kind) {
                let key = (neighbor, access_face);
                let hop = dist + 1;
                best_dests
                    .entry(key)
                    .and_modify(|d| {
                        if hop < *d {
                            *d = hop;
                        }
                    })
                    .or_insert(hop);
            }
        }
    }

    let mut out: Vec<Destination> = best_dests
        .into_iter()
        .map(|((target_pos, access_face), distance)| Destination {
            target_pos,
            access_face,
            distance,
        })
        .collect();
    out.sort_by_key(|d| (d.distance, d.target_pos, d.access_face));
    (out, visited_pipes.len())
}

/// Orders destination indices according to `distribution`.
/// Returns `(ordered_indices, next_rr_index)`.
pub fn order_destinations(
    dests: &[Destination],
    distribution: Distribution,
    rr_index: usize,
    seed: u64,
) -> (Vec<usize>, usize) {
    let n = dests.len();
    if n == 0 {
        return (Vec::new(), 0);
    }
    let mut indices: Vec<usize> = (0..n).collect();
    let next_rr = match distribution {
        Distribution::Nearest => {
            indices.sort_by_key(|&i| (dests[i].distance, dests[i].target_pos, dests[i].access_face));
            rr_index % n
        }
        Distribution::Furthest => {
            indices.sort_by_key(|&i| {
                (
                    std::cmp::Reverse(dests[i].distance),
                    dests[i].target_pos,
                    dests[i].access_face,
                )
            });
            rr_index % n
        }
        Distribution::RoundRobin => {
            let start = rr_index % n;
            indices.rotate_left(start);
            (start + 1) % n
        }
        Distribution::Random => {
            let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
            for i in (1..n).rev() {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let j = (state as usize) % (i + 1);
                indices.swap(i, j);
            }
            rr_index % n
        }
    };
    (indices, next_rr)
}

/// Computes an even integer split of `total` across `buckets` (remainder given to first buckets).
pub fn split_evenly(total: u32, buckets: usize) -> Vec<u32> {
    if buckets == 0 || total == 0 {
        return vec![0; buckets];
    }
    let base = total / (buckets as u32);
    let rem = (total % (buckets as u32)) as usize;
    (0..buckets)
        .map(|i| base + u32::from(i < rem))
        .collect()
}

/// Formats a readable transfer rate table for a pipe kind across all upgrade tiers.
pub fn format_rates(kind: PipeKind) -> String {
    let mut parts = Vec::new();
    let tiers: [Option<Upgrade>; 6] = [
        None,
        Some(Upgrade::Basic),
        Some(Upgrade::Improved),
        Some(Upgrade::Advanced),
        Some(Upgrade::Ultimate),
        Some(Upgrade::Infinity),
    ];
    for upg in tiers {
        let label = upg.map_or("none", Upgrade::name);
        let rate = kind.rate(upg);
        let speed = kind.speed(upg);
        if kind == PipeKind::Item {
            parts.push(format!("{label}: {rate} {}/{speed}t", kind.unit_label()));
        } else {
            parts.push(format!("{label}: {rate} {}/t", kind.unit_label()));
        }
    }
    format!("[Pipez {}] {}", kind.name(), parts.join(" | "))
}

/// Formats a concise inspection string for a pipe block.
pub fn format_inspect(pos: [i32; 3], block_id: &str, data: &PipeData, network_size: usize) -> String {
    let ext: Vec<&str> = Dir::ALL
        .iter()
        .filter(|&&d| data.extracting[d.index()])
        .map(|d| d.name())
        .collect();
    let disc: Vec<&str> = Dir::ALL
        .iter()
        .filter(|&&d| data.disconnected[d.index()])
        .map(|d| d.name())
        .collect();
    let upg = data.upgrade.map_or("none", Upgrade::name);
    let ext_s = if ext.is_empty() {
        "none".to_owned()
    } else {
        ext.join(",")
    };
    let disc_s = if disc.is_empty() {
        "none".to_owned()
    } else {
        disc.join(",")
    };
    format!(
        "[Pipez] {block_id} at ({},{},{}) | upgrade={upg} | extracting=[{ext_s}] | disconnected=[{disc_s}] | net={network_size}",
        pos[0], pos[1], pos[2]
    )
}
