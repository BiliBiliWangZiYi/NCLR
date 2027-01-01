//! Pure domain rules for Simple Magnets (zero Horizon types; unit-tested in tests/logic).
//!
//! All numeric defaults, ranges, filter semantics, and bounding-box math match
//! `simplemagnets-1.1.12c-neoforge-mc1.21.jar` (`SMConfig`, `MagnetItem`, `BasicMagnet`,
//! `AdvancedMagnet`, `DemagnetizationCoilBlock`, `DemagnetizationCoilBlockEntity`).

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "simplemagnets";

/// Item ID for the Basic Magnet.
pub const BASIC_MAGNET_ID: &str = "simplemagnets:basicmagnet";
/// Item ID for the Advanced Magnet.
pub const ADVANCED_MAGNET_ID: &str = "simplemagnets:advancedmagnet";
/// Block & item ID for the Basic Demagnetization Coil.
pub const BASIC_COIL_ID: &str = "simplemagnets:basic_demagnetization_coil";
/// Block & item ID for the Advanced Demagnetization Coil.
pub const ADVANCED_COIL_ID: &str = "simplemagnets:advanced_demagnetization_coil";

/// Block entity type path (under `simplemagnets:`) for the Basic Demagnetization Coil.
pub const BASIC_COIL_BE_ID: &str = "basic_demagnetization_coil_tile";
/// Block entity type path (under `simplemagnets:`) for the Advanced Demagnetization Coil.
pub const ADVANCED_COIL_BE_ID: &str = "advanced_demagnetization_coil_tile";

/// Custom item component ID storing magnet active state (`minecraft:custom_data` compound key).
pub const COMP_ACTIVE: &str = "simplemagnets_active";
/// Custom item component ID storing advanced magnet settings compound.
pub const COMP_SETTINGS: &str = "simplemagnets_settings";
/// Vanilla enchantment glint override component key.
pub const COMP_GLINT: &str = "minecraft:enchantment_glint_override";

/// Entity tag / persistent data key set by Demagnetization Coils and honored by magnets.
pub const PREVENT_REMOTE_MOVEMENT: &str = "PreventRemoteMovement";
/// Secondary persistent data key set by Demagnetization Coils for machine-pull compatibility.
pub const ALLOW_MACHINE_REMOTE_MOVEMENT: &str = "AllowMachineRemoteMovement";

/// Key mapping ID for toggling the magnet from anywhere in the player's inventory.
pub const KEY_TOGGLE_ID: &str = "toggle_magnet";
/// Default GLFW key mapping matching upstream `GLFW_KEY_H` (72).
pub const KEY_TOGGLE_DEFAULT: &str = "key.keyboard.h";
/// Payload channel ID for client->server magnet toggle requests.
pub const TOGGLE_CHANNEL: &str = "simplemagnets:toggle_magnet";

/// Vanilla toggle sound matching `PacketToggleMagnetMessage`.
pub const TOGGLE_SOUND: &str = "minecraft:block.note_block.bell";
pub const TOGGLE_SOUND_VOLUME: f32 = 0.4;
pub const TOGGLE_PITCH_ON: f32 = 0.9;
pub const TOGGLE_PITCH_OFF: f32 = 0.01;

/// Number of item filter slots in Advanced Magnet and filtered Demagnetization Coil.
pub const FILTER_SLOTS: usize = 9;

// Exact SMConfig defaults and bounds.
pub const BASIC_MAGNET_RANGE: i32 = 5;
pub const BASIC_MAGNET_MIN_RANGE: i32 = 1;
pub const BASIC_MAGNET_MAX_RANGE: i32 = 20;

pub const ADVANCED_MAGNET_DEFAULT_RANGE: i32 = 8;
pub const ADVANCED_MAGNET_MIN_RANGE: i32 = 3;
pub const ADVANCED_MAGNET_MAX_RANGE: i32 = 11;

pub const BASIC_COIL_DEFAULT_RANGE: i32 = 2;
pub const BASIC_COIL_MIN_RANGE: i32 = 1;
pub const BASIC_COIL_MAX_RANGE: i32 = 3;
pub const BASIC_COIL_FILTER: bool = false;

pub const ADVANCED_COIL_DEFAULT_RANGE: i32 = 3;
pub const ADVANCED_COIL_MIN_RANGE: i32 = 1;
pub const ADVANCED_COIL_MAX_RANGE: i32 = 5;
pub const ADVANCED_COIL_FILTER: bool = true;

/// Demagnetization Coil block properties (`DemagnetizationCoilBlock`).
pub const COIL_HARDNESS: f32 = 3.0;
pub const COIL_EXPLOSION_RESISTANCE: f32 = 5.0;

/// Normalize a dimension string so short names and canonical IDs match in `CoilRegistry`.
pub fn normalize_dimension(dim: &str) -> String {
    match dim {
        "" | "overworld" | "minecraft:overworld" => "minecraft:overworld".into(),
        "the_nether" | "nether" | "minecraft:the_nether" => "minecraft:the_nether".into(),
        "the_end" | "end" | "minecraft:the_end" => "minecraft:the_end".into(),
        other if other.contains(':') => other.into(),
        other => format!("minecraft:{other}"),
    }
}

/// Returns `true` if `id` contains only valid namespaced identifier characters.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Server/client config matching `SMConfig`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub play_toggle_sound: bool,
    pub show_toggle_message: bool,
    pub show_demagnetization_area: bool,
    pub basic_magnet_range: i32,
    pub advanced_magnet_range: i32,
    pub advanced_magnet_min_range: i32,
    pub advanced_magnet_max_range: i32,
    pub basic_coil_range: i32,
    pub basic_coil_min_range: i32,
    pub basic_coil_max_range: i32,
    pub basic_coil_filter: bool,
    pub advanced_coil_range: i32,
    pub advanced_coil_min_range: i32,
    pub advanced_coil_max_range: i32,
    pub advanced_coil_filter: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            play_toggle_sound: true,
            show_toggle_message: true,
            show_demagnetization_area: true,
            basic_magnet_range: BASIC_MAGNET_RANGE,
            advanced_magnet_range: ADVANCED_MAGNET_DEFAULT_RANGE,
            advanced_magnet_min_range: ADVANCED_MAGNET_MIN_RANGE,
            advanced_magnet_max_range: ADVANCED_MAGNET_MAX_RANGE,
            basic_coil_range: BASIC_COIL_DEFAULT_RANGE,
            basic_coil_min_range: BASIC_COIL_MIN_RANGE,
            basic_coil_max_range: BASIC_COIL_MAX_RANGE,
            basic_coil_filter: BASIC_COIL_FILTER,
            advanced_coil_range: ADVANCED_COIL_DEFAULT_RANGE,
            advanced_coil_min_range: ADVANCED_COIL_MIN_RANGE,
            advanced_coil_max_range: ADVANCED_COIL_MAX_RANGE,
            advanced_coil_filter: ADVANCED_COIL_FILTER,
        }
    }
}

/// Which magnet item tier a stack represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MagnetKind {
    Basic,
    Advanced,
}

impl MagnetKind {
    pub fn from_item_id(id: &str) -> Option<Self> {
        match id {
            BASIC_MAGNET_ID => Some(Self::Basic),
            ADVANCED_MAGNET_ID => Some(Self::Advanced),
            _ => None,
        }
    }

    pub fn item_id(self) -> &'static str {
        match self {
            Self::Basic => BASIC_MAGNET_ID,
            Self::Advanced => ADVANCED_MAGNET_ID,
        }
    }

    pub fn can_configure(self) -> bool {
        matches!(self, Self::Advanced)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Basic => "Basic Magnet",
            Self::Advanced => "Advanced Magnet",
        }
    }
}

/// Which Demagnetization Coil block tier a block represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoilTier {
    Basic,
    Advanced,
}

impl CoilTier {
    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            BASIC_COIL_ID => Some(Self::Basic),
            ADVANCED_COIL_ID => Some(Self::Advanced),
            _ => None,
        }
    }

    pub fn block_id(self) -> &'static str {
        match self {
            Self::Basic => BASIC_COIL_ID,
            Self::Advanced => ADVANCED_COIL_ID,
        }
    }

    pub fn min_range(self, cfg: &Config) -> i32 {
        match self {
            Self::Basic => cfg.basic_coil_min_range,
            Self::Advanced => cfg.advanced_coil_min_range,
        }
    }

    pub fn max_range(self, cfg: &Config) -> i32 {
        match self {
            Self::Basic => cfg.basic_coil_max_range,
            Self::Advanced => cfg.advanced_coil_max_range,
        }
    }

    pub fn default_range(self, cfg: &Config) -> i32 {
        match self {
            Self::Basic => cfg.basic_coil_range,
            Self::Advanced => cfg.advanced_coil_range,
        }
    }

    pub fn has_filter(self, cfg: &Config) -> bool {
        match self {
            Self::Basic => cfg.basic_coil_filter,
            Self::Advanced => cfg.advanced_coil_filter,
        }
    }
}

/// Pure item descriptor used in 9-slot magnet and coil filters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterEntry {
    pub item_id: String,
    /// Optional fingerprint of item damage/components (used when `filter_durability` is `true`).
    pub components_key: Option<String>,
}

impl FilterEntry {
    pub fn simple(item_id: impl Into<String>) -> Self {
        Self {
            item_id: item_id.into(),
            components_key: None,
        }
    }

    pub fn with_components(item_id: impl Into<String>, components_key: impl Into<String>) -> Self {
        let key = components_key.into();
        Self {
            item_id: item_id.into(),
            components_key: if key.is_empty() { None } else { Some(key) },
        }
    }

    /// Encode as a compact string for persistence (`item_id` or `item_id|components_key`).
    pub fn encode(&self) -> String {
        match &self.components_key {
            Some(c) if !c.is_empty() => format!("{}|{}", self.item_id, c),
            _ => self.item_id.clone(),
        }
    }

    /// Decode a previously encoded `FilterEntry`.
    pub fn decode(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some((item, comp)) = trimmed.split_once('|') {
            if item.is_empty() {
                return None;
            }
            Some(Self::with_components(item, comp))
        } else {
            Some(Self::simple(trimmed))
        }
    }

    /// Match against another entry, optionally checking durability/components equality.
    pub fn matches(&self, other: &FilterEntry, match_components: bool) -> bool {
        if self.item_id != other.item_id {
            return false;
        }
        if !match_components {
            return true;
        }
        self.components_key == other.components_key
    }
}

/// Evaluate a 9-slot whitelist/blacklist filter.
///
/// Exact match to `AdvancedMagnet.canPickupStack` and `DemagnetizationCoilBlockEntity.shouldEffectItem`:
/// - For each non-empty slot: if item matches (and components match when `filter_durability` is `true`),
///   return `is_whitelist`.
/// - If no slot matched, return `!is_whitelist`.
pub fn evaluate_filter(
    slots: &[Option<FilterEntry>; FILTER_SLOTS],
    candidate: &FilterEntry,
    is_whitelist: bool,
    filter_durability: bool,
) -> bool {
    for slot in slots.iter().flatten() {
        if slot.matches(candidate, filter_durability) {
            return is_whitelist;
        }
    }
    !is_whitelist
}

/// Configurable settings for an Advanced Magnet (`AdvancedMagnet.Settings`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagnetSettings {
    pub collect_items: bool,
    pub item_range: i32,
    pub collect_xp: bool,
    pub xp_range: i32,
    /// `false` = blacklist (default), `true` = whitelist.
    pub is_whitelist: bool,
    /// `false` by default on Advanced Magnet (`AdvancedMagnet.Settings.defaultSettings()`).
    pub is_filter_durability: bool,
    pub item_filter: [Option<FilterEntry>; FILTER_SLOTS],
}

impl Default for MagnetSettings {
    fn default() -> Self {
        Self::with_config(&Config::default())
    }
}

impl MagnetSettings {
    pub fn with_config(cfg: &Config) -> Self {
        let def = cfg.advanced_magnet_range;
        Self {
            collect_items: true,
            item_range: def,
            collect_xp: true,
            xp_range: def,
            is_whitelist: false,
            is_filter_durability: false,
            item_filter: std::array::from_fn(|_| None),
        }
    }

    pub fn set_item_range(&mut self, range: i32, cfg: &Config) -> i32 {
        self.item_range = range.clamp(cfg.advanced_magnet_min_range, cfg.advanced_magnet_max_range);
        self.item_range
    }

    pub fn set_xp_range(&mut self, range: i32, cfg: &Config) -> i32 {
        self.xp_range = range.clamp(cfg.advanced_magnet_min_range, cfg.advanced_magnet_max_range);
        self.xp_range
    }

    pub fn set_filter_slot(&mut self, slot: usize, entry: Option<FilterEntry>) -> bool {
        if slot >= FILTER_SLOTS {
            return false;
        }
        self.item_filter[slot] = entry;
        true
    }

    /// Add an entry to the first empty slot (or report full).
    pub fn add_filter_entry(&mut self, entry: FilterEntry) -> Option<usize> {
        if let Some(existing) = self
            .item_filter
            .iter()
            .position(|s| s.as_ref() == Some(&entry))
        {
            return Some(existing);
        }
        let empty = self.item_filter.iter().position(Option::is_none)?;
        self.item_filter[empty] = Some(entry);
        Some(empty)
    }

    pub fn clear_filter(&mut self) {
        for slot in &mut self.item_filter {
            *slot = None;
        }
    }

    pub fn can_pickup_stack(&self, candidate: &FilterEntry) -> bool {
        evaluate_filter(
            &self.item_filter,
            candidate,
            self.is_whitelist,
            self.is_filter_durability,
        )
    }

    pub fn effective_item_range(&self, kind: MagnetKind, cfg: &Config) -> i32 {
        match kind {
            MagnetKind::Basic => cfg.basic_magnet_range,
            MagnetKind::Advanced => self
                .item_range
                .clamp(cfg.advanced_magnet_min_range, cfg.advanced_magnet_max_range),
        }
    }

    pub fn effective_xp_range(&self, kind: MagnetKind, cfg: &Config) -> i32 {
        match kind {
            MagnetKind::Basic => cfg.basic_magnet_range,
            MagnetKind::Advanced => self
                .xp_range
                .clamp(cfg.advanced_magnet_min_range, cfg.advanced_magnet_max_range),
        }
    }

    pub fn active_filter_count(&self) -> usize {
        self.item_filter.iter().filter(|s| s.is_some()).count()
    }
}

/// Persistent settings for a Demagnetization Coil (`DemagnetizationCoilBlockEntity`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoilSettings {
    pub tier: CoilTier,
    pub range_x: i32,
    pub range_y: i32,
    pub range_z: i32,
    /// `false` = blacklist (default), `true` = whitelist.
    pub filter_whitelist: bool,
    /// `true` by default on Demagnetization Coil (`DemagnetizationCoilBlockEntity` ctor).
    pub filter_durability: bool,
    pub show_range: bool,
    pub filter: [Option<FilterEntry>; FILTER_SLOTS],
}

impl CoilSettings {
    pub fn new(tier: CoilTier, cfg: &Config) -> Self {
        let def = tier.default_range(cfg);
        Self {
            tier,
            range_x: def,
            range_y: def,
            range_z: def,
            filter_whitelist: false,
            filter_durability: true,
            show_range: false,
            filter: std::array::from_fn(|_| None),
        }
    }

    pub fn set_range_x(&mut self, value: i32, cfg: &Config) -> i32 {
        self.range_x = value.clamp(self.tier.min_range(cfg), self.tier.max_range(cfg));
        self.range_x
    }

    pub fn set_range_y(&mut self, value: i32, cfg: &Config) -> i32 {
        self.range_y = value.clamp(self.tier.min_range(cfg), self.tier.max_range(cfg));
        self.range_y
    }

    pub fn set_range_z(&mut self, value: i32, cfg: &Config) -> i32 {
        self.range_z = value.clamp(self.tier.min_range(cfg), self.tier.max_range(cfg));
        self.range_z
    }

    pub fn set_filter_slot(&mut self, slot: usize, entry: Option<FilterEntry>) -> bool {
        if slot >= FILTER_SLOTS {
            return false;
        }
        self.filter[slot] = entry;
        true
    }

    pub fn clear_filter(&mut self) {
        for slot in &mut self.filter {
            *slot = None;
        }
    }

    /// Exact AABB formula from `DemagnetizationCoilBlockEntity.getArea()`:
    /// `new AABB(blockPos).inflate(rangeX - 1, rangeY - 1, rangeZ - 1)`.
    pub fn area(&self, block_pos: [i32; 3]) -> Aabb {
        Aabb::coil_area(block_pos, self.range_x, self.range_y, self.range_z)
    }

    /// Exact predicate from `DemagnetizationCoilBlockEntity.shouldEffectItem(ItemStack)`.
    pub fn should_effect_item(&self, candidate: Option<&FilterEntry>, cfg: &Config) -> bool {
        if !self.tier.has_filter(cfg) {
            return true;
        }
        let Some(entry) = candidate else {
            return false;
        };
        if entry.item_id.is_empty() {
            return false;
        }
        evaluate_filter(
            &self.filter,
            entry,
            self.filter_whitelist,
            self.filter_durability,
        )
    }
}

/// Axis-aligned bounding box used for magnet pickup and demagnetization areas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Aabb {
    /// Magnet pickup box: `[center - r, center + r]` on all 3 axes (`MagnetItem.inventoryUpdate`).
    pub fn magnet_cube(center: [f64; 3], range: i32) -> Self {
        let r = f64::from(range.max(0));
        Self {
            min: [center[0] - r, center[1] - r, center[2] - r],
            max: [center[0] + r, center[1] + r, center[2] + r],
        }
    }

    /// Demagnetization Coil box: `AABB(block_pos).inflate(rx - 1, ry - 1, rz - 1)`.
    pub fn coil_area(block_pos: [i32; 3], rx: i32, ry: i32, rz: i32) -> Self {
        let ex = f64::from((rx - 1).max(0));
        let ey = f64::from((ry - 1).max(0));
        let ez = f64::from((rz - 1).max(0));
        Self {
            min: [
                f64::from(block_pos[0]) - ex,
                f64::from(block_pos[1]) - ey,
                f64::from(block_pos[2]) - ez,
            ],
            max: [
                f64::from(block_pos[0] + 1) + ex,
                f64::from(block_pos[1] + 1) + ey,
                f64::from(block_pos[2] + 1) + ez,
            ],
        }
    }

    pub fn contains(&self, p: [f64; 3]) -> bool {
        p[0] >= self.min[0]
            && p[0] <= self.max[0]
            && p[1] >= self.min[1]
            && p[1] <= self.max[1]
            && p[2] >= self.min[2]
            && p[2] <= self.max[2]
    }
}

/// Pure predicate matching `MagnetItem.lambda$inventoryUpdate$0`.
#[derive(Debug, Clone)]
pub struct PullQuery<'a> {
    pub is_spectator: bool,
    pub magnet_active: bool,
    pub collect_items: bool,
    pub item_empty: bool,
    pub has_prevent_remote_movement: bool,
    pub thrown_by_player: bool,
    pub has_pickup_delay: bool,
    pub candidate: &'a FilterEntry,
    pub filter: Option<&'a MagnetSettings>,
}

/// Returns `true` if a magnet should pull/collect the item described by `q`.
pub fn should_pull_item(q: &PullQuery<'_>) -> bool {
    if q.is_spectator || !q.magnet_active || !q.collect_items || q.item_empty {
        return false;
    }
    if q.has_prevent_remote_movement {
        return false;
    }
    if q.thrown_by_player && q.has_pickup_delay {
        return false;
    }
    match q.filter {
        Some(settings) => settings.can_pickup_stack(q.candidate),
        None => true,
    }
}

/// Returns `true` if a magnet should pull/collect an XP orb for a player.
pub fn should_collect_xp(is_spectator: bool, magnet_active: bool, collect_xp: bool, orb_value: i32) -> bool {
    !is_spectator && magnet_active && collect_xp && orb_value > 0
}

/// Pitch for `minecraft:block.note_block.bell` when toggling a magnet.
pub fn toggle_pitch(now_active: bool) -> f32 {
    if now_active {
        TOGGLE_PITCH_ON
    } else {
        TOGGLE_PITCH_OFF
    }
}

/// Short action-bar message when toggling a magnet.
pub fn toggle_message(now_active: bool) -> &'static str {
    if now_active {
        "Magnet: ON"
    } else {
        "Magnet: OFF"
    }
}

/// Opposite face direction matching `DemagnetizationCoilBlock.getStateForPlacement`.
pub fn opposite_face(face: &str) -> &'static str {
    match face {
        "down" => "up",
        "up" => "down",
        "north" => "south",
        "south" => "north",
        "west" => "east",
        "east" => "west",
        _ => "down",
    }
}

/// Normalized `[0, 1]` bounding boxes forming the Demagnetization Coil silhouette (facing DOWN),
/// exact match to `DemagnetizationCoilBlock.<clinit>`.
pub const COIL_BASE_SHAPE_16: [[f64; 6]; 12] = [
    [7.0, 10.5, 7.0, 9.0, 11.0, 9.0],
    [4.5, 0.0, 4.5, 11.5, 1.0, 11.5],
    [6.5, 2.0, 6.5, 9.5, 10.5, 9.5],
    [5.5, 1.0, 5.5, 10.5, 1.5, 10.5],
    [6.0, 1.5, 6.0, 10.0, 2.0, 10.0],
    [6.0, 3.0, 6.0, 10.0, 4.0, 10.0],
    [5.5, 8.0, 5.5, 10.5, 9.0, 10.5],
    [6.0, 7.0, 6.0, 10.0, 8.0, 10.0],
    [6.0, 9.0, 6.0, 10.0, 10.0, 10.0],
    [6.0, 5.0, 6.0, 10.0, 6.0, 10.0],
    [5.5, 4.0, 5.5, 10.5, 5.0, 10.5],
    [5.5, 6.0, 5.5, 10.5, 7.0, 10.5],
];

/// Rotate a `[0, 16]` box to match a Demagnetization Coil's `facing` property.
pub fn coil_shape_boxes_normalized(facing: &str) -> Vec<[f64; 6]> {
    COIL_BASE_SHAPE_16
        .iter()
        .map(|&[x0, y0, z0, x1, y1, z1]| {
            let rot = |[x, y, z]: [f64; 3]| -> [f64; 3] {
                match facing {
                    // DOWN is base orientation.
                    "up" => [x, 16.0 - y, 16.0 - z],
                    "north" => [x, z, 16.0 - y],
                    "south" => [x, 16.0 - z, y],
                    "west" => [y, 16.0 - x, z],
                    "east" => [16.0 - y, x, z],
                    _ => [x, y, z],
                }
            };
            let a = rot([x0, y0, z0]);
            let b = rot([x1, y1, z1]);
            [
                a[0].min(b[0]) / 16.0,
                a[1].min(b[1]) / 16.0,
                a[2].min(b[2]) / 16.0,
                a[0].max(b[0]) / 16.0,
                a[1].max(b[1]) / 16.0,
                a[2].max(b[2]) / 16.0,
            ]
        })
        .collect()
}

/// Deterministic spatial registry tracking loaded Demagnetization Coils per dimension.
#[derive(Debug, Default, Clone)]
pub struct CoilRegistry {
    coils: BTreeMap<(String, [i32; 3]), CoilSettings>,
}

impl CoilRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, dimension: impl Into<String>, pos: [i32; 3], settings: CoilSettings) {
        self.coils.insert((dimension.into(), pos), settings);
    }

    pub fn remove(&mut self, dimension: &str, pos: [i32; 3]) -> Option<CoilSettings> {
        self.coils.remove(&(dimension.to_string(), pos))
    }

    pub fn get(&self, dimension: &str, pos: [i32; 3]) -> Option<&CoilSettings> {
        self.coils.get(&(dimension.to_string(), pos))
    }

    pub fn get_mut(&mut self, dimension: &str, pos: [i32; 3]) -> Option<&mut CoilSettings> {
        self.coils.get_mut(&(dimension.to_string(), pos))
    }

    pub fn len(&self) -> usize {
        self.coils.len()
    }

    pub fn is_empty(&self) -> bool {
        self.coils.is_empty()
    }

    /// Returns `true` if any coil in `dimension` covers `item_pos` and affects `candidate`.
    pub fn is_demagnetized(
        &self,
        dimension: &str,
        item_pos: [f64; 3],
        candidate: Option<&FilterEntry>,
        cfg: &Config,
    ) -> bool {
        for ((dim, pos), settings) in &self.coils {
            if dim == dimension
                && settings.area(*pos).contains(item_pos)
                && settings.should_effect_item(candidate, cfg)
            {
                return true;
            }
        }
        false
    }

    /// Find the nearest coil in `dimension` within `max_dist_sq` of `origin`.
    pub fn nearest(&self, dimension: &str, origin: [f64; 3], max_dist_sq: f64) -> Option<[i32; 3]> {
        let mut best: Option<([i32; 3], f64)> = None;
        for (dim, pos) in self.coils.keys() {
            if dim != dimension {
                continue;
            }
            let cx = f64::from(pos[0]) + 0.5 - origin[0];
            let cy = f64::from(pos[1]) + 0.5 - origin[1];
            let cz = f64::from(pos[2]) + 0.5 - origin[2];
            let d2 = cx * cx + cy * cy + cz * cz;
            if d2 <= max_dist_sq && best.is_none_or(|(_, bd)| d2 < bd) {
                best = Some((*pos, d2));
            }
        }
        best.map(|(p, _)| p)
    }

    /// Snapshot all coils in `dimension` with their settings.
    pub fn in_dimension(&self, dimension: &str) -> Vec<([i32; 3], CoilSettings)> {
        self.coils
            .iter()
            .filter(|((d, _), _)| d == dimension)
            .map(|((_, pos), s)| (*pos, s.clone()))
            .collect()
    }
}

/// Tri-state toggle value parsed from CLI/chat commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleArg {
    On,
    Off,
    Toggle,
}

impl ToggleArg {
    pub fn apply(self, current: bool) -> bool {
        match self {
            Self::On => true,
            Self::Off => false,
            Self::Toggle => !current,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "on" | "true" | "1" => Some(Self::On),
            "off" | "false" | "0" => Some(Self::Off),
            "toggle" => Some(Self::Toggle),
            _ => None,
        }
    }
}

/// Parsed `/simplemagnets` command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MagnetCommand {
    Toggle,
    Status,
    SetItemRange(i32),
    SetXpRange(i32),
    SetBothRange(i32),
    SetCollectItems(ToggleArg),
    SetCollectXp(ToggleArg),
    SetWhitelist(ToggleArg),
    SetDurability(ToggleArg),
    FilterList,
    FilterAdd { item_id: Option<String>, slot: Option<usize> },
    FilterClear { slot: Option<usize> },
    CoilInfo,
    CoilRange { x: i32, y: i32, z: i32 },
    CoilMode(ToggleArg),
    CoilDurability(ToggleArg),
    CoilShowRange(ToggleArg),
    CoilFilterList,
    CoilFilterSet { slot: usize, item_id: String },
    CoilFilterClear { slot: Option<usize> },
}

/// Parse `/simplemagnets <args...>` into a typed command.
pub fn parse_command(args: &[&str]) -> Result<MagnetCommand, String> {
    match args {
        [] | ["status"] => Ok(MagnetCommand::Status),
        ["toggle"] => Ok(MagnetCommand::Toggle),
        ["range", "items", n] => n
            .parse::<i32>()
            .map(MagnetCommand::SetItemRange)
            .map_err(|_| format!("Invalid item range: {n}")),
        ["range", "xp", n] => n
            .parse::<i32>()
            .map(MagnetCommand::SetXpRange)
            .map_err(|_| format!("Invalid XP range: {n}")),
        ["range", n] => n
            .parse::<i32>()
            .map(MagnetCommand::SetBothRange)
            .map_err(|_| format!("Invalid range: {n}")),
        ["items", mode] => ToggleArg::parse(mode)
            .map(MagnetCommand::SetCollectItems)
            .ok_or_else(|| format!("Expected on|off|toggle, got {mode}")),
        ["xp", mode] => ToggleArg::parse(mode)
            .map(MagnetCommand::SetCollectXp)
            .ok_or_else(|| format!("Expected on|off|toggle, got {mode}")),
        ["mode", "whitelist"] => Ok(MagnetCommand::SetWhitelist(ToggleArg::On)),
        ["mode", "blacklist"] => Ok(MagnetCommand::SetWhitelist(ToggleArg::Off)),
        ["mode", "toggle"] => Ok(MagnetCommand::SetWhitelist(ToggleArg::Toggle)),
        ["durability", mode] => ToggleArg::parse(mode)
            .map(MagnetCommand::SetDurability)
            .ok_or_else(|| format!("Expected on|off|toggle, got {mode}")),
        ["filter"] | ["filter", "list"] => Ok(MagnetCommand::FilterList),
        ["filter", "add"] => Ok(MagnetCommand::FilterAdd {
            item_id: None,
            slot: None,
        }),
        ["filter", "add", item] => Ok(MagnetCommand::FilterAdd {
            item_id: Some((*item).to_string()),
            slot: None,
        }),
        ["filter", "set", slot, item] => {
            let idx = slot
                .parse::<usize>()
                .map_err(|_| format!("Invalid slot: {slot}"))?;
            if idx >= FILTER_SLOTS {
                return Err(format!("Slot must be 0..{max}", max = FILTER_SLOTS - 1));
            }
            Ok(MagnetCommand::FilterAdd {
                item_id: Some((*item).to_string()),
                slot: Some(idx),
            })
        }
        ["filter", "clear"] => Ok(MagnetCommand::FilterClear { slot: None }),
        ["filter", "clear", slot] => {
            let idx = slot
                .parse::<usize>()
                .map_err(|_| format!("Invalid slot: {slot}"))?;
            if idx >= FILTER_SLOTS {
                return Err(format!("Slot must be 0..{max}", max = FILTER_SLOTS - 1));
            }
            Ok(MagnetCommand::FilterClear { slot: Some(idx) })
        }
        ["coil"] | ["coil", "info"] => Ok(MagnetCommand::CoilInfo),
        ["coil", "range", x, y, z] => Ok(MagnetCommand::CoilRange {
            x: x.parse::<i32>().map_err(|_| format!("Invalid X range: {x}"))?,
            y: y.parse::<i32>().map_err(|_| format!("Invalid Y range: {y}"))?,
            z: z.parse::<i32>().map_err(|_| format!("Invalid Z range: {z}"))?,
        }),
        ["coil", "mode", "whitelist"] => Ok(MagnetCommand::CoilMode(ToggleArg::On)),
        ["coil", "mode", "blacklist"] => Ok(MagnetCommand::CoilMode(ToggleArg::Off)),
        ["coil", "mode", "toggle"] => Ok(MagnetCommand::CoilMode(ToggleArg::Toggle)),
        ["coil", "durability", mode] => ToggleArg::parse(mode)
            .map(MagnetCommand::CoilDurability)
            .ok_or_else(|| format!("Expected on|off|toggle, got {mode}")),
        ["coil", "show_range", mode] => ToggleArg::parse(mode)
            .map(MagnetCommand::CoilShowRange)
            .ok_or_else(|| format!("Expected on|off|toggle, got {mode}")),
        ["coil", "filter"] | ["coil", "filter", "list"] => Ok(MagnetCommand::CoilFilterList),
        ["coil", "filter", "set", slot, item] => {
            let idx = slot
                .parse::<usize>()
                .map_err(|_| format!("Invalid slot: {slot}"))?;
            if idx >= FILTER_SLOTS {
                return Err(format!("Slot must be 0..{max}", max = FILTER_SLOTS - 1));
            }
            Ok(MagnetCommand::CoilFilterSet {
                slot: idx,
                item_id: (*item).to_string(),
            })
        }
        ["coil", "filter", "clear"] => Ok(MagnetCommand::CoilFilterClear { slot: None }),
        ["coil", "filter", "clear", slot] => {
            let idx = slot
                .parse::<usize>()
                .map_err(|_| format!("Invalid slot: {slot}"))?;
            if idx >= FILTER_SLOTS {
                return Err(format!("Slot must be 0..{max}", max = FILTER_SLOTS - 1));
            }
            Ok(MagnetCommand::CoilFilterClear { slot: Some(idx) })
        }
        _ => Err("Usage: /simplemagnets <status|toggle|range|items|xp|mode|durability|filter|coil> ...".into()),
    }
}

/// Format a short human-readable summary of a magnet's current state.
pub fn format_magnet_status(kind: MagnetKind, active: bool, settings: &MagnetSettings, cfg: &Config) -> String {
    let state = if active { "ON" } else { "OFF" };
    match kind {
        MagnetKind::Basic => format!(
            "{} [{}] (items+xp range {})",
            kind.display_name(),
            state,
            cfg.basic_magnet_range
        ),
        MagnetKind::Advanced => format!(
            "{} [{}] (items:{} r={}, xp:{} r={}, {}, dur:{}, filter:{}/{})",
            kind.display_name(),
            state,
            if settings.collect_items { "on" } else { "off" },
            settings.effective_item_range(kind, cfg),
            if settings.collect_xp { "on" } else { "off" },
            settings.effective_xp_range(kind, cfg),
            if settings.is_whitelist { "whitelist" } else { "blacklist" },
            if settings.is_filter_durability { "on" } else { "off" },
            settings.active_filter_count(),
            FILTER_SLOTS
        ),
    }
}

/// Format a short human-readable summary of a Demagnetization Coil's state.
pub fn format_coil_status(pos: [i32; 3], settings: &CoilSettings, cfg: &Config) -> String {
    let tier_name = match settings.tier {
        CoilTier::Basic => "Basic Demagnetization Coil",
        CoilTier::Advanced => "Advanced Demagnetization Coil",
    };
    let filter_info = if settings.tier.has_filter(cfg) {
        format!(
            ", {}, dur:{}, filter:{}/{}",
            if settings.filter_whitelist { "whitelist" } else { "blacklist" },
            if settings.filter_durability { "on" } else { "off" },
            settings.filter.iter().filter(|s| s.is_some()).count(),
            FILTER_SLOTS
        )
    } else {
        String::new()
    };
    format!(
        "{tier_name} at ({},{},{}) range=({},{},{}) show_range={}{filter_info}",
        pos[0],
        pos[1],
        pos[2],
        settings.range_x,
        settings.range_y,
        settings.range_z,
        if settings.show_range { "on" } else { "off" },
    )
}

/// Format a 9-slot filter list for chat feedback (shared by magnet and coil commands).
pub fn format_filter_list(
    label: &str,
    slots: &[Option<FilterEntry>; FILTER_SLOTS],
    is_whitelist: bool,
) -> String {
    let mode = if is_whitelist { "whitelist" } else { "blacklist" };
    let entries: Vec<String> = slots
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.as_ref().map(|x| format!("{i}:{}", x.encode())))
        .collect();
    if entries.is_empty() {
        format!("{label} ({mode}): empty")
    } else {
        format!("{label} ({mode}): {}", entries.join(", "))
    }
}

/// Info tooltip line matching `BasicMagnet` / `AdvancedMagnet` `appendItemInformation`.
pub fn format_magnet_tooltip(kind: MagnetKind, cfg: &Config) -> String {
    match kind {
        MagnetKind::Basic => format!(
            "Can pick up items and xp up to {} blocks away when activated",
            cfg.basic_magnet_range
        ),
        MagnetKind::Advanced => format!(
            "Can pick up items and xp up to {} blocks away when activated, items can be filtered",
            cfg.advanced_magnet_max_range
        ),
    }
}

/// Info tooltip line matching `DemagnetizationCoilBlock.appendItemInformation`.
pub fn format_coil_tooltip(tier: CoilTier, cfg: &Config) -> String {
    let max_range = tier.max_range(cfg);
    if tier.has_filter(cfg) {
        format!(
            "Prevents items up to {max_range} blocks away from being attracted by magnets, items can be filtered"
        )
    } else {
        format!("Prevents items up to {max_range} blocks away from being attracted by magnets")
    }
}
