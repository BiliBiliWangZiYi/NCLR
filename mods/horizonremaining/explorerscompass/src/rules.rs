//! Pure domain rules for Explorer's Compass (`explorerscompass`).
//!
//! Zero Horizon types — independently unit-tested in `tests/logic/`.
//! Implements the exact constants, configuration defaults, state machine,
//! structure filtering/sorting/XP costs, wildcard matching, compass needle
//! angle & wobble math, safe teleport height scan, HUD/tooltip formatting,
//! and client/server payload codecs matching `ExplorersCompass-1.21.1-3.4.0-neoforge`.

use std::f64::consts::{PI, TAU};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "explorerscompass";

/// Full registry id of the Explorer's Compass item.
pub const ITEM_ID: &str = "explorerscompass:explorerscompass";

/// Custom item model node id selecting one of the 32 compass needle frames.
pub const ANGLE_MODEL_ID: &str = "explorerscompass:angle";

/// Custom network payload channel id for compass screen <-> server actions.
pub const CHANNEL_ID: &str = "explorerscompass:compass";

/// Custom mod screen id opened when right-clicking the Explorer's Compass.
pub const SCREEN_ID: &str = "explorerscompass:search";

/// NBT / data component names matching `ExplorersCompass.java`.
pub const COMP_STRUCTURE_ID: &str = "explorerscompass:structure_id";
pub const COMP_COMPASS_STATE: &str = "explorerscompass:compass_state";
pub const COMP_FOUND_X: &str = "explorerscompass:found_x";
pub const COMP_FOUND_Z: &str = "explorerscompass:found_z";
pub const COMP_SEARCH_RADIUS: &str = "explorerscompass:search_radius";
pub const COMP_SAMPLES: &str = "explorerscompass:samples";
pub const COMP_DISPLAY_COORDS: &str = "explorerscompass:display_coords";
pub const COMP_IS_GROUP: &str = "explorerscompass:is_group";
pub const COMP_PREV_POS: &str = "explorerscompass:prev_pos";
pub const COMP_DAMAGE: &str = "explorerscompass:damage";

/// All 10 data component IDs to register in `Hooks::component_types`.
pub const COMPONENT_IDS: [&str; 10] = [
    COMP_STRUCTURE_ID,
    COMP_COMPASS_STATE,
    COMP_FOUND_X,
    COMP_FOUND_Z,
    COMP_SEARCH_RADIUS,
    COMP_SAMPLES,
    COMP_DISPLAY_COORDS,
    COMP_IS_GROUP,
    COMP_PREV_POS,
    COMP_DAMAGE,
];

/// Radius reporting rounding step from `StructureSearchWorker.java` (250 blocks).
pub const RADIUS_ROUND_STEP: i32 = 250;

/// Maximum XP levels allowed by `ConfigHandler.General.defaultXpLevels` and overrides.
pub const MAX_XP_LEVELS: i32 = 3;

/// Number of needle texture frames (`explorerscompass_00` .. `explorerscompass_31`).
pub const COMPASS_FRAME_COUNT: usize = 32;

/// Validate a resource-location-like identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Normalize a structure identifier: prepend `minecraft:` if no namespace is given.
pub fn normalize_structure_id(raw: &str) -> String {
    let s = raw.trim().to_ascii_lowercase();
    if s.contains(':') {
        s
    } else {
        format!("minecraft:{s}")
    }
}

/// State of an Explorer's Compass matching `com.chaosthedude.explorerscompass.util.CompassState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompassState {
    #[default]
    Inactive = 0,
    Searching = 1,
    Found = 2,
    NotFound = 3,
}

impl CompassState {
    pub fn id(self) -> i32 {
        self as i32
    }

    pub fn from_id(id: i32) -> Self {
        match id {
            1 => Self::Searching,
            2 => Self::Found,
            3 => Self::NotFound,
            _ => Self::Inactive,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Inactive => "Inactive",
            Self::Searching => "Searching",
            Self::Found => "Found",
            Self::NotFound => "Not Found",
        }
    }

    pub fn translation_key(self) -> &'static str {
        match self {
            Self::Inactive => "string.explorerscompass.inactive",
            Self::Searching => "string.explorerscompass.searching",
            Self::Found => "string.explorerscompass.found",
            Self::NotFound => "string.explorerscompass.notFound",
        }
    }
}

/// HUD overlay side matching `OverlaySide`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlaySide {
    #[default]
    Left,
    Right,
}

impl OverlaySide {
    pub fn parse(s: &str) -> Self {
        if s.eq_ignore_ascii_case("RIGHT") {
            Self::Right
        } else {
            Self::Left
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "LEFT",
            Self::Right => "RIGHT",
        }
    }
}

/// Sort modes matching `com.chaosthedude.explorerscompass.sorting.*`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortMode {
    #[default]
    Name,
    Group,
    Source,
    Dimension,
    XpLevels,
}

impl SortMode {
    pub const ALL: [SortMode; 5] = [
        Self::Name,
        Self::Group,
        Self::Source,
        Self::Dimension,
        Self::XpLevels,
    ];

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Group,
            2 => Self::Source,
            3 => Self::Dimension,
            4 => Self::XpLevels,
            _ => Self::Name,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Name => Self::Group,
            Self::Group => Self::Source,
            Self::Source => Self::Dimension,
            Self::Dimension => Self::XpLevels,
            Self::XpLevels => Self::Name,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Group => "Group",
            Self::Source => "Source",
            Self::Dimension => "Dimension",
            Self::XpLevels => "Levels",
        }
    }
}

/// General + Client configuration matching `ConfigHandler.java` exact defaults and ranges.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Allows teleporting to a located structure when creative, opped, or cheats enabled.
    pub allow_teleport: bool,
    /// Max times a player can search for the next instance (`0..=10000`, default `100`).
    pub max_next_searches: i32,
    /// Whether precise coordinates and distance appear on the HUD (default `true`).
    pub display_coordinates: bool,
    /// Maximum search radius in blocks (`0..=1_000_000`, default `10000`).
    pub max_radius: i32,
    /// Wildcard blacklist patterns (`*` = any chars, `?` = single char).
    pub structure_blacklist: Vec<String>,
    /// Default XP levels consumed per search (`0..=3`, default `0`).
    pub default_xp_levels: i32,
    /// Overrides formatted `"pattern,levels"` (levels clamped `0..=3`).
    pub xp_level_overrides: Vec<String>,
    /// Max samples per search (`0..=100_000_000`, default `100_000`).
    pub max_samples: i32,
    /// Max uses before the compass breaks (`0..=10000`, `0` = unbreakable).
    pub compass_durability: i32,
    /// Client: display HUD overlay while chat is open (default `true`).
    pub display_with_chat_open: bool,
    /// Client: translate structure names before title-casing (default `true`).
    pub translate_structure_names: bool,
    /// Client: HUD overlay side (default `Left`).
    pub overlay_side: OverlaySide,
    /// Client: HUD overlay line offset (`0..=50`, default `1`).
    pub overlay_line_offset: i32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            allow_teleport: true,
            max_next_searches: 100,
            display_coordinates: true,
            max_radius: 10_000,
            structure_blacklist: Vec::new(),
            default_xp_levels: 0,
            xp_level_overrides: Vec::new(),
            max_samples: 100_000,
            compass_durability: 0,
            display_with_chat_open: true,
            translate_structure_names: true,
            overlay_side: OverlaySide::Left,
            overlay_line_offset: 1,
        }
    }
}

impl Config {
    /// Clamp numeric settings to upstream `ModConfigSpec` bounds.
    pub fn clamped(mut self) -> Self {
        self.max_next_searches = self.max_next_searches.clamp(0, 10_000);
        self.max_radius = self.max_radius.clamp(0, 1_000_000);
        self.default_xp_levels = self.default_xp_levels.clamp(0, MAX_XP_LEVELS);
        self.max_samples = self.max_samples.clamp(0, 100_000_000);
        self.compass_durability = self.compass_durability.clamp(0, 10_000);
        self.overlay_line_offset = self.overlay_line_offset.clamp(0, 50);
        self
    }

    pub fn is_structure_allowed(&self, structure_id: &str) -> bool {
        is_structure_allowed(structure_id, &self.structure_blacklist)
    }

    pub fn xp_levels_for(&self, structure_id: &str) -> i32 {
        xp_levels_for_structure(structure_id, self.default_xp_levels, &self.xp_level_overrides)
    }
}

/// Wildcard pattern match equivalent to `StructureUtils.convertToRegex`.
///
/// `*` matches zero or more characters; `?` matches any single character;
/// all other characters match literally against the full string.
pub fn wildcard_matches(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti: usize = 0;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            pi += 1;
            star_ti = ti;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Returns true if `structure_id` does not match any blacklist wildcard pattern.
pub fn is_structure_allowed(structure_id: &str, blacklist: &[String]) -> bool {
    !blacklist.iter().any(|pat| wildcard_matches(pat.trim(), structure_id))
}

/// Parse `"pattern,levels"` override entries, matching `StructureUtils.parseXpLevelOverridesConfig`.
pub fn parse_xp_level_overrides(overrides: &[String]) -> Vec<(String, i32)> {
    let mut out = Vec::new();
    for raw in overrides {
        let mut parts = raw.split(',');
        let (Some(pat), Some(lvl_s), None) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let pat = pat.trim();
        if pat.is_empty() {
            continue;
        }
        if let Ok(lvl) = lvl_s.trim().parse::<i32>() {
            out.push((pat.to_string(), lvl.clamp(0, MAX_XP_LEVELS)));
        }
    }
    out
}

/// Compute the XP level cost for searching `structure_id`. First matching override wins; capped at 3.
pub fn xp_levels_for_structure(structure_id: &str, default_levels: i32, overrides: &[String]) -> i32 {
    let default_clamped = default_levels.clamp(0, MAX_XP_LEVELS);
    for (pat, lvl) in parse_xp_level_overrides(overrides) {
        if wildcard_matches(&pat, structure_id) {
            return lvl.clamp(0, MAX_XP_LEVELS);
        }
    }
    default_clamped
}

/// Horizontal Euclidean distance truncated to `i32`, matching `StructureUtils.getHorizontalDistanceToLocation`.
pub fn horizontal_distance(x1: i32, z1: i32, x2: i32, z2: i32) -> i32 {
    let dx = f64::from(x1) - f64::from(x2);
    let dz = f64::from(z1) - f64::from(z2);
    (dx * dx + dz * dz).sqrt() as i32
}

/// Round search radius up/nearest to a step (upstream uses step = 250).
pub fn round_radius(radius: i32, step: i32) -> i32 {
    if step <= 0 {
        return radius.max(0);
    }
    ((radius.max(0) + step / 2) / step) * step
}

/// Known vanilla English structure display names extracted from `assets/explorerscompass/lang/en_us.json`.
pub fn known_structure_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "minecraft:bastion_remnant" => "Bastion Remnant",
        "minecraft:buried_treasure" => "Buried Treasure",
        "minecraft:desert_pyramid" => "Desert Pyramid",
        "minecraft:end_city" | "minecraft:endcity" => "End City",
        "minecraft:fortress" => "Fortress",
        "minecraft:igloo" => "Igloo",
        "minecraft:jungle_pyramid" => "Jungle Pyramid",
        "minecraft:mansion" => "Mansion",
        "minecraft:mineshaft" => "Mineshaft",
        "minecraft:mineshaft_mesa" => "Mineshaft Mesa",
        "minecraft:monument" => "Monument",
        "minecraft:nether_fossil" => "Nether Fossil",
        "minecraft:ocean_ruin" => "Ocean Ruin",
        "minecraft:ocean_ruin_cold" => "Ocean Ruin Cold",
        "minecraft:ocean_ruin_warm" => "Ocean Ruin Warm",
        "minecraft:pillager_outpost" => "Pillager Outpost",
        "minecraft:ruined_portal" => "Ruined Portal",
        "minecraft:ruined_portal_desert" => "Ruined Portal Desert",
        "minecraft:ruined_portal_jungle" => "Ruined Portal Jungle",
        "minecraft:ruined_portal_mountain" => "Ruined Portal Mountain",
        "minecraft:ruined_portal_nether" => "Ruined Portal Nether",
        "minecraft:ruined_portal_ocean" => "Ruined Portal Ocean",
        "minecraft:ruined_portal_swamp" => "Ruined Portal Swamp",
        "minecraft:shipwreck" => "Shipwreck",
        "minecraft:shipwreck_beached" => "Shipwreck Beached",
        "minecraft:stronghold" => "Stronghold",
        "minecraft:swamp_hut" => "Swamp Hut",
        "minecraft:village" => "Village",
        "minecraft:village_desert" => "Village Desert",
        "minecraft:village_plains" => "Village Plains",
        "minecraft:village_savanna" => "Village Savanna",
        "minecraft:village_snowy" => "Village Snowy",
        "minecraft:village_taiga" => "Village Taiga",
        _ => return None,
    })
}

/// Format a structure id into a human-friendly display name matching `StructureUtils.getPrettyStructureName`.
pub fn pretty_structure_name(id: &str, translate: bool) -> String {
    if translate
        && let Some(name) = known_structure_name(id)
    {
        return name.to_string();
    }
    let path = id.split_once(':').map_or(id, |(_, p)| p);
    let mut out = String::with_capacity(path.len());
    let mut first_word = true;
    for part in path.split(|c: char| c == '_' || c == '/' || c == '-') {
        if part.is_empty() {
            continue;
        }
        if !first_word {
            out.push(' ');
        }
        first_word = false;
        let mut chars = part.chars();
        if let Some(ch) = chars.next() {
            for upper in ch.to_uppercase() {
                out.push(upper);
            }
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() {
        id.to_string()
    } else {
        out
    }
}

/// Human-friendly mod/source name derived from a structure id's namespace.
pub fn structure_source(id: &str) -> String {
    let ns = id.split_once(':').map_or("minecraft", |(ns, _)| ns);
    let mut chars = ns.chars();
    match chars.next() {
        Some(c) => {
            let mut s = String::with_capacity(ns.len());
            for up in c.to_uppercase() {
                s.push(up);
            }
            s.push_str(chars.as_str());
            s
        }
        None => "Unknown".to_string(),
    }
}

/// An entry shown in the structure search list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructureEntry {
    pub id: String,
    pub group: String,
    pub dimension: String,
    pub xp_levels: i32,
}

impl StructureEntry {
    pub fn name(&self, translate: bool) -> String {
        pretty_structure_name(&self.id, translate)
    }

    pub fn source(&self) -> String {
        structure_source(&self.id)
    }
}

/// Filter entries by case-insensitive substring query and sort according to `mode`.
pub fn filter_and_sort(
    entries: &[StructureEntry],
    query: &str,
    mode: SortMode,
    translate: bool,
) -> Vec<StructureEntry> {
    let q = query.trim().to_ascii_lowercase();
    let mut filtered: Vec<StructureEntry> = entries
        .iter()
        .filter(|e| {
            if q.is_empty() {
                return true;
            }
            e.id.to_ascii_lowercase().contains(&q)
                || e.name(translate).to_ascii_lowercase().contains(&q)
                || e.group.to_ascii_lowercase().contains(&q)
                || e.source().to_ascii_lowercase().contains(&q)
                || e.dimension.to_ascii_lowercase().contains(&q)
        })
        .cloned()
        .collect();

    filtered.sort_by(|a, b| {
        let primary = match mode {
            SortMode::Name => a.name(translate).to_ascii_lowercase().cmp(&b.name(translate).to_ascii_lowercase()),
            SortMode::Group => a.group.to_ascii_lowercase().cmp(&b.group.to_ascii_lowercase()),
            SortMode::Source => a.source().to_ascii_lowercase().cmp(&b.source().to_ascii_lowercase()),
            SortMode::Dimension => a.dimension.to_ascii_lowercase().cmp(&b.dimension.to_ascii_lowercase()),
            SortMode::XpLevels => a.xp_levels.cmp(&b.xp_levels),
        };
        primary.then_with(|| a.name(translate).to_ascii_lowercase().cmp(&b.name(translate).to_ascii_lowercase()))
    });
    filtered
}

/// Persistent compass state mirroring all 10 upstream `DataComponentType`s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompassData {
    pub structure_id: Option<String>,
    pub state: CompassState,
    pub found_x: i32,
    pub found_z: i32,
    pub search_radius: i32,
    pub samples: i32,
    pub display_coords: bool,
    pub is_group: bool,
    pub prev_pos: Vec<[i32; 2]>,
    pub damage: i32,
}

impl Default for CompassData {
    fn default() -> Self {
        Self {
            structure_id: None,
            state: CompassState::Inactive,
            found_x: 0,
            found_z: 0,
            search_radius: -1,
            samples: -1,
            display_coords: true,
            is_group: false,
            prev_pos: Vec::new(),
            damage: 0,
        }
    }
}

impl CompassData {
    pub fn is_broken(&self, max_durability: i32) -> bool {
        max_durability > 0 && self.damage >= max_durability
    }

    pub fn damage_once(&mut self, max_durability: i32) {
        if max_durability > 0 {
            self.damage = (self.damage + 1).min(max_durability);
        }
    }

    pub fn repair(&mut self) {
        self.damage = 0;
    }

    /// Durability bar width in `[0, 13]` matching `Item.getBarWidth`.
    pub fn bar_width(&self, max_durability: i32) -> i32 {
        if max_durability <= 0 {
            return 13;
        }
        let rem = (max_durability - self.damage).max(0);
        ((rem as f64 / max_durability as f64) * 13.0).round() as i32
    }

    /// Durability bar RGB color matching HSV ramp from red (empty) to green (full).
    pub fn bar_color(&self, max_durability: i32) -> u32 {
        if max_durability <= 0 {
            return 0x00FF00;
        }
        let f = ((max_durability - self.damage).max(0) as f64 / max_durability as f64).clamp(0.0, 1.0);
        let h = f / 3.0; // 0.0 (red) -> 0.333 (green)
        hsv_to_rgb(h, 1.0, 1.0)
    }

    pub fn is_bar_visible(&self, max_durability: i32) -> bool {
        max_durability > 0 && self.damage > 0
    }

    pub fn begin_search(&mut self, structure_id: String, is_group: bool, display_coords: bool) {
        if self.structure_id.as_deref() != Some(structure_id.as_str()) {
            self.prev_pos.clear();
        }
        self.structure_id = Some(structure_id);
        self.state = CompassState::Searching;
        self.is_group = is_group;
        self.display_coords = display_coords;
        self.search_radius = 0;
        self.samples = 0;
    }

    pub fn record_found(
        &mut self,
        structure_id: String,
        x: i32,
        z: i32,
        radius: i32,
        samples: i32,
        is_group: bool,
        display_coords: bool,
        max_durability: i32,
        max_next_searches: i32,
    ) {
        self.structure_id = Some(structure_id);
        self.state = CompassState::Found;
        self.found_x = x;
        self.found_z = z;
        self.search_radius = radius;
        self.samples = samples;
        self.is_group = is_group;
        self.display_coords = display_coords;
        if !self.prev_pos.contains(&[x, z]) {
            self.prev_pos.push([x, z]);
            if max_next_searches > 0 && self.prev_pos.len() > max_next_searches as usize {
                let overflow = self.prev_pos.len() - max_next_searches as usize;
                self.prev_pos.drain(0..overflow);
            } else if max_next_searches == 0 {
                self.prev_pos.clear();
            }
        }
        self.damage_once(max_durability);
    }

    pub fn record_not_found(
        &mut self,
        structure_id: String,
        radius: i32,
        samples: i32,
        is_group: bool,
        display_coords: bool,
    ) {
        self.structure_id = Some(structure_id);
        self.state = CompassState::NotFound;
        self.search_radius = radius;
        self.samples = samples;
        self.is_group = is_group;
        self.display_coords = display_coords;
    }

    pub fn reset(&mut self) {
        self.structure_id = None;
        self.state = CompassState::Inactive;
        self.found_x = 0;
        self.found_z = 0;
        self.search_radius = -1;
        self.samples = -1;
        self.is_group = false;
        self.prev_pos.clear();
    }
}

fn hsv_to_rgb(h: f64, s: f64, v: f64) -> u32 {
    let i = (h * 6.0).floor() as i32;
    let f = h * 6.0 - i as f64;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    let ri = (r * 255.0).round() as u32;
    let gi = (g * 255.0).round() as u32;
    let bi = (b * 255.0).round() as u32;
    (ri << 16) | (gi << 8) | bi
}

/// Compact serialization for `prev_pos` (`"x,z;x,z"`).
pub fn format_prev_pos(positions: &[[i32; 2]]) -> String {
    let mut out = String::new();
    for (i, [x, z]) in positions.iter().enumerate() {
        if i > 0 {
            out.push(';');
        }
        out.push_str(&format!("{x},{z}"));
    }
    out
}

/// Parse `"x,z;x,z"` back into coordinate pairs, ignoring malformed entries.
pub fn parse_prev_pos(raw: &str) -> Vec<[i32; 2]> {
    let mut out = Vec::new();
    for pair in raw.split(';') {
        let pair = pair.trim();
        if pair.is_empty() {
            continue;
        }
        let mut parts = pair.split(',');
        if let (Some(xs), Some(zs), None) = (parts.next(), parts.next(), parts.next())
            && let (Ok(x), Ok(z)) = (xs.trim().parse::<i32>(), zs.trim().parse::<i32>())
        {
            out.push([x, z]);
        }
    }
    out
}

/// Matches `PlayerUtils.canTeleport`.
pub fn can_teleport(
    allow_teleport_cfg: bool,
    is_creative: bool,
    permission_level: u8,
    cheats_enabled: bool,
) -> bool {
    allow_teleport_cfg && (is_creative || permission_level >= 2 || cheats_enabled)
}

/// Matches `TeleportPacket.isFree`: air, fire, liquids, and replaceable vegetation/cover.
/// Used both to verify feet/head space is passable and to reject standing on fire, liquids,
/// or non-solid replaceable blocks.
pub fn is_teleport_free_block(id: &str) -> bool {
    matches!(
        id,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:water"
            | "minecraft:lava"
            | "minecraft:bubble_column"
            | "minecraft:fire"
            | "minecraft:soul_fire"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
            | "minecraft:short_dry_grass"
            | "minecraft:tall_dry_grass"
            | "minecraft:snow"
            | "minecraft:vine"
            | "minecraft:glow_lichen"
            | "minecraft:hanging_roots"
            | "minecraft:seagrass"
            | "minecraft:tall_seagrass"
            | "minecraft:kelp"
            | "minecraft:kelp_plant"
            | "minecraft:light"
            | "minecraft:structure_void"
    )
}

/// Safe teleport Y search matching `TeleportPacket.findValidTeleportHeight`:
/// expands outward from `sea_level` (`up = sea_level + i`, `down = sea_level - i`).
pub fn find_safe_y<F>(sea_level: i32, min_y: i32, max_y: i32, mut is_valid: F) -> i32
where
    F: FnMut(i32) -> bool,
{
    let mut up = sea_level;
    let mut down = sea_level;
    while up <= max_y || down >= min_y {
        if up <= max_y && is_valid(up) {
            return up;
        }
        if down != up && down >= min_y && is_valid(down) {
            return down;
        }
        up += 1;
        down -= 1;
    }
    sea_level.clamp(min_y, max_y)
}

/// Generate candidate search origins around `player_pos` on a growing spiral so "Search for Next"
/// can locate distinct instances via `LevelRef::find_nearest_structure` without skipping support.
pub fn next_search_origins(player_pos: [i32; 3], step_blocks: i32, rings: i32) -> Vec<[i32; 3]> {
    let mut out = vec![player_pos];
    let step = step_blocks.max(256);
    for r in 1..=rings.max(0) {
        let d = r * step;
        out.push([player_pos[0] + d, player_pos[1], player_pos[2]]);
        out.push([player_pos[0] - d, player_pos[1], player_pos[2]]);
        out.push([player_pos[0], player_pos[1], player_pos[2] + d]);
        out.push([player_pos[0], player_pos[1], player_pos[2] - d]);
        out.push([player_pos[0] + d, player_pos[1], player_pos[2] + d]);
        out.push([player_pos[0] - d, player_pos[1], player_pos[2] + d]);
        out.push([player_pos[0] + d, player_pos[1], player_pos[2] - d]);
        out.push([player_pos[0] - d, player_pos[1], player_pos[2] - d]);
    }
    out
}

/// Angle in radians from holder position to target `(x, z)`, matching `ExplorersCompassClient$1.getAngle`.
pub fn target_angle_rad(player_x: f64, player_z: f64, target_x: i32, target_z: i32) -> f64 {
    (f64::from(target_z) - player_z).atan2(f64::from(target_x) - player_x)
}

/// Normalized compass needle angle in `[0.0, 1.0)` matching `ExplorersCompassClient$1.unclampedCall`.
pub fn compass_angle_01(
    player_yaw_deg: f64,
    player_x: f64,
    player_z: f64,
    target_x: i32,
    target_z: i32,
) -> f64 {
    let yaw = player_yaw_deg % 360.0;
    let raw = PI - ((yaw - 90.0) * (PI / 180.0) - target_angle_rad(player_x, player_z, target_x, target_z));
    (raw / TAU).rem_euclid(1.0)
}

/// Map normalized compass angle `[0.0, 1.0)` to one of the 32 needle texture frames (`0..=31`).
///
/// Mirrors the override thresholds in `assets/explorerscompass/models/item/explorerscompass.json`:
/// `0.0 -> 16`, `0.5 -> 00`, stepping by `1/32` around the circle.
pub fn compass_frame(angle_01: f64) -> usize {
    let a = angle_01.rem_euclid(1.0);
    let idx = (a * COMPASS_FRAME_COUNT as f64 + 0.5).floor() as usize % COMPASS_FRAME_COUNT;
    (idx + 16) % COMPASS_FRAME_COUNT
}

/// Needle wobble state matching `ExplorersCompassClient$1.wobble` (`damping = 0.8`, `pull = 0.1`).
#[derive(Clone, Copy, Debug, Default)]
pub struct CompassWobble {
    pub rotation: f64,
    pub rota: f64,
    pub last_tick: i64,
}

impl CompassWobble {
    pub fn step(&mut self, game_time: i64, target_rad: f64) -> f64 {
        if game_time != self.last_tick {
            self.last_tick = game_time;
            let mut delta = target_rad - self.rotation;
            delta = (delta / TAU).rem_euclid(1.0);
            delta = if delta >= 0.5 { delta - 1.0 } else { delta };
            delta *= TAU;
            delta = delta.clamp(-1.0, 1.0);
            self.rota += delta * 0.1;
            self.rota *= 0.8;
            self.rotation = (self.rotation + self.rota).rem_euclid(TAU);
        }
        self.rotation
    }
}

/// A colored HUD line `(text, argb_color)`.
pub type ColoredLine = (String, u32);

/// Build the HUD overlay lines matching `ExplorersCompassOverlay.java`.
pub fn hud_lines(
    data: &CompassData,
    player_x: i32,
    player_z: i32,
    translate: bool,
    config_display_coords: bool,
) -> Vec<ColoredLine> {
    const WHITE: u32 = 0xFFFFFFFF;
    const GRAY: u32 = 0xFFAAAAAA;

    let mut lines = Vec::new();
    match data.state {
        CompassState::Inactive => return lines,
        CompassState::Searching => {
            lines.push(("Status".to_string(), WHITE));
            lines.push(("Searching".to_string(), GRAY));
            if let Some(id) = data.structure_id.as_deref() {
                lines.push(("Structure".to_string(), WHITE));
                lines.push((pretty_structure_name(id, translate), GRAY));
            }
            if data.search_radius >= 0 {
                lines.push(("Radius".to_string(), WHITE));
                lines.push((data.search_radius.to_string(), GRAY));
            }
        }
        CompassState::NotFound => {
            lines.push(("Status".to_string(), WHITE));
            lines.push(("Not Found".to_string(), GRAY));
            if let Some(id) = data.structure_id.as_deref() {
                lines.push(("Structure".to_string(), WHITE));
                lines.push((pretty_structure_name(id, translate), GRAY));
            }
            if data.search_radius >= 0 {
                lines.push(("Radius".to_string(), WHITE));
                lines.push((data.search_radius.to_string(), GRAY));
            }
        }
        CompassState::Found => {
            lines.push(("Status".to_string(), WHITE));
            lines.push(("Found".to_string(), GRAY));
            if let Some(id) = data.structure_id.as_deref() {
                lines.push(("Structure".to_string(), WHITE));
                lines.push((pretty_structure_name(id, translate), GRAY));
            }
            if config_display_coords && data.display_coords {
                lines.push(("Coordinates".to_string(), WHITE));
                lines.push((format!("{}, {}", data.found_x, data.found_z), GRAY));
                lines.push(("Distance".to_string(), WHITE));
                let dist = horizontal_distance(player_x, player_z, data.found_x, data.found_z);
                lines.push((dist.to_string(), GRAY));
            }
        }
    }
    lines
}

/// Build item tooltip lines matching `ExplorersCompassItem.appendHoverText`.
pub fn tooltip_lines(
    data: &CompassData,
    max_durability: i32,
    translate: bool,
) -> Vec<(String, u32)> {
    const WHITE: u32 = 0xFFFFFFFF;
    const GRAY: u32 = 0xFFAAAAAA;
    const RED: u32 = 0xFFFF5555;
    const GREEN: u32 = 0xFF55FF55;

    let mut lines = Vec::new();
    match data.state {
        CompassState::Inactive => {
            lines.push(("Right-click to search for a structure".to_string(), GRAY));
        }
        CompassState::Searching => {
            if let Some(id) = data.structure_id.as_deref() {
                lines.push((format!("Structure: {}", pretty_structure_name(id, translate)), WHITE));
            }
            lines.push(("Status: Searching...".to_string(), GRAY));
        }
        CompassState::NotFound => {
            if let Some(id) = data.structure_id.as_deref() {
                lines.push((format!("Structure: {}", pretty_structure_name(id, translate)), WHITE));
            }
            lines.push(("Status: Not Found".to_string(), RED));
        }
        CompassState::Found => {
            if let Some(id) = data.structure_id.as_deref() {
                lines.push((format!("Structure: {}", pretty_structure_name(id, translate)), GREEN));
            }
            if data.display_coords {
                lines.push((format!("Coordinates: {}, {}", data.found_x, data.found_z), GRAY));
            }
        }
    }
    if max_durability > 0 {
        let left = (max_durability - data.damage).max(0);
        let color = if left == 0 { RED } else { GRAY };
        lines.push((format!("Uses: {left}/{max_durability}"), color));
    }
    lines
}

/// Client -> Server network actions mirroring `network/{SearchPacket,SearchForNextPacket,TeleportPacket}.java`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientRequest {
    OpenCatalog,
    Search { structure_id: String, is_group: bool },
    SearchForNext,
    Teleport,
    Reset,
}

impl ClientRequest {
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        match self {
            Self::OpenCatalog => buf.push(0),
            Self::Search {
                structure_id,
                is_group,
            } => {
                buf.push(1);
                buf.push(u8::from(*is_group));
                let b = structure_id.as_bytes();
                buf.extend_from_slice(&(b.len() as u16).to_le_bytes());
                buf.extend_from_slice(b);
            }
            Self::SearchForNext => buf.push(2),
            Self::Teleport => buf.push(3),
            Self::Reset => buf.push(4),
        }
        buf
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let &tag = bytes.first()?;
        match tag {
            0 if bytes.len() == 1 => Some(Self::OpenCatalog),
            1 if bytes.len() >= 4 => {
                let is_group = bytes[1] != 0;
                let len = u16::from_le_bytes([bytes[2], bytes[3]]) as usize;
                let s_bytes = bytes.get(4..4 + len)?;
                if 4 + len != bytes.len() {
                    return None;
                }
                let structure_id = std::str::from_utf8(s_bytes).ok()?.to_string();
                Some(Self::Search {
                    structure_id,
                    is_group,
                })
            }
            2 if bytes.len() == 1 => Some(Self::SearchForNext),
            3 if bytes.len() == 1 => Some(Self::Teleport),
            4 if bytes.len() == 1 => Some(Self::Reset),
            _ => None,
        }
    }
}

/// Server -> Client sync payload mirroring `network/SyncPacket.java`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncCatalog {
    pub can_teleport: bool,
    pub display_coordinates: bool,
    pub max_next_searches: i32,
    pub entries: Vec<StructureEntry>,
}

impl SyncCatalog {
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.push(1); // packet tag
        buf.push(u8::from(self.can_teleport));
        buf.push(u8::from(self.display_coordinates));
        buf.extend_from_slice(&self.max_next_searches.to_le_bytes());
        buf.extend_from_slice(&(self.entries.len() as u16).to_le_bytes());
        for e in &self.entries {
            write_str(&mut buf, &e.id);
            write_str(&mut buf, &e.group);
            write_str(&mut buf, &e.dimension);
            buf.push(e.xp_levels.clamp(0, 3) as u8);
        }
        buf
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if *bytes.first()? != 1 || bytes.len() < 9 {
            return None;
        }
        let can_teleport = bytes[1] != 0;
        let display_coordinates = bytes[2] != 0;
        let max_next_searches = i32::from_le_bytes([bytes[3], bytes[4], bytes[5], bytes[6]]);
        let count = u16::from_le_bytes([bytes[7], bytes[8]]) as usize;
        let mut pos = 9usize;
        let mut entries = Vec::with_capacity(count.min(4096));
        for _ in 0..count {
            let id = read_str(bytes, &mut pos)?;
            let group = read_str(bytes, &mut pos)?;
            let dimension = read_str(bytes, &mut pos)?;
            let xp_levels = i32::from(*bytes.get(pos)?);
            pos += 1;
            entries.push(StructureEntry {
                id,
                group,
                dimension,
                xp_levels,
            });
        }
        if pos != bytes.len() {
            return None;
        }
        Some(Self {
            can_teleport,
            display_coordinates,
            max_next_searches,
            entries,
        })
    }
}

fn write_str(buf: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    let len = b.len().min(u16::MAX as usize);
    buf.extend_from_slice(&(len as u16).to_le_bytes());
    buf.extend_from_slice(&b[..len]);
}

fn read_str(bytes: &[u8], pos: &mut usize) -> Option<String> {
    let len_bytes = bytes.get(*pos..*pos + 2)?;
    let len = u16::from_le_bytes([len_bytes[0], len_bytes[1]]) as usize;
    *pos += 2;
    let slice = bytes.get(*pos..*pos + len)?;
    *pos += len;
    std::str::from_utf8(slice).ok().map(str::to_string)
}
