//! Pure domain rules for Nature's Compass (zero Horizon types; unit-tested in `tests/logic`).

use std::f64::consts::{PI, TAU};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "naturescompass";
/// Registered Nature's Compass item id.
pub const ITEM_ID: &str = "naturescompass:naturescompass";
/// Custom `minecraft:range_dispatch` item model property id driving the 32 needle frames.
pub const ANGLE_PROPERTY: &str = "naturescompass:angle";
/// Registered persistent item data component holding [`CompassData`].
pub const COMPONENT_ID: &str = "naturescompass:compass_data";
/// Registered HUD overlay layer id.
pub const OVERLAY_LAYER_ID: &str = "naturescompass:overlay";
/// Common config file name relative to `config/`.
pub const COMMON_CONFIG_FILE: &str = "naturescompass-common.toml";
/// Client config file name relative to `config/`.
pub const CLIENT_CONFIG_FILE: &str = "naturescompass-client.toml";
/// White label color matching `NaturesCompassOverlay` (`0xFFFFFF`).
pub const OVERLAY_LABEL_COLOR: u32 = 0xFFFF_FFFF;
/// Light-gray value color matching `NaturesCompassOverlay` (`0xAAAAAA`).
pub const OVERLAY_VALUE_COLOR: u32 = 0xFFAA_AAAA;

/// Vanilla biome scale factor (`BiomeUtils.getBiomeSize` returns `4`).
pub const BIOME_SIZE: i32 = 4;
/// Horizon's synchronous `BiomeSearch::MAX_SAMPLES` ceiling.
pub const HORIZON_MAX_SAMPLES: u64 = 65_536;
/// Standard Overworld build height in blocks.
pub const DEFAULT_BUILD_HEIGHT: i32 = 384;
/// Default Overworld dimension id.
pub const OVERWORLD_ID: &str = "minecraft:overworld";

/// State of a Nature's Compass, matching `com.chaosthedude.naturescompass.util.CompassState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CompassState {
    #[default]
    Inactive = 0,
    Searching = 1,
    Found = 2,
    NotFound = 3,
}

impl CompassState {
    /// Numeric id matching upstream `CompassState.getID()`.
    pub const fn id(self) -> i32 {
        self as i32
    }

    /// Parse numeric id, falling back to `Inactive` for unknown values.
    pub const fn from_id(id: i32) -> Self {
        match id {
            1 => Self::Searching,
            2 => Self::Found,
            3 => Self::NotFound,
            _ => Self::Inactive,
        }
    }

    /// Human-readable status string matching `en_us.json`.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Inactive => "Inactive",
            Self::Searching => "Searching",
            Self::Found => "Found",
            Self::NotFound => "Not Found",
        }
    }

    /// Translation key in `assets/naturescompass/lang/*.json`.
    pub const fn lang_key(self) -> &'static str {
        match self {
            Self::Inactive => "string.naturescompass.status",
            Self::Searching => "string.naturescompass.searching",
            Self::Found => "string.naturescompass.found",
            Self::NotFound => "string.naturescompass.notFound",
        }
    }
}

/// Which side of the screen the HUD overlay renders on (`OverlaySide`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlaySide {
    #[default]
    Left,
    Right,
}

impl OverlaySide {
    /// Parse `"LEFT"` or `"RIGHT"` (case-insensitive), defaulting to `Left`.
    pub fn parse(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("right") {
            Self::Right
        } else {
            Self::Left
        }
    }

    /// Canonical uppercase name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "LEFT",
            Self::Right => "RIGHT",
        }
    }
}

/// General and client configuration matching `ConfigHandler.General` and `ConfigHandler.Client`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompassConfig {
    /// Allows teleporting to a located biome when creative or op (default `true`).
    pub allow_teleport: bool,
    /// Max times a player can search for the next instance (default `25`, range `0..=10_000`).
    pub max_next_searches: i32,
    /// Show exact coordinates & distance on the HUD overlay (default `true`).
    pub display_coordinates: bool,
    /// `biome_size * radius_modifier = max_search_radius` (default `2500`).
    pub radius_modifier: i32,
    /// `biome_size * sample_space_modifier = sample_space` (default `16`).
    pub sample_space_modifier: i32,
    /// Wildcard biome ids excluded from searches (`*`, `?`).
    pub biome_blacklist: Vec<String>,
    /// Default XP levels consumed per search (default `0`, range `0..=3`).
    pub default_xp_levels: i32,
    /// Per-biome `"pattern,levels"` overrides (default empty).
    pub per_biome_xp_levels: Vec<String>,
    /// Max samples per search (default `50_000`).
    pub max_samples: i32,
    /// Successful searches before the compass breaks (`0` disables durability, default `0`).
    pub compass_durability: i32,
    /// HUD overlay side (default `Left`).
    pub overlay_side: OverlaySide,
    /// Starting line offset from top of screen (default `1`).
    pub overlay_line_offset: i32,
    /// Render HUD overlay while chat is open (default `true`).
    pub display_with_chat_open: bool,
    /// Render HUD overlay while F3 debug overlay is open (default `false`).
    pub display_with_f3: bool,
    /// Fix missing spaces in CamelCase biome names (`ForestHills` -> `Forest Hills`, default `true`).
    pub fix_biome_names: bool,
}

impl Default for CompassConfig {
    fn default() -> Self {
        Self {
            allow_teleport: true,
            max_next_searches: 25,
            display_coordinates: true,
            radius_modifier: 2_500,
            sample_space_modifier: 16,
            biome_blacklist: Vec::new(),
            default_xp_levels: 0,
            per_biome_xp_levels: Vec::new(),
            max_samples: 50_000,
            compass_durability: 0,
            overlay_side: OverlaySide::Left,
            overlay_line_offset: 1,
            display_with_chat_open: true,
            display_with_f3: false,
            fix_biome_names: true,
        }
    }
}

impl CompassConfig {
    /// Configured maximum search radius in blocks (`biome_size * radius_modifier`).
    pub fn max_search_radius(&self, biome_size: i32) -> i32 {
        biome_size.max(1).saturating_mul(self.radius_modifier.max(0))
    }

    /// Configured horizontal sample spacing in blocks (`biome_size * sample_space_modifier`).
    pub fn sample_space(&self, biome_size: i32) -> i32 {
        biome_size
            .max(1)
            .saturating_mul(self.sample_space_modifier.max(1))
            .max(4)
    }

    /// True if `biome_id` matches any wildcard entry in `biome_blacklist`.
    pub fn is_blacklisted(&self, biome_id: &str) -> bool {
        self.biome_blacklist
            .iter()
            .any(|pattern| wildcard_match(pattern.trim(), biome_id))
    }

    /// Parsed `(pattern, clamped_levels)` pairs from `per_biome_xp_levels`.
    pub fn parsed_xp_overrides(&self) -> Vec<(String, i32)> {
        parse_xp_level_overrides(&self.per_biome_xp_levels)
    }

    /// XP level cost to search for `biome_id` (clamped `0..=3`).
    pub fn xp_cost_for_biome(&self, biome_id: &str) -> i32 {
        for (pattern, levels) in self.parsed_xp_overrides() {
            if wildcard_match(&pattern, biome_id) {
                return levels.clamp(0, 3);
            }
        }
        self.default_xp_levels.clamp(0, 3)
    }

    /// Whether a player may teleport to a located biome (`allowTeleport && (creative || op >= 2)`).
    pub const fn can_teleport(&self, is_creative: bool, permission_level: u8) -> bool {
        self.allow_teleport && (is_creative || permission_level >= 2)
    }

    /// Whether durability tracking is enabled.
    pub const fn has_durability(&self) -> bool {
        self.compass_durability > 0
    }

    /// Default TOML written to `config/naturescompass-common.toml`.
    pub fn default_common_toml() -> &'static str {
        "# Nature's Compass common configuration\n\
[General]\n\
# Allows a player to teleport to a located biome when in creative mode or opped.\n\
allowTeleport = true\n\
# Maximum number of times a player can search for the next instance of a located biome (0..=10000).\n\
maxNextSearches = 25\n\
# Allows players to view exact coordinates and distance on the HUD.\n\
displayCoordinates = true\n\
# biomeSize * radiusModifier = maxSearchRadius.\n\
radiusModifier = 2500\n\
# biomeSize * sampleSpaceModifier = sampleSpace.\n\
sampleSpaceModifier = 16\n\
# Wildcard biome blacklist (supports * and ?).\n\
biomeBlacklist = []\n\
# Default XP levels consumed per search (0..=3).\n\
defaultXpLevels = 0\n\
# Per-biome XP overrides as \"pattern,levels\" pairs (max 3).\n\
perBiomeXpLevels = []\n\
# Maximum biome samples per search.\n\
maxSamples = 50000\n\
# Number of successful searches before the compass breaks (0 disables durability).\n\
compassDurability = 0\n"
    }

    /// Default TOML written to `config/naturescompass-client.toml`.
    pub fn default_client_toml() -> &'static str {
        "# Nature's Compass client configuration\n\
[Client]\n\
# Displays Nature's Compass information while chat is open.\n\
displayWithChatOpen = true\n\
# Displays Nature's Compass information while the F3 debug screen is open.\n\
displayWithF3 = false\n\
# Fixes biome names by adding missing spaces (e.g. ForestHills -> Forest Hills).\n\
fixBiomeNames = true\n\
# Line offset from top of screen (0..=50).\n\
overlayLineOffset = 1\n\
# HUD side: LEFT or RIGHT.\n\
overlaySide = \"LEFT\"\n"
    }

    /// Parse a simple TOML config string (common or client) into this config, clamping ranges
    /// to upstream `ConfigHandler` limits and ignoring unknown or malformed entries.
    pub fn apply_toml(&mut self, text: &str) {
        for raw_line in text.lines() {
            let line = strip_toml_comment(raw_line).trim();
            if line.is_empty() || line.starts_with('[') {
                continue;
            }
            let Some((raw_key, raw_val)) = line.split_once('=') else {
                continue;
            };
            let key = raw_key.trim();
            let val = raw_val.trim();
            match key {
                "allowTeleport" => {
                    if let Some(b) = parse_toml_bool(val) {
                        self.allow_teleport = b;
                    }
                }
                "maxNextSearches" => {
                    if let Ok(n) = val.parse::<i32>() {
                        self.max_next_searches = n.clamp(0, 10_000);
                    }
                }
                "displayCoordinates" => {
                    if let Some(b) = parse_toml_bool(val) {
                        self.display_coordinates = b;
                    }
                }
                "radiusModifier" => {
                    if let Ok(n) = val.parse::<i32>() {
                        self.radius_modifier = n.clamp(0, 1_000_000);
                    }
                }
                "sampleSpaceModifier" => {
                    if let Ok(n) = val.parse::<i32>() {
                        self.sample_space_modifier = n.clamp(1, 1_000_000);
                    }
                }
                "biomeBlacklist" => {
                    if let Some(arr) = parse_toml_string_array(val) {
                        self.biome_blacklist = arr;
                    }
                }
                "defaultXpLevels" => {
                    if let Ok(n) = val.parse::<i32>() {
                        self.default_xp_levels = n.clamp(0, 3);
                    }
                }
                "perBiomeXpLevels" => {
                    if let Some(arr) = parse_toml_string_array(val) {
                        self.per_biome_xp_levels = arr;
                    }
                }
                "maxSamples" => {
                    if let Ok(n) = val.parse::<i32>() {
                        self.max_samples = n.clamp(256, 1_000_000);
                    }
                }
                "compassDurability" => {
                    if let Ok(n) = val.parse::<i32>() {
                        self.compass_durability = n.clamp(0, 10_000);
                    }
                }
                "displayWithChatOpen" => {
                    if let Some(b) = parse_toml_bool(val) {
                        self.display_with_chat_open = b;
                    }
                }
                "displayWithF3" => {
                    if let Some(b) = parse_toml_bool(val) {
                        self.display_with_f3 = b;
                    }
                }
                "fixBiomeNames" => {
                    if let Some(b) = parse_toml_bool(val) {
                        self.fix_biome_names = b;
                    }
                }
                "overlayLineOffset" => {
                    if let Ok(n) = val.parse::<i32>() {
                        self.overlay_line_offset = n.clamp(0, 50);
                    }
                }
                "overlaySide" => {
                    let s = unquote_toml_string(val);
                    self.overlay_side = OverlaySide::parse(&s);
                }
                _ => {}
            }
        }
    }
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn parse_toml_bool(val: &str) -> Option<bool> {
    match val {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn unquote_toml_string(val: &str) -> String {
    let trimmed = val.trim();
    if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        inner.replace("\\\"", "\"").replace("\\\\", "\\")
    } else if let Some(inner) = trimmed.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        inner.to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_toml_string_array(val: &str) -> Option<Vec<String>> {
    let inner = val.trim().strip_prefix('[')?.strip_suffix(']')?.trim();
    if inner.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut quote_char = '"';
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if in_quotes {
            if ch == '\\' && quote_char == '"' {
                escaped = true;
            } else if ch == quote_char {
                in_quotes = false;
                out.push(std::mem::take(&mut cur));
            } else {
                cur.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_char = ch;
        } else if ch == ',' || ch.is_whitespace() {
            continue;
        } else {
            return None;
        }
    }
    if in_quotes {
        return None;
    }
    Some(out)
}

/// Parse `"biome_pattern,levels"` config entries, ignoring malformed entries and clamping levels to `0..=3`.
pub fn parse_xp_level_overrides(entries: &[String]) -> Vec<(String, i32)> {
    let mut out = Vec::new();
    for entry in entries {
        let Some((pat, num)) = entry.split_once(',') else {
            continue;
        };
        let pat = pat.trim();
        if pat.is_empty() {
            continue;
        }
        if let Ok(levels) = num.trim().parse::<i32>() {
            out.push((pat.to_string(), levels.clamp(0, 3)));
        }
    }
    out
}

/// Non-backtracking wildcard matcher supporting `*` (any sequence) and `?` (any single char).
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Persistent per-stack state stored in `naturescompass:compass_data`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompassData {
    pub state: CompassState,
    pub biome_id: Option<String>,
    pub dimension: Option<String>,
    pub found_x: i32,
    pub found_y: i32,
    pub found_z: i32,
    pub search_radius: i32,
    pub samples: i32,
    pub display_coords: bool,
    pub prev_pos: Vec<[i32; 2]>,
    pub damage: i32,
}

impl Default for CompassData {
    fn default() -> Self {
        Self {
            state: CompassState::Inactive,
            biome_id: None,
            dimension: None,
            found_x: 0,
            found_y: 64,
            found_z: 0,
            search_radius: -1,
            samples: -1,
            display_coords: true,
            prev_pos: Vec::new(),
            damage: 0,
        }
    }
}

impl CompassData {
    /// True if durability is enabled and the compass has reached max damage.
    pub const fn is_broken(&self, config: &CompassConfig) -> bool {
        config.compass_durability > 0 && self.damage >= config.compass_durability
    }

    /// Remaining uses when durability is enabled, else `None`.
    pub const fn remaining_durability(&self, config: &CompassConfig) -> Option<i32> {
        if config.compass_durability <= 0 {
            None
        } else {
            let left = config.compass_durability - self.damage;
            Some(if left < 0 { 0 } else { left })
        }
    }

    /// Record a successful search result.
    pub fn record_found(
        &mut self,
        biome_id: impl Into<String>,
        dimension: impl Into<String>,
        pos: [i32; 3],
        search_radius: i32,
        samples: i32,
        config: &CompassConfig,
        consume_durability: bool,
    ) {
        let biome = biome_id.into();
        let dim = dimension.into();
        let same_target = self.biome_id.as_deref() == Some(biome.as_str())
            && self.dimension.as_deref() == Some(dim.as_str());
        if !same_target {
            self.prev_pos.clear();
        }
        let xz = [pos[0], pos[2]];
        if !self.prev_pos.contains(&xz) {
            self.prev_pos.push(xz);
        }
        self.state = CompassState::Found;
        self.biome_id = Some(biome);
        self.dimension = Some(dim);
        self.found_x = pos[0];
        self.found_y = pos[1];
        self.found_z = pos[2];
        self.search_radius = search_radius;
        self.samples = samples;
        self.display_coords = config.display_coordinates;
        if consume_durability && config.compass_durability > 0 {
            self.damage = (self.damage + 1).min(config.compass_durability);
        }
    }

    /// Record an unsuccessful search result.
    pub fn record_not_found(
        &mut self,
        biome_id: impl Into<String>,
        dimension: impl Into<String>,
        search_radius: i32,
        samples: i32,
        config: &CompassConfig,
    ) {
        self.state = CompassState::NotFound;
        self.biome_id = Some(biome_id.into());
        self.dimension = Some(dimension.into());
        self.search_radius = search_radius;
        self.samples = samples;
        self.display_coords = config.display_coordinates;
    }

    /// Clear search state while preserving durability damage.
    pub fn reset(&mut self) {
        let damage = self.damage;
        let display_coords = self.display_coords;
        *self = Self {
            damage,
            display_coords,
            ..Self::default()
        };
    }

    /// Whether "Search for Next" is allowed given `config.max_next_searches`.
    pub fn can_search_next(&self, config: &CompassConfig) -> bool {
        self.state == CompassState::Found
            && self.biome_id.is_some()
            && config.max_next_searches > 0
            && (self.prev_pos.len() as i32) <= config.max_next_searches
    }

    /// Repair durability back to 0.
    pub fn repair(&mut self) {
        self.damage = 0;
    }

    /// Horizontal block distance from `(x, z)` to the located biome.
    pub fn distance_to(&self, x: i32, z: i32) -> i32 {
        distance_2d(x, z, self.found_x, self.found_z)
    }

    /// True if the compass's recorded dimension matches `dimension`.
    pub fn in_dimension(&self, dimension: &str) -> bool {
        self.dimension.as_deref() == Some(dimension)
    }
}

/// Validated synchronous search plan guaranteed to stay within Horizon's `BiomeSearch::MAX_SAMPLES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BiomeSearchPlan {
    pub radius: i32,
    pub horizontal_step: i32,
    pub vertical_step: i32,
    pub estimated_samples: u64,
}

impl BiomeSearchPlan {
    /// Build a search plan for a given config, dimension build height, and 2D vs 3D mode.
    ///
    /// Guarantees `estimated_samples <= HORIZON_MAX_SAMPLES` (65,536).
    pub fn build(config: &CompassConfig, dimension_height: i32, search_3d: bool) -> Self {
        let height = dimension_height.max(1);
        let max_radius = config.max_search_radius(BIOME_SIZE).max(64);
        let mut h_step = config.sample_space(BIOME_SIZE).max(16);
        let v_step = if search_3d {
            64.min(height)
        } else {
            // Vertical step > dimension height samples only the clamped origin height.
            height.saturating_add(1)
        };
        let max_allowed = (config.max_samples.max(256) as u64).min(HORIZON_MAX_SAMPLES);
        let y_slices = ((height - 1) / v_step + 1).max(1) as u64;

        let mut radius = max_radius;
        let est = |r: i32, h: i32| -> u64 {
            let side = (2u64).saturating_mul((r / h) as u64).saturating_add(1);
            side.saturating_mul(side).saturating_mul(y_slices)
        };

        // First widen horizontal step modestly if radius is huge, otherwise clamp radius.
        if est(radius, h_step) > max_allowed {
            let target_side = ((max_allowed / y_slices) as f64).sqrt().floor().max(1.0) as i32;
            let max_cells = ((target_side - 1) / 2).max(1);
            let preferred_radius = max_radius.min(max_cells.saturating_mul(h_step));
            if preferred_radius >= max_radius / 2 {
                radius = preferred_radius;
            } else {
                // Scale up horizontal step so full search radius remains reachable.
                let needed_h = ((max_radius + max_cells - 1) / max_cells).max(h_step);
                // Align to quart boundary (4 blocks).
                h_step = ((needed_h + 3) / 4) * 4;
                radius = max_radius.min(max_cells.saturating_mul(h_step));
            }
        }

        // Final safety clamp.
        while est(radius, h_step) > HORIZON_MAX_SAMPLES && radius > h_step {
            radius -= h_step;
        }
        let estimated_samples = est(radius, h_step);
        Self {
            radius,
            horizontal_step: h_step,
            vertical_step: v_step,
            estimated_samples,
        }
    }
}

/// Generate candidate search origins distributed outward from `origin` to locate distinct
/// biome instances beyond previously discovered coordinates in `prev_pos`.
pub fn next_search_origins(origin: [i32; 3], prev_pos: &[[i32; 2]], min_sep: i32) -> Vec<[i32; 3]> {
    let step = min_sep.max(128);
    let mut out = Vec::new();
    // 8 compass rings expanding outward until we clear every previous point.
    for ring in 1..=6 {
        let dist = ring * step;
        let dirs = [
            (dist, 0),
            (-dist, 0),
            (0, dist),
            (0, -dist),
            (dist, dist),
            (dist, -dist),
            (-dist, dist),
            (-dist, -dist),
        ];
        for (dx, dz) in dirs {
            let cx = origin[0].saturating_add(dx);
            let cz = origin[2].saturating_add(dz);
            let far_enough = prev_pos
                .iter()
                .all(|&[px, pz]| distance_2d(cx, cz, px, pz) >= step);
            if far_enough {
                out.push([cx, origin[1], cz]);
            }
        }
    }
    out
}

/// Check if a candidate `(x, z)` is sufficiently separated from all previously located coordinates.
pub fn is_distinct_location(candidate: [i32; 2], prev_pos: &[[i32; 2]], sample_space: i32) -> bool {
    let threshold = (sample_space.max(4) * 2).max(128);
    prev_pos
        .iter()
        .all(|&[px, pz]| distance_2d(candidate[0], candidate[1], px, pz) > threshold)
}

/// Cardinal direction for the square spiral search matching `BiomeSearchWorker`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpiralDir {
    North,
    East,
    South,
    West,
}

impl SpiralDir {
    /// Rotate 90 degrees clockwise (N -> E -> S -> W -> N).
    pub const fn clockwise(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
        }
    }
}

/// Pure-Rust square spiral coordinate generator mirroring `BiomeSearchWorker`.
#[derive(Clone, Debug)]
pub struct SpiralSearcher {
    pub x: i32,
    pub z: i32,
    pub sample_space: i32,
    pub max_samples: i32,
    pub max_radius: i32,
    pub start_x: i32,
    pub start_z: i32,
    pub direction: SpiralDir,
    pub length: i32,
    pub next_length: i32,
    pub samples: i32,
}

impl SpiralSearcher {
    pub fn new(start_x: i32, start_z: i32, sample_space: i32, max_samples: i32, max_radius: i32) -> Self {
        Self {
            x: start_x,
            z: start_z,
            sample_space: sample_space.max(4),
            max_samples: max_samples.max(0),
            max_radius: max_radius.max(0),
            start_x,
            start_z,
            direction: SpiralDir::North,
            length: 0,
            next_length: 1,
            samples: 0,
        }
    }

    /// True if more samples remain within `max_samples` and `max_radius`.
    pub fn has_work(&self) -> bool {
        self.samples < self.max_samples
            && (self.max_radius == 0
                || distance_2d(self.start_x, self.start_z, self.x, self.z) <= self.max_radius)
    }

    /// Advance one spiral step and return the next `(x, z)` sample position.
    pub fn next_pos(&mut self) -> Option<[i32; 2]> {
        if !self.has_work() {
            return None;
        }
        match self.direction {
            SpiralDir::North => self.z -= self.sample_space,
            SpiralDir::East => self.x += self.sample_space,
            SpiralDir::South => self.z += self.sample_space,
            SpiralDir::West => self.x -= self.sample_space,
        }
        self.samples += 1;
        self.length += 1;
        if self.length >= self.next_length {
            self.length = 0;
            self.direction = self.direction.clockwise();
            if matches!(self.direction, SpiralDir::North | SpiralDir::South) {
                self.next_length += 1;
            }
        }
        Some([self.x, self.z])
    }
}

/// Sorting modes matching `com.chaosthedude.naturescompass.sorting.*`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortMode {
    #[default]
    Name,
    Source,
    Temperature,
    Rainfall,
    Dimension,
    Tags,
}

impl SortMode {
    /// Cycle to the next sort mode, matching `ISorting.next()`.
    pub const fn next(self) -> Self {
        match self {
            Self::Name => Self::Source,
            Self::Source => Self::Temperature,
            Self::Temperature => Self::Rainfall,
            Self::Rainfall => Self::Dimension,
            Self::Dimension => Self::Tags,
            Self::Tags => Self::Name,
        }
    }

    /// Parse CLI/config sort mode name.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "name" => Some(Self::Name),
            "source" | "mod" => Some(Self::Source),
            "temperature" | "temp" => Some(Self::Temperature),
            "rainfall" | "downfall" | "rain" => Some(Self::Rainfall),
            "dimension" | "dim" => Some(Self::Dimension),
            "tags" | "tag" => Some(Self::Tags),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Source => "source",
            Self::Temperature => "temperature",
            Self::Rainfall => "rainfall",
            Self::Dimension => "dimension",
            Self::Tags => "tags",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Source => "Source",
            Self::Temperature => "Temperature",
            Self::Rainfall => "Rainfall",
            Self::Dimension => "Dimension",
            Self::Tags => "Tags",
        }
    }
}

/// Pure metadata snapshot for displaying and sorting a biome.
#[derive(Clone, Debug, PartialEq)]
pub struct BiomeInfo {
    pub id: String,
    pub name: String,
    pub source: String,
    pub temperature: f32,
    pub downfall: f32,
    pub has_precipitation: bool,
    pub frozen: bool,
    pub dimension: String,
    pub tags: Vec<String>,
}

/// Sort biomes using one of Nature's Compass's 6 comparators (deterministic tie-break by id).
pub fn sort_biomes(list: &mut [BiomeInfo], mode: SortMode) {
    list.sort_by(|a, b| {
        let ord = match mode {
            SortMode::Name => a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()),
            SortMode::Source => a.source.to_ascii_lowercase().cmp(&b.source.to_ascii_lowercase()),
            SortMode::Temperature => b
                .temperature
                .partial_cmp(&a.temperature)
                .unwrap_or(std::cmp::Ordering::Equal),
            SortMode::Rainfall => b
                .downfall
                .partial_cmp(&a.downfall)
                .unwrap_or(std::cmp::Ordering::Equal),
            SortMode::Dimension => a
                .dimension
                .to_ascii_lowercase()
                .cmp(&b.dimension.to_ascii_lowercase()),
            SortMode::Tags => a.tags.join(", ").cmp(&b.tags.join(", ")),
        };
        ord.then_with(|| a.id.cmp(&b.id))
    });
}

/// Check if an identifier has valid `namespace:path` form.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Check if a biome id is a valid namespaced resource location (`ns:path`).
pub fn is_valid_biome_id(id: &str) -> bool {
    let Some((ns, path)) = id.split_once(':') else {
        return false;
    };
    !ns.is_empty()
        && !path.is_empty()
        && !path.contains(':')
        && ns
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.'))
        && path.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'-' | b'.' | b'/')
        })
}

/// Horizontal distance between two block positions (`BiomeUtils.getDistanceToBiome`).
pub fn distance_2d(x1: i32, z1: i32, x2: i32, z2: i32) -> i32 {
    let dx = f64::from(x1) - f64::from(x2);
    let dz = f64::from(z1) - f64::from(z2);
    (dx * dx + dz * dz).sqrt() as i32
}

/// Extract source mod namespace from a biome id (`"minecraft:plains"` -> `"minecraft"`).
pub fn biome_source_mod(biome_id: &str) -> &str {
    biome_id
        .split_once(':')
        .map(|(ns, _)| ns)
        .unwrap_or("minecraft")
}

/// Format a biome id into a readable display name (`"minecraft:cherry_grove"` -> `"Cherry Grove"`).
pub fn format_biome_name(biome_id: &str) -> String {
    let path = biome_id
        .split_once(':')
        .map(|(_, p)| p)
        .unwrap_or(biome_id);
    let path = path.rsplit('/').next().unwrap_or(path);
    path.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Classify a biome temperature into Nature's Compass climate labels (`Cold`, `Medium`, `Warm`).
pub fn climate_label(temperature: f32) -> &'static str {
    if temperature < 0.2 {
        "Cold"
    } else if temperature < 0.8 {
        "Medium"
    } else {
        "Warm"
    }
}

/// Classify rainfall/downfall into Nature's Compass range labels.
pub fn rainfall_label(downfall: f32) -> &'static str {
    if downfall <= 0.0 {
        "None"
    } else if downfall < 0.2 {
        "Very Low"
    } else if downfall < 0.4 {
        "Low"
    } else if downfall < 0.6 {
        "Average"
    } else if downfall < 0.8 {
        "High"
    } else {
        "Very High"
    }
}

/// Classify precipitation matching `Biome.getPrecipitationAt` (`None`, `Rain`, `Snow`).
pub fn precipitation_label(has_precipitation: bool, adjusted_temperature: f32) -> &'static str {
    if !has_precipitation {
        "None"
    } else if adjusted_temperature < 0.15 {
        "Snow"
    } else {
        "Rain"
    }
}

/// Whether a biome primarily generates underground and benefits from 3D vertical sampling.
pub fn should_search_3d(biome_id: &str) -> bool {
    let path = biome_id.split_once(':').map(|(_, p)| p).unwrap_or(biome_id);
    matches!(path, "deep_dark" | "lush_caves" | "dripstone_caves")
}

/// Built-in fallback catalog of vanilla biomes used by `/naturescompass list` when Horizon
/// does not expose a full biome registry enumeration method.
pub fn vanilla_biome_catalog() -> Vec<BiomeInfo> {
    let entries: &[(&str, f32, f32, bool, bool, &str, &[&str])] = &[
        ("minecraft:plains", 0.8, 0.4, true, false, "minecraft:overworld", &["is_overworld"]),
        ("minecraft:sunflower_plains", 0.8, 0.4, true, false, "minecraft:overworld", &["is_overworld"]),
        ("minecraft:snowy_plains", 0.0, 0.5, true, false, "minecraft:overworld", &["is_overworld"]),
        ("minecraft:ice_spikes", 0.0, 0.5, true, false, "minecraft:overworld", &["is_overworld"]),
        ("minecraft:desert", 2.0, 0.0, false, false, "minecraft:overworld", &["is_overworld", "is_badlands"]),
        ("minecraft:swamp", 0.8, 0.9, true, false, "minecraft:overworld", &["is_overworld"]),
        ("minecraft:mangrove_swamp", 0.8, 0.9, true, false, "minecraft:overworld", &["is_overworld"]),
        ("minecraft:forest", 0.7, 0.8, true, false, "minecraft:overworld", &["is_overworld", "is_forest"]),
        ("minecraft:flower_forest", 0.7, 0.8, true, false, "minecraft:overworld", &["is_overworld", "is_forest"]),
        ("minecraft:birch_forest", 0.6, 0.6, true, false, "minecraft:overworld", &["is_overworld", "is_forest"]),
        ("minecraft:dark_forest", 0.7, 0.8, true, false, "minecraft:overworld", &["is_overworld", "is_forest"]),
        ("minecraft:pale_garden", 0.7, 0.8, true, false, "minecraft:overworld", &["is_overworld", "is_forest"]),
        ("minecraft:old_growth_birch_forest", 0.6, 0.6, true, false, "minecraft:overworld", &["is_overworld", "is_forest"]),
        ("minecraft:old_growth_pine_taiga", 0.3, 0.8, true, false, "minecraft:overworld", &["is_overworld", "is_taiga"]),
        ("minecraft:old_growth_spruce_taiga", 0.25, 0.8, true, false, "minecraft:overworld", &["is_overworld", "is_taiga"]),
        ("minecraft:taiga", 0.25, 0.8, true, false, "minecraft:overworld", &["is_overworld", "is_taiga"]),
        ("minecraft:snowy_taiga", -0.5, 0.4, true, false, "minecraft:overworld", &["is_overworld", "is_taiga"]),
        ("minecraft:savanna", 2.0, 0.0, false, false, "minecraft:overworld", &["is_overworld", "is_savanna"]),
        ("minecraft:savanna_plateau", 2.0, 0.0, false, false, "minecraft:overworld", &["is_overworld", "is_savanna"]),
        ("minecraft:windswept_hills", 0.2, 0.3, true, false, "minecraft:overworld", &["is_overworld", "is_hill"]),
        ("minecraft:windswept_gravelly_hills", 0.2, 0.3, true, false, "minecraft:overworld", &["is_overworld", "is_hill"]),
        ("minecraft:windswept_forest", 0.2, 0.3, true, false, "minecraft:overworld", &["is_overworld", "is_hill"]),
        ("minecraft:windswept_savanna", 2.0, 0.0, false, false, "minecraft:overworld", &["is_overworld", "is_savanna"]),
        ("minecraft:jungle", 0.95, 0.9, true, false, "minecraft:overworld", &["is_overworld", "is_jungle"]),
        ("minecraft:sparse_jungle", 0.95, 0.8, true, false, "minecraft:overworld", &["is_overworld", "is_jungle"]),
        ("minecraft:bamboo_jungle", 0.95, 0.9, true, false, "minecraft:overworld", &["is_overworld", "is_jungle"]),
        ("minecraft:badlands", 2.0, 0.0, false, false, "minecraft:overworld", &["is_overworld", "is_badlands"]),
        ("minecraft:eroded_badlands", 2.0, 0.0, false, false, "minecraft:overworld", &["is_overworld", "is_badlands"]),
        ("minecraft:wooded_badlands", 2.0, 0.0, false, false, "minecraft:overworld", &["is_overworld", "is_badlands"]),
        ("minecraft:meadow", 0.5, 0.8, true, false, "minecraft:overworld", &["is_overworld", "is_mountain"]),
        ("minecraft:cherry_grove", 0.5, 0.8, true, false, "minecraft:overworld", &["is_overworld", "is_mountain"]),
        ("minecraft:grove", -0.2, 0.8, true, false, "minecraft:overworld", &["is_overworld", "is_mountain"]),
        ("minecraft:snowy_slopes", -0.3, 0.9, true, false, "minecraft:overworld", &["is_overworld", "is_mountain"]),
        ("minecraft:frozen_peaks", -0.7, 0.9, true, false, "minecraft:overworld", &["is_overworld", "is_mountain"]),
        ("minecraft:jagged_peaks", -0.7, 0.9, true, false, "minecraft:overworld", &["is_overworld", "is_mountain"]),
        ("minecraft:stony_peaks", 1.0, 0.3, true, false, "minecraft:overworld", &["is_overworld", "is_mountain"]),
        ("minecraft:river", 0.5, 0.5, true, false, "minecraft:overworld", &["is_overworld", "is_river"]),
        ("minecraft:frozen_river", 0.0, 0.5, true, false, "minecraft:overworld", &["is_overworld", "is_river"]),
        ("minecraft:beach", 0.8, 0.4, true, false, "minecraft:overworld", &["is_overworld", "is_beach"]),
        ("minecraft:snowy_beach", 0.05, 0.3, true, false, "minecraft:overworld", &["is_overworld", "is_beach"]),
        ("minecraft:stony_shore", 0.2, 0.3, true, false, "minecraft:overworld", &["is_overworld"]),
        ("minecraft:warm_ocean", 0.5, 0.5, true, false, "minecraft:overworld", &["is_overworld", "is_ocean"]),
        ("minecraft:lukewarm_ocean", 0.5, 0.5, true, false, "minecraft:overworld", &["is_overworld", "is_ocean"]),
        ("minecraft:deep_lukewarm_ocean", 0.5, 0.5, true, false, "minecraft:overworld", &["is_overworld", "is_ocean", "is_deep_ocean"]),
        ("minecraft:ocean", 0.5, 0.5, true, false, "minecraft:overworld", &["is_overworld", "is_ocean"]),
        ("minecraft:deep_ocean", 0.5, 0.5, true, false, "minecraft:overworld", &["is_overworld", "is_ocean", "is_deep_ocean"]),
        ("minecraft:cold_ocean", 0.5, 0.5, true, false, "minecraft:overworld", &["is_overworld", "is_ocean"]),
        ("minecraft:deep_cold_ocean", 0.5, 0.5, true, false, "minecraft:overworld", &["is_overworld", "is_ocean", "is_deep_ocean"]),
        ("minecraft:frozen_ocean", 0.0, 0.5, true, true, "minecraft:overworld", &["is_overworld", "is_ocean"]),
        ("minecraft:deep_frozen_ocean", 0.0, 0.5, true, true, "minecraft:overworld", &["is_overworld", "is_ocean", "is_deep_ocean"]),
        ("minecraft:mushroom_fields", 0.9, 1.0, true, false, "minecraft:overworld", &["is_overworld"]),
        ("minecraft:dripstone_caves", 0.8, 0.4, true, false, "minecraft:overworld", &["is_overworld"]),
        ("minecraft:lush_caves", 0.5, 0.5, true, false, "minecraft:overworld", &["is_overworld"]),
        ("minecraft:deep_dark", 0.8, 0.4, true, false, "minecraft:overworld", &["is_overworld"]),
        ("minecraft:nether_wastes", 2.0, 0.0, false, false, "minecraft:the_nether", &["is_nether"]),
        ("minecraft:warped_forest", 2.0, 0.0, false, false, "minecraft:the_nether", &["is_nether"]),
        ("minecraft:crimson_forest", 2.0, 0.0, false, false, "minecraft:the_nether", &["is_nether"]),
        ("minecraft:soul_sand_valley", 2.0, 0.0, false, false, "minecraft:the_nether", &["is_nether"]),
        ("minecraft:basalt_deltas", 2.0, 0.0, false, false, "minecraft:the_nether", &["is_nether"]),
        ("minecraft:the_end", 0.5, 0.5, false, false, "minecraft:the_end", &["is_end"]),
        ("minecraft:end_highlands", 0.5, 0.5, false, false, "minecraft:the_end", &["is_end"]),
        ("minecraft:end_midlands", 0.5, 0.5, false, false, "minecraft:the_end", &["is_end"]),
        ("minecraft:small_end_islands", 0.5, 0.5, false, false, "minecraft:the_end", &["is_end"]),
        ("minecraft:end_barrens", 0.5, 0.5, false, false, "minecraft:the_end", &["is_end"]),
    ];

    entries
        .iter()
        .map(|&(id, temperature, downfall, has_precipitation, frozen, dimension, tags)| BiomeInfo {
            id: id.to_string(),
            name: format_biome_name(id),
            source: biome_source_mod(id).to_string(),
            temperature,
            downfall,
            has_precipitation,
            frozen,
            dimension: dimension.to_string(),
            tags: tags.iter().map(|t| (*t).to_string()).collect(),
        })
        .collect()
}

/// Compass needle spring-wobble state matching `NaturesCompassClient$1`.
#[derive(Clone, Debug, Default)]
pub struct NeedleState {
    pub rotation: f64,
    pub rota: f64,
    pub last_update_tick: i64,
}

impl NeedleState {
    /// Positive modulo matching Minecraft's `Mth.positiveModulo`.
    pub fn positive_modulo_f64(value: f64, modulus: f64) -> f64 {
        ((value % modulus) + modulus) % modulus
    }

    /// Raw target angle in radians from player position & yaw toward `(target_x, target_z)`.
    pub fn angle_to_target(
        player_x: f64,
        player_z: f64,
        player_yaw_deg: f32,
        target_x: i32,
        target_z: i32,
    ) -> f64 {
        let dx = (f64::from(target_x) + 0.5) - player_x;
        let dz = (f64::from(target_z) + 0.5) - player_z;
        let yaw_norm = Self::positive_modulo_f64(f64::from(player_yaw_deg) / 360.0, 1.0);
        let target_rad = dz.atan2(dx) / TAU;
        (0.5 - (yaw_norm - 0.25 - target_rad)) * TAU
    }

    /// Advance the compass spring wobble by one tick.
    pub fn wobble(&mut self, tick: i64, target_angle_rad: f64) -> f64 {
        if tick != self.last_update_tick {
            self.last_update_tick = tick;
            let mut diff = target_angle_rad - self.rotation;
            diff = Self::positive_modulo_f64(diff + PI, TAU) - PI;
            diff = diff.clamp(-1.0, 1.0);
            self.rota += diff * 0.1;
            self.rota *= 0.8;
            self.rotation = Self::positive_modulo_f64(self.rotation + self.rota, TAU);
        }
        self.rotation
    }

    /// Compute the normalized `[0.0, 1.0)` `naturescompass:angle` model property value.
    pub fn property_value(
        &mut self,
        data: &CompassData,
        current_dim: &str,
        player_pos: [f64; 3],
        player_yaw_deg: f32,
        tick: i64,
    ) -> f32 {
        let raw = if data.state == CompassState::Found && data.in_dimension(current_dim) {
            Self::angle_to_target(
                player_pos[0],
                player_pos[2],
                player_yaw_deg,
                data.found_x,
                data.found_z,
            )
        } else {
            // Spin gently while searching, or rest pointing away when inactive/not found.
            if data.state == CompassState::Searching {
                (tick as f64) * 0.35
            } else {
                0.0
            }
        };
        let wobbled = if data.state == CompassState::Found && data.in_dimension(current_dim) {
            self.wobble(tick, raw)
        } else {
            Self::positive_modulo_f64(raw, TAU)
        };
        Self::positive_modulo_f64(wobbled / TAU, 1.0) as f32
    }

    /// Map a normalized `[0.0, 1.0)` angle property to its exact sprite frame index (`0..=31`).
    pub fn frame_from_property(angle: f32) -> usize {
        let a = Self::positive_modulo_f64(f64::from(angle), 1.0);
        if a < 0.015625 || a >= 0.984375 {
            return 16;
        }
        let step = ((a + 0.015625) * 32.0).floor() as usize;
        (16 + step) % 32
    }
}

/// Fix CamelCase biome names by inserting missing spaces (`"ForestHills"` -> `"Forest Hills"`).
pub fn fix_biome_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    let chars: Vec<char> = name.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if i > 0 && c.is_ascii_uppercase() && chars[i - 1].is_ascii_lowercase() {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Compute item durability bar `(width_0_to_13, rgb_color)` matching `NaturesCompassItem`.
/// Returns `None` when durability is disabled or the compass is undamaged.
pub fn bar_width_and_color(data: &CompassData, config: &CompassConfig) -> Option<(i32, u32)> {
    let max = config.compass_durability;
    if max <= 0 || data.damage <= 0 {
        return None;
    }
    let ratio = (data.damage as f32 / max as f32).clamp(0.0, 1.0);
    let width = ((13.0 * (1.0 - ratio)).round() as i32).clamp(0, 13);
    // Vanilla HSV damage bar gradient: hue 1/3 (green) -> 0 (red).
    let hue = ((1.0 - ratio) / 3.0).max(0.0);
    let color = hsv_to_rgb_u32(hue, 1.0, 1.0);
    Some((width, color))
}

fn hsv_to_rgb_u32(h: f32, s: f32, v: f32) -> u32 {
    let h6 = (h.rem_euclid(1.0)) * 6.0;
    let sector = h6.floor() as i32;
    let f = h6 - sector as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match sector % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    let ri = (r * 255.0).round().clamp(0.0, 255.0) as u32;
    let gi = (g * 255.0).round().clamp(0.0, 255.0) as u32;
    let bi = (b * 255.0).round().clamp(0.0, 255.0) as u32;
    (ri << 16) | (gi << 8) | bi
}

/// True if a crafting grid's non-empty items match the `repair_natures_compass` recipe:
/// exactly one `naturescompass:naturescompass` and one `minecraft:compass`.
pub fn is_repair_grid<'a>(items: impl IntoIterator<Item = &'a str>) -> bool {
    let mut nc = 0usize;
    let mut vanilla_compass = 0usize;
    let mut other = 0usize;
    for id in items {
        if id == ITEM_ID {
            nc += 1;
        } else if id == "minecraft:compass" {
            vanilla_compass += 1;
        } else {
            other += 1;
        }
    }
    nc == 1 && vanilla_compass == 1 && other == 0
}

/// A single HUD overlay line with its color (`OVERLAY_LABEL_COLOR` or `OVERLAY_VALUE_COLOR`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayEntry {
    pub text: String,
    pub color: u32,
    pub line_offset: i32,
}

/// Decide whether the HUD overlay should draw given config and client UI state.
///
/// Mirrors `NaturesCompassOverlay.render()`: hides when HUD is hidden, hides on F3
/// unless `display_with_f3` is enabled, hides on non-chat screens, and hides on the
/// chat screen unless `display_with_chat_open` is enabled.
pub fn should_draw_overlay(
    config: &CompassConfig,
    hud_visible: bool,
    debug_visible: bool,
    current_screen_id: Option<&str>,
) -> bool {
    if !hud_visible {
        return false;
    }
    if !config.display_with_f3 && debug_visible {
        return false;
    }
    if let Some(screen_id) = current_screen_id {
        return config.display_with_chat_open && screen_id == "chat";
    }
    true
}

/// Build colored HUD overlay entries matching `NaturesCompassOverlay`'s exact layout & colors.
pub fn overlay_entries(
    data: &CompassData,
    player_x: i32,
    player_z: i32,
    config: &CompassConfig,
) -> Vec<OverlayEntry> {
    if data.state == CompassState::Inactive {
        return Vec::new();
    }
    let display_biome = |id: &str| {
        let name = format_biome_name(id);
        if config.fix_biome_names {
            fix_biome_name(&name)
        } else {
            name
        }
    };
    let mut out = Vec::new();
    let mut push_pair = |label: &str, value: String, base: i32| {
        out.push(OverlayEntry {
            text: label.to_string(),
            color: OVERLAY_LABEL_COLOR,
            line_offset: base,
        });
        out.push(OverlayEntry {
            text: value,
            color: OVERLAY_VALUE_COLOR,
            line_offset: base + 1,
        });
    };
    match data.state {
        CompassState::Inactive => {}
        CompassState::Searching => {
            push_pair("Status", "Searching".to_string(), 0);
            if let Some(ref b) = data.biome_id {
                push_pair("Biome", display_biome(b), 3);
            }
            if data.search_radius >= 0 {
                push_pair("Radius", data.search_radius.to_string(), 6);
            }
        }
        CompassState::Found => {
            push_pair("Status", "Found".to_string(), 0);
            if let Some(ref b) = data.biome_id {
                push_pair("Biome", display_biome(b), 3);
            }
            if config.display_coordinates && data.display_coords {
                push_pair(
                    "Coordinates",
                    format!("{}, {}, {}", data.found_x, data.found_y, data.found_z),
                    6,
                );
                push_pair("Distance", data.distance_to(player_x, player_z).to_string(), 9);
            }
        }
        CompassState::NotFound => {
            push_pair("Status", "Not Found".to_string(), 0);
            if let Some(ref b) = data.biome_id {
                push_pair("Biome", display_biome(b), 3);
            }
            if data.search_radius >= 0 {
                push_pair("Radius", data.search_radius.to_string(), 6);
            }
            if data.samples >= 0 {
                push_pair("Samples", data.samples.to_string(), 9);
            }
        }
    }
    out
}

/// Build the HUD overlay lines matching `NaturesCompassOverlay`.
pub fn overlay_lines(
    data: &CompassData,
    player_x: i32,
    player_z: i32,
    config: &CompassConfig,
) -> Vec<String> {
    if data.state == CompassState::Inactive {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let display_biome = |id: &str| {
        let name = format_biome_name(id);
        if config.fix_biome_names {
            fix_biome_name(&name)
        } else {
            name
        }
    };
    if let Some(ref biome) = data.biome_id {
        lines.push(format!("Biome: {}", display_biome(biome)));
    }
    lines.push(format!("Status: {}", data.state.label()));
    match data.state {
        CompassState::Found => {
            if config.display_coordinates && data.display_coords {
                lines.push(format!(
                    "Coordinates: {}, {}, {}",
                    data.found_x, data.found_y, data.found_z
                ));
                lines.push(format!("Distance: {}", data.distance_to(player_x, player_z)));
            }
            if let Some(ref dim) = data.dimension {
                lines.push(format!("Dimension: {}", format_biome_name(dim)));
            }
        }
        CompassState::Searching => {
            if data.search_radius >= 0 {
                lines.push(format!("Radius: {}", data.search_radius));
            }
        }
        CompassState::NotFound => {
            if data.search_radius >= 0 {
                lines.push(format!("Radius: {}", data.search_radius));
            }
            if data.samples >= 0 {
                lines.push(format!("Samples: {}", data.samples));
            }
        }
        CompassState::Inactive => {}
    }
    lines
}

/// Format tooltip lines for a Nature's Compass stack.
pub fn tooltip_lines(data: &CompassData, config: &CompassConfig) -> Vec<String> {
    let mut lines = Vec::new();
    match data.state {
        CompassState::Inactive => {
            lines.push("Status: Inactive".to_string());
            lines.push("Use or /naturescompass search <biome>".to_string());
        }
        CompassState::Searching => {
            if let Some(ref b) = data.biome_id {
                lines.push(format!("Biome: {}", format_biome_name(b)));
            }
            lines.push("Status: Searching...".to_string());
        }
        CompassState::Found => {
            if let Some(ref b) = data.biome_id {
                lines.push(format!("Biome: {}", format_biome_name(b)));
            }
            lines.push("Status: Found".to_string());
            if config.display_coordinates && data.display_coords {
                lines.push(format!(
                    "Coordinates: {}, {}, {}",
                    data.found_x, data.found_y, data.found_z
                ));
            }
            if let Some(ref d) = data.dimension {
                lines.push(format!("Dimension: {}", format_biome_name(d)));
            }
        }
        CompassState::NotFound => {
            if let Some(ref b) = data.biome_id {
                lines.push(format!("Biome: {}", format_biome_name(b)));
            }
            lines.push("Status: Not Found".to_string());
        }
    }
    if let Some(left) = data.remaining_durability(config) {
        lines.push(format!("Durability: {}/{}", left, config.compass_durability));
    }
    lines
}
