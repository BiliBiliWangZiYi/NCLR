//! Pure domain rules for Sophisticated Item Actions (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Clean-room Rust implementation matching the mechanics, constants, and state machines of
//! Sophisticated Item Actions 0.5.18 (ATM10 Aeronautics / Minecraft 1.21.1) with zero copied
//! upstream assets or strings.

// Pure rule module is compiled both into `mod` and standalone into `tests/logic`.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "sophisticateditemactions";

// ── Core constants (verified from sophisticateditemactions-1.21.1-0.5.18.441.jar) ──────────

/// Radius in blocks for highlighting nearby storages containing an item (`HighlightHandler.HIGHLIGHT_RANGE`).
pub const HIGHLIGHT_RANGE: i32 = 32;

/// Radius in blocks for depositing to or restocking from nearby storages (`ItemTransferHandler.INTERACTION_RANGE`).
pub const INTERACTION_RANGE: i32 = 10;

/// RGB highlight color for exact stack+component matches (`HighlightHandler.MATCHING_STACK_HIGHLIGHT_COLOR`).
pub const MATCHING_STACK_HIGHLIGHT_COLOR: u32 = 0x4CAF50; // 5025616

/// RGB highlight color for same-item-different-components matches (`HighlightHandler.MATCHING_ITEM_HIGHLIGHT_COLOR`).
pub const MATCHING_ITEM_HIGHLIGHT_COLOR: u32 = 0x42A5F5; // 4367861

/// Minimum highlight display duration in ticks (`HighlightHandler.MIN_HIGHLIGHT_DURATION`).
pub const MIN_HIGHLIGHT_DURATION: u32 = 40;

/// Maximum highlight display duration in ticks (`HighlightHandler.MAX_HIGHLIGHT_DURATION`).
pub const MAX_HIGHLIGHT_DURATION: u32 = 160;

/// Default server setting for recipe restock (`Config.Server.recipeRestockEnabled`).
pub const DEFAULT_RECIPE_RESTOCK_ENABLED: bool = true;

/// Minimum slot count for a container to count as a discovery-nudge storage (`NudgeEligibilityDetector.MIN_STORAGE_SLOTS`).
pub const MIN_STORAGE_SLOTS: usize = 27;

/// Minimum slot count for a player inventory to qualify for discovery nudges (`NudgeEligibilityDetector.MIN_PLAYER_SLOTS`).
pub const MIN_PLAYER_SLOTS: usize = 36;

/// Starting progress along the flight curve (`ItemFlightAnimator.START_PROGRESS`).
pub const FLIGHT_START_PROGRESS: f32 = 0.12;

/// Initial launch impulse lift (`ItemFlightAnimator.LAUNCH_PUSH`).
pub const FLIGHT_LAUNCH_PUSH: f64 = 0.25;

/// Direction overlay constants (`HighlightDirectionOverlay`).
pub const OVERLAY_LINE_WIDTH: i32 = 182;
pub const OVERLAY_LINE_HEIGHT: i32 = 5;
pub const OVERLAY_DOT_SIZE: i32 = 5;
pub const OVERLAY_HUD_Y_OFFSET: i32 = 80;
pub const OVERLAY_MAX_VISIBILITY_CHECK_POSITIONS: usize = 4;
pub const OVERLAY_MAX_TRACKED_YAW: f32 = 55.0;
pub const OVERLAY_GROUP_YAW_DEGREES: f32 = 7.0;
pub const OVERLAY_HIDE_CENTER_YAW: f32 = 25.0;
pub const OVERLAY_HIDE_DISTANCE: f64 = 10.0;
pub const OVERLAY_FADE_STEP: f32 = 0.04;

/// Maximum chunk span along one axis per `LevelRef::block_entities` call so total chunks stay <= 64.
pub const MAX_CHUNK_TILE_AXIS: i32 = 4;

/// Default keybind IDs registered under `sophisticateditemactions`.
pub const KEY_HIGHLIGHT: &str = "highlight";
pub const KEY_DEPOSIT: &str = "deposit";
pub const KEY_RESTOCK: &str = "restock";

/// Default keybind keys verified from `ClientEventHandler.<clinit>` in
/// `sophisticateditemactions-1.21.1-0.5.18.441.jar`:
/// GLFW 59 (`;`), GLFW 39 (`'`), GLFW 92 (`\`).
pub const KEY_HIGHLIGHT_DEFAULT: &str = "key.keyboard.semicolon";
pub const KEY_DEPOSIT_DEFAULT: &str = "key.keyboard.apostrophe";
pub const KEY_RESTOCK_DEFAULT: &str = "key.keyboard.backslash";

/// HUD layer ID for the highlight direction compass overlay.
pub const HUD_LAYER_DIRECTIONS: &str = "sophisticateditemactions:highlight_directions";

/// Custom payload channel IDs (under our own namespace only).
pub const CHANNEL_HIGHLIGHTS: &str = "sophisticateditemactions:highlights";
pub const CHANNEL_ACTION: &str = "sophisticateditemactions:action";

/// Default player inventory slot ranges (matching `ItemTransferHandler`).
pub const HOTBAR_START: usize = 0;
pub const HOTBAR_END: usize = 9;
pub const MAIN_INV_START: usize = 9;
pub const MAIN_INV_END: usize = 36;

/// Maximum number of highlighted blocks encoded in one payload frame.
pub const MAX_SYNCED_HIGHLIGHTS: usize = 256;

/// Valid deposit probe directions matching `StandardStorageActionHandler.DEPOSIT_DIRECTIONS`
/// (Up, North, South, West, East — intentionally omitting Down first, then fallback to None).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProbeSide {
    Up,
    North,
    South,
    West,
    East,
}

pub const DEPOSIT_DIRECTIONS: [ProbeSide; 5] = [
    ProbeSide::Up,
    ProbeSide::North,
    ProbeSide::South,
    ProbeSide::West,
    ProbeSide::East,
];

/// Basic identifier validation for Horizon mod/item ids.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Convert a 24-bit RGB integer into packed opaque `0xAARRGGBB`.
pub const fn argb_opaque(rgb: u32) -> u32 {
    0xFF00_0000 | (rgb & 0x00FF_FFFF)
}

/// Convert a 24-bit RGB integer and normalized `alpha` (`0.0..=1.0`) into packed `0xAARRGGBB`.
pub fn argb_with_alpha(rgb: u32, alpha: f32) -> u32 {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    (a << 24) | (rgb & 0x00FF_FFFF)
}

/// Convert a 24-bit RGB integer into normalized `[r, g, b]` floats in `0.0..=1.0`.
pub fn rgb_floats(rgb: u32) -> [f32; 3] {
    [
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
    ]
}

// ── Matching ────────────────────────────────────────────────────────────────────────────────

/// Result of matching a target item against a container (`ItemMatchResult`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemMatchResult {
    NoMatch = 0,
    MatchingItem = 1,
    MatchingStack = 2,
}

impl ItemMatchResult {
    /// Combine two match results, preserving the highest-priority match.
    pub fn combine(self, other: Self) -> Self {
        if other > self { other } else { self }
    }

    /// Highlight RGB color for this match level, or `None` for `NoMatch`.
    pub const fn highlight_color(self) -> Option<u32> {
        match self {
            Self::MatchingStack => Some(MATCHING_STACK_HIGHLIGHT_COLOR),
            Self::MatchingItem => Some(MATCHING_ITEM_HIGHLIGHT_COLOR),
            Self::NoMatch => None,
        }
    }

    /// Whether a match was found (either stack or item).
    pub const fn is_match(self) -> bool {
        !matches!(self, Self::NoMatch)
    }
}

/// Pure representation of an item stack (item id + count + max stack + component signature).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StackView {
    pub item_id: String,
    pub count: u32,
    pub max_stack: u32,
    /// Canonical hash/key for components (empty string for plain un-tagged stacks).
    pub components_key: String,
}

impl StackView {
    pub fn new(item_id: impl Into<String>, count: u32, max_stack: u32) -> Self {
        Self {
            item_id: item_id.into(),
            count,
            max_stack: max_stack.max(1),
            components_key: String::new(),
        }
    }

    pub fn with_components(mut self, key: impl Into<String>) -> Self {
        self.components_key = key.into();
        self
    }

    /// Match this stack against a candidate stack (`MatchingStack`, `MatchingItem`, or `NoMatch`).
    pub fn match_against(&self, candidate: &Self) -> ItemMatchResult {
        if self.item_id != candidate.item_id || candidate.count == 0 || self.count == 0 {
            ItemMatchResult::NoMatch
        } else if self.components_key == candidate.components_key {
            ItemMatchResult::MatchingStack
        } else {
            ItemMatchResult::MatchingItem
        }
    }

    /// Whether two stacks can merge together (same item id and same components key).
    pub fn can_stack_with(&self, other: &Self) -> bool {
        self.item_id == other.item_id && self.components_key == other.components_key
    }
}

/// Match a target stack against a container's slots.
pub fn match_container<'a>(
    target: &StackView,
    slots: impl IntoIterator<Item = &'a Option<StackView>>,
) -> ItemMatchResult {
    let mut best = ItemMatchResult::NoMatch;
    for slot in slots.into_iter().flatten() {
        best = best.combine(target.match_against(slot));
        if best == ItemMatchResult::MatchingStack {
            return best;
        }
    }
    best
}

// ── Spatial & highlight calculations ────────────────────────────────────────────────────────

/// Squared Euclidean distance between a continuous point and the center of a block position.
pub fn block_distance_sq(origin: [f64; 3], block: [i32; 3]) -> f64 {
    let dx = origin[0] - (block[0] as f64 + 0.5);
    let dy = origin[1] - (block[1] as f64 + 0.5);
    let dz = origin[2] - (block[2] as f64 + 0.5);
    dx * dx + dy * dy + dz * dz
}

/// Squared Euclidean distance between two continuous points.
pub fn distance_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

/// Check whether `block` center lies within spherical `range` of `origin`.
pub fn within_range(origin: [f64; 3], block: [i32; 3], range: i32) -> bool {
    let r = range.max(0) as f64;
    block_distance_sq(origin, block) <= r * r
}

/// Compute highlight duration in ticks (`HighlightHandler.getHighlightDuration`):
/// `40 + round(min(sqrt(max_dist_sq) / 32.0, 1.0) * 120.0)` clamped to `40..=160`.
pub fn compute_highlight_duration(max_dist_sq: f64) -> u32 {
    if !max_dist_sq.is_finite() || max_dist_sq <= 0.0 {
        return MIN_HIGHLIGHT_DURATION;
    }
    let ratio = (max_dist_sq.sqrt() / HIGHLIGHT_RANGE as f64).min(1.0);
    let extra = (ratio * (MAX_HIGHLIGHT_DURATION - MIN_HIGHLIGHT_DURATION) as f64).round() as u32;
    (MIN_HIGHLIGHT_DURATION + extra).clamp(MIN_HIGHLIGHT_DURATION, MAX_HIGHLIGHT_DURATION)
}

/// Deterministic canonical group key for a multi-block storage (e.g., double chest).
pub fn highlight_group_key(positions: &[[i32; 3]], fallback: [i32; 3]) -> [i32; 3] {
    positions.iter().copied().min().unwrap_or(fallback)
}

/// Tile a block-space box `[min, max)` into sub-boxes each covering at most
/// `MAX_CHUNK_TILE_AXIS x MAX_CHUNK_TILE_AXIS` chunks (<= 16 chunks, safely below Horizon's 64-chunk cap).
pub fn tile_chunk_boxes(min: [i32; 3], max: [i32; 3]) -> Vec<([i32; 3], [i32; 3])> {
    if min[0] >= max[0] || min[1] >= max[1] || min[2] >= max[2] {
        return Vec::new();
    }
    let step = MAX_CHUNK_TILE_AXIS * 16;
    let cmin_x = min[0].div_euclid(16) * 16;
    let cmin_z = min[2].div_euclid(16) * 16;
    let mut out = Vec::new();
    let mut x = cmin_x;
    while x < max[0] {
        let bx0 = x.max(min[0]);
        let bx1 = (x + step).min(max[0]);
        let mut z = cmin_z;
        while z < max[2] {
            let bz0 = z.max(min[2]);
            let bz1 = (z + step).min(max[2]);
            if bx0 < bx1 && bz0 < bz1 {
                out.push(([bx0, min[1], bz0], [bx1, max[1], bz1]));
            }
            z += step;
        }
        x += step;
    }
    out
}

/// Compute the 12 edges of an axis-aligned wireframe cube around `pos`, inflated by `inflate`.
pub fn wireframe_box_edges(pos: [i32; 3], inflate: f64) -> [[[f64; 3]; 2]; 12] {
    let x0 = pos[0] as f64 - inflate;
    let y0 = pos[1] as f64 - inflate;
    let z0 = pos[2] as f64 - inflate;
    let x1 = pos[0] as f64 + 1.0 + inflate;
    let y1 = pos[1] as f64 + 1.0 + inflate;
    let z1 = pos[2] as f64 + 1.0 + inflate;

    let c000 = [x0, y0, z0];
    let c100 = [x1, y0, z0];
    let c110 = [x1, y1, z0];
    let c010 = [x0, y1, z0];
    let c001 = [x0, y0, z1];
    let c101 = [x1, y0, z1];
    let c111 = [x1, y1, z1];
    let c011 = [x0, y1, z1];

    [
        // Bottom face
        [c000, c100],
        [c100, c101],
        [c101, c001],
        [c001, c000],
        // Top face
        [c010, c110],
        [c110, c111],
        [c111, c011],
        [c011, c010],
        // Vertical pillars
        [c000, c010],
        [c100, c110],
        [c101, c111],
        [c001, c011],
    ]
}

/// Sample a point along the item flight arc (`ItemFlightAnimator`).
pub fn sample_flight_point(start: [f64; 3], end: [f64; 3], progress: f32) -> [f64; 3] {
    let p = progress.clamp(0.0, 1.0) as f64;
    let t = FLIGHT_START_PROGRESS as f64 + (1.0 - FLIGHT_START_PROGRESS as f64) * p;
    let arc_lift = 4.0 * t * (1.0 - t) * FLIGHT_LAUNCH_PUSH;
    [
        start[0] + (end[0] - start[0]) * t,
        start[1] + (end[1] - start[1]) * t + arc_lift,
        start[2] + (end[2] - start[2]) * t,
    ]
}

/// Normalize an angle in degrees into `[-180.0, 180.0]`.
pub fn wrap_degrees(mut deg: f32) -> f32 {
    deg %= 360.0;
    if deg >= 180.0 {
        deg -= 360.0;
    }
    if deg < -180.0 {
        deg += 360.0;
    }
    deg
}

/// A grouped indicator dot on the horizontal highlight direction bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionDot {
    /// Horizontal pixel offset from the bar center (`-LINE_WIDTH/2 ..= LINE_WIDTH/2`).
    pub x_offset: f32,
    /// Relative yaw in degrees (`-55.0 ..= 55.0`).
    pub relative_yaw: f32,
    /// Highest-priority RGB highlight color in this group.
    pub color: u32,
    /// Number of highlighted containers merged into this dot.
    pub count: usize,
}

/// Compute grouped direction dots for `HighlightDirectionOverlay`.
///
/// Targets closer than `OVERLAY_HIDE_DISTANCE` and within `±OVERLAY_HIDE_CENTER_YAW` are hidden
/// because the player is already looking straight at them.
pub fn compute_direction_dots(
    player_pos: [f64; 3],
    player_yaw_deg: f32,
    targets: &[([i32; 3], u32)],
) -> Vec<DirectionDot> {
    let mut raw: Vec<(f32, u32)> = Vec::new();
    for &(pos, color) in targets {
        let dx = (pos[0] as f64 + 0.5) - player_pos[0];
        let dz = (pos[2] as f64 + 0.5) - player_pos[2];
        let dist = (dx * dx + dz * dz).sqrt();
        // Minecraft yaw: 0 = south (+Z), -90 = east (+X), 90 = west (-X), 180 = north (-Z).
        let target_yaw = (-dx).atan2(dz).to_degrees() as f32;
        let rel = wrap_degrees(target_yaw - player_yaw_deg);
        if dist <= OVERLAY_HIDE_DISTANCE && rel.abs() <= OVERLAY_HIDE_CENTER_YAW {
            continue;
        }
        let clamped = rel.clamp(-OVERLAY_MAX_TRACKED_YAW, OVERLAY_MAX_TRACKED_YAW);
        raw.push((clamped, color));
    }

    raw.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut groups: Vec<(f32, u32, usize)> = Vec::new();
    for (yaw, color) in raw {
        if let Some(last) = groups.last_mut()
            && (yaw - last.0).abs() <= OVERLAY_GROUP_YAW_DEGREES
        {
            let total = last.2 + 1;
            last.0 = (last.0 * last.2 as f32 + yaw) / total as f32;
            // Matching stack (green) takes visual priority over matching item (blue).
            if color == MATCHING_STACK_HIGHLIGHT_COLOR {
                last.1 = color;
            }
            last.2 = total;
            continue;
        }
        groups.push((yaw, color, 1));
    }

    let half_w = OVERLAY_LINE_WIDTH as f32 * 0.5;
    groups
        .into_iter()
        .map(|(yaw, color, count)| DirectionDot {
            x_offset: (yaw / OVERLAY_MAX_TRACKED_YAW) * half_w,
            relative_yaw: yaw,
            color,
            count,
        })
        .collect()
}

/// Compute fade alpha for `HighlightDirectionOverlay` from remaining ticks using `OVERLAY_FADE_STEP`.
pub fn overlay_alpha(remaining_ticks: f32) -> f32 {
    if !remaining_ticks.is_finite() || remaining_ticks <= 0.0 {
        return 0.0;
    }
    (remaining_ticks * OVERLAY_FADE_STEP).clamp(0.0, 1.0)
}

/// Compute the centered `[x, y, w, h]` rectangle for the direction overlay track in GUI pixels.
pub fn overlay_bar_rect(gui_size: [f32; 2]) -> [f32; 4] {
    let w = OVERLAY_LINE_WIDTH as f32;
    let h = OVERLAY_LINE_HEIGHT as f32;
    let x = ((gui_size[0] - w) * 0.5).max(0.0);
    let y = (gui_size[1] - OVERLAY_HUD_Y_OFFSET as f32).max(0.0);
    [x, y, w, h]
}

/// Compute the `[x, y, w, h]` rectangle for a single `OVERLAY_DOT_SIZE` dot on the direction bar.
pub fn overlay_dot_rect(bar_rect: [f32; 4], x_offset: f32) -> [f32; 4] {
    let s = OVERLAY_DOT_SIZE as f32;
    let cx = bar_rect[0] + bar_rect[2] * 0.5 + x_offset;
    let cy = bar_rect[1] + bar_rect[3] * 0.5;
    [cx - s * 0.5, cy - s * 0.5, s, s]
}

// ── Scope & transfer planners ───────────────────────────────────────────────────────────────

/// Inventory slot scope for deposit / restock commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryScope {
    /// Only the currently held hotbar slot.
    Held,
    /// Slots `0..9`.
    Hotbar,
    /// Slots `9..36`.
    Main,
    /// Slots `0..36`.
    All,
}

impl InventoryScope {
    pub fn parse(word: &str) -> Option<Self> {
        match word.to_ascii_lowercase().as_str() {
            "held" | "hand" => Some(Self::Held),
            "hotbar" => Some(Self::Hotbar),
            "main" | "inventory" | "inv" => Some(Self::Main),
            "all" | "both" => Some(Self::All),
            _ => None,
        }
    }

    /// Inclusive-exclusive slot index range `(start, end)`.
    pub fn range(self, selected_slot: usize) -> (usize, usize) {
        match self {
            Self::Held => {
                let s = selected_slot.min(HOTBAR_END - 1);
                (s, s + 1)
            }
            Self::Hotbar => (HOTBAR_START, HOTBAR_END),
            Self::Main => (MAIN_INV_START, MAIN_INV_END),
            Self::All => (HOTBAR_START, MAIN_INV_END),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Held => "held slot",
            Self::Hotbar => "hotbar",
            Self::Main => "main inventory",
            Self::All => "inventory",
        }
    }
}

/// Snapshot of one nearby container for pure planning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerSnapshot {
    pub pos: [i32; 3],
    pub slots: Vec<Option<StackView>>,
}

impl ContainerSnapshot {
    pub fn new(pos: [i32; 3], slots: Vec<Option<StackView>>) -> Self {
        Self { pos, slots }
    }
}

/// One planned item move between a player slot and a container slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedTransfer {
    pub player_slot: usize,
    pub container_pos: [i32; 3],
    pub container_slot: usize,
    pub item_id: String,
    pub components_key: String,
    pub count: u32,
}

/// Summary of a deposit or restock plan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TransferSummary {
    pub transfers: Vec<PlannedTransfer>,
    pub total_items: u32,
    pub distinct_items: usize,
    pub containers_touched: usize,
    pub failed_slots: usize,
}

impl TransferSummary {
    fn from_transfers(transfers: Vec<PlannedTransfer>, failed_slots: usize) -> Self {
        let total_items: u32 = transfers.iter().map(|t| t.count).sum();
        let distinct: BTreeSet<&str> = transfers.iter().map(|t| t.item_id.as_str()).collect();
        let containers: BTreeSet<[i32; 3]> = transfers.iter().map(|t| t.container_pos).collect();
        Self {
            distinct_items: distinct.len(),
            containers_touched: containers.len(),
            total_items,
            failed_slots,
            transfers,
        }
    }
}

/// Sort container indices by match priority (descending), then distance (ascending), then position.
pub fn sorted_container_order(
    player_pos: [f64; 3],
    containers: &[ContainerSnapshot],
    target: &StackView,
) -> Vec<(usize, ItemMatchResult)> {
    let mut scored: Vec<(usize, ItemMatchResult, f64, [i32; 3])> = containers
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let m = match_container(target, &c.slots);
            let d = block_distance_sq(player_pos, c.pos);
            (i, m, d, c.pos)
        })
        .filter(|(_, m, _, _)| m.is_match())
        .collect();
    scored.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| a.3.cmp(&b.3))
    });
    scored.into_iter().map(|(i, m, _, _)| (i, m)).collect()
}

/// Plan depositing items from `player_slots[range]` into nearby containers that already contain them.
///
/// Follows Sophisticated Item Actions priority (`ItemTransferHandler` + `StandardStorageActionHandler`):
/// 1. Containers with an exact `MatchingStack` tier before `MatchingItem` tier.
/// 2. Nearest container first within each tier, with deterministic coordinate tie-break.
/// 3. Pass 1 merges into existing compatible stacks across ALL containers in the tier before
///    Pass 2 places remainders into empty slots across containers in that tier.
pub fn plan_deposit(
    player_pos: [f64; 3],
    player_slots: &mut [Option<StackView>],
    range: (usize, usize),
    containers: &mut [ContainerSnapshot],
    matching_stack_only: bool,
) -> TransferSummary {
    let mut transfers = Vec::new();
    let mut failed_slots = 0usize;
    let start = range.0.min(player_slots.len());
    let end = range.1.min(player_slots.len());

    for p_slot in start..end {
        let Some(src) = player_slots[p_slot].clone() else {
            continue;
        };
        if src.count == 0 {
            continue;
        }
        let mut remaining = src.count;
        let order = sorted_container_order(player_pos, containers, &src);
        let tiers: &[ItemMatchResult] = if matching_stack_only {
            &[ItemMatchResult::MatchingStack]
        } else {
            &[ItemMatchResult::MatchingStack, ItemMatchResult::MatchingItem]
        };

        for &tier in tiers {
            if remaining == 0 {
                break;
            }
            let tier_indices: Vec<usize> = order
                .iter()
                .filter_map(|&(ci, m)| (m == tier).then_some(ci))
                .collect();
            if tier_indices.is_empty() {
                continue;
            }
            // Pass 1: top up existing compatible stacks across ALL containers in this tier.
            for &ci in &tier_indices {
                if remaining == 0 {
                    break;
                }
                let c = &mut containers[ci];
                for cs in 0..c.slots.len() {
                    if remaining == 0 {
                        break;
                    }
                    if let Some(existing) = &mut c.slots[cs]
                        && existing.can_stack_with(&src)
                        && existing.count < existing.max_stack
                    {
                        let space = existing.max_stack - existing.count;
                        let moved = space.min(remaining);
                        existing.count += moved;
                        remaining -= moved;
                        transfers.push(PlannedTransfer {
                            player_slot: p_slot,
                            container_pos: c.pos,
                            container_slot: cs,
                            item_id: src.item_id.clone(),
                            components_key: src.components_key.clone(),
                            count: moved,
                        });
                    }
                }
            }
            // Pass 2: place remainder into empty slots across containers in this tier.
            for &ci in &tier_indices {
                if remaining == 0 {
                    break;
                }
                let c = &mut containers[ci];
                for cs in 0..c.slots.len() {
                    if remaining == 0 {
                        break;
                    }
                    if c.slots[cs].is_none() {
                        let moved = src.max_stack.min(remaining);
                        let mut placed = src.clone();
                        placed.count = moved;
                        c.slots[cs] = Some(placed);
                        remaining -= moved;
                        transfers.push(PlannedTransfer {
                            player_slot: p_slot,
                            container_pos: c.pos,
                            container_slot: cs,
                            item_id: src.item_id.clone(),
                            components_key: src.components_key.clone(),
                            count: moved,
                        });
                    }
                }
            }
        }
        if remaining == src.count {
            failed_slots += 1;
        } else if remaining == 0 {
            player_slots[p_slot] = None;
        } else if let Some(slot) = &mut player_slots[p_slot] {
            slot.count = remaining;
        }
    }

    TransferSummary::from_transfers(transfers, failed_slots)
}

/// Plan restocking partial stacks inside `player_slots[range]` from nearby containers.
pub fn plan_restock_scope(
    player_pos: [f64; 3],
    player_slots: &mut [Option<StackView>],
    range: (usize, usize),
    containers: &mut [ContainerSnapshot],
) -> TransferSummary {
    let mut transfers = Vec::new();
    let mut failed_slots = 0usize;
    let start = range.0.min(player_slots.len());
    let end = range.1.min(player_slots.len());

    for p_slot in start..end {
        let Some(dst) = player_slots[p_slot].clone() else {
            continue;
        };
        if dst.count == 0 || dst.count >= dst.max_stack {
            continue;
        }
        let mut need = dst.max_stack - dst.count;
        let moved_here = pull_from_containers(
            player_pos,
            containers,
            p_slot,
            &dst,
            &mut need,
            &mut transfers,
        );
        if moved_here == 0 {
            failed_slots += 1;
        } else if let Some(slot) = &mut player_slots[p_slot] {
            slot.count += moved_here;
        }
    }

    TransferSummary::from_transfers(transfers, failed_slots)
}

/// Plan restocking up to `requested_count` of `target` into `player_slots[0..MAIN_INV_END]`,
/// topping up partial stacks before occupying empty slots.
pub fn plan_restock_item(
    player_pos: [f64; 3],
    player_slots: &mut [Option<StackView>],
    containers: &mut [ContainerSnapshot],
    target: &StackView,
    requested_count: u32,
) -> TransferSummary {
    let mut transfers = Vec::new();
    let mut remaining = requested_count;
    let limit = MAIN_INV_END.min(player_slots.len());

    // Pass 1: top up existing compatible stacks.
    for p_slot in 0..limit {
        if remaining == 0 {
            break;
        }
        let space = match &player_slots[p_slot] {
            Some(s) if s.can_stack_with(target) && s.count < s.max_stack => {
                (s.max_stack - s.count).min(remaining)
            }
            _ => continue,
        };
        let mut need = space;
        let moved = pull_from_containers(
            player_pos,
            containers,
            p_slot,
            target,
            &mut need,
            &mut transfers,
        );
        if moved > 0 {
            if let Some(slot) = &mut player_slots[p_slot] {
                slot.count += moved;
            }
            remaining -= moved;
        }
    }

    // Pass 2: occupy empty slots.
    for p_slot in 0..limit {
        if remaining == 0 {
            break;
        }
        if player_slots[p_slot].is_some() {
            continue;
        }
        let space = target.max_stack.min(remaining);
        let mut need = space;
        let moved = pull_from_containers(
            player_pos,
            containers,
            p_slot,
            target,
            &mut need,
            &mut transfers,
        );
        if moved > 0 {
            let mut placed = target.clone();
            placed.count = moved;
            player_slots[p_slot] = Some(placed);
            remaining -= moved;
        }
    }

    let failed = if remaining == requested_count && requested_count > 0 {
        1
    } else {
        0
    };
    TransferSummary::from_transfers(transfers, failed)
}

/// Plan restocking the first available alternative from `candidates` (matches `restockAlternativeItem`).
pub fn plan_restock_alternatives(
    player_pos: [f64; 3],
    player_slots: &mut [Option<StackView>],
    containers: &mut [ContainerSnapshot],
    candidates: &[StackView],
    requested_count: u32,
) -> TransferSummary {
    for candidate in candidates {
        let mut trial_player = player_slots.to_vec();
        let mut trial_containers = containers.to_vec();
        let summary = plan_restock_item(
            player_pos,
            &mut trial_player,
            &mut trial_containers,
            candidate,
            requested_count,
        );
        if summary.total_items > 0 {
            player_slots.clone_from_slice(&trial_player);
            containers.clone_from_slice(&trial_containers);
            return summary;
        }
    }
    TransferSummary {
        failed_slots: usize::from(!candidates.is_empty()),
        ..Default::default()
    }
}

/// Compute missing recipe ingredient counts after reserving items already held in `player_inventory`.
///
/// Each element of `ingredients` is a list of acceptable alternative item IDs for one recipe slot,
/// paired with the count needed for that slot. Items in `player_inventory` are consumed from a local
/// reservation map so a single plank isn't counted as satisfying two separate recipe slots.
pub fn compute_recipe_shortfalls(
    player_inventory: &BTreeMap<String, u32>,
    ingredients: &[(Vec<String>, u32)],
) -> Vec<(Vec<String>, u32)> {
    let mut reserved = player_inventory.clone();
    let mut missing = Vec::new();
    for (alts, needed) in ingredients {
        if *needed == 0 || alts.is_empty() {
            continue;
        }
        let mut rem = *needed;
        for id in alts {
            if rem == 0 {
                break;
            }
            if let Some(avail) = reserved.get_mut(id)
                && *avail > 0
            {
                let used = (*avail).min(rem);
                *avail -= used;
                rem -= used;
            }
        }
        if rem > 0 {
            missing.push((alts.clone(), rem));
        }
    }
    missing
}

/// Plan restocking one set of recipe ingredients, where each entry is a list of acceptable alternatives.
pub fn plan_restock_recipe(
    player_pos: [f64; 3],
    player_slots: &mut [Option<StackView>],
    containers: &mut [ContainerSnapshot],
    ingredients: &[Vec<StackView>],
) -> TransferSummary {
    let mut all_transfers = Vec::new();
    let mut failed = 0usize;
    for alts in ingredients {
        let count = alts.first().map(|s| s.count.max(1)).unwrap_or(1);
        let summary =
            plan_restock_alternatives(player_pos, player_slots, containers, alts, count);
        if summary.total_items == 0 {
            failed += 1;
        } else {
            all_transfers.extend(summary.transfers);
        }
    }
    TransferSummary::from_transfers(all_transfers, failed)
}

fn pull_from_containers(
    player_pos: [f64; 3],
    containers: &mut [ContainerSnapshot],
    player_slot: usize,
    target: &StackView,
    need: &mut u32,
    out: &mut Vec<PlannedTransfer>,
) -> u32 {
    let mut moved_total = 0u32;
    let mut order: Vec<(usize, f64, [i32; 3])> = containers
        .iter()
        .enumerate()
        .map(|(i, c)| (i, block_distance_sq(player_pos, c.pos), c.pos))
        .collect();
    order.sort_by(|a, b| {
        a.1.partial_cmp(&b.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.2.cmp(&b.2))
    });

    for (ci, _, _) in order {
        if *need == 0 {
            break;
        }
        let c = &mut containers[ci];
        for cs in 0..c.slots.len() {
            if *need == 0 {
                break;
            }
            let take = match &c.slots[cs] {
                Some(s) if s.can_stack_with(target) && s.count > 0 => s.count.min(*need),
                _ => continue,
            };
            if let Some(s) = &mut c.slots[cs] {
                s.count -= take;
                if s.count == 0 {
                    c.slots[cs] = None;
                }
            }
            *need -= take;
            moved_total += take;
            out.push(PlannedTransfer {
                player_slot,
                container_pos: c.pos,
                container_slot: cs,
                item_id: target.item_id.clone(),
                components_key: target.components_key.clone(),
                count: take,
            });
        }
    }
    moved_total
}

// ── Server config & Discovery Nudges state machine ──────────────────────────────────────────

/// Server-side mod configuration (`Config.Server`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerConfig {
    pub recipe_restock_enabled: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            recipe_restock_enabled: DEFAULT_RECIPE_RESTOCK_ENABLED,
        }
    }
}

/// Hint categories (`NudgeHintType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NudgeHintType {
    Highlight,
    Restock,
    Deposit,
}

impl NudgeHintType {
    pub const ALL: [Self; 3] = [Self::Highlight, Self::Restock, Self::Deposit];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Highlight => "highlight",
            Self::Restock => "restock",
            Self::Deposit => "deposit",
        }
    }
}

/// Discovery nudges configuration with exact ATM10A defaults (`Config.DiscoveryNudges`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NudgeConfig {
    pub enabled: bool,
    pub global_cooldown_ticks: u64,
    pub max_nudges_per_session: u32,
    pub action_cooldown_ticks: u64,
    pub max_successful_uses_before_suppressing: u32,
    pub highlight_action_threshold: i32,
    pub restock_action_threshold: i32,
    pub deposit_action_threshold: i32,
    pub highlight_enabled: bool,
    pub restock_enabled: bool,
    pub deposit_enabled: bool,
    pub check_interval_ticks: u64,
}

impl Default for NudgeConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            global_cooldown_ticks: 144_000, // 2 hours
            max_nudges_per_session: 3,
            action_cooldown_ticks: 288_000, // 4 hours
            max_successful_uses_before_suppressing: 5,
            highlight_action_threshold: 4,
            restock_action_threshold: 3,
            deposit_action_threshold: 3,
            highlight_enabled: true,
            restock_enabled: true,
            deposit_enabled: true,
            check_interval_ticks: 40,
        }
    }
}

impl NudgeConfig {
    pub const fn is_hint_enabled(&self, hint: NudgeHintType) -> bool {
        match hint {
            NudgeHintType::Highlight => self.highlight_enabled,
            NudgeHintType::Restock => self.restock_enabled,
            NudgeHintType::Deposit => self.deposit_enabled,
        }
    }

    pub const fn threshold(&self, hint: NudgeHintType) -> i32 {
        match hint {
            NudgeHintType::Highlight => self.highlight_action_threshold,
            NudgeHintType::Restock => self.restock_action_threshold,
            NudgeHintType::Deposit => self.deposit_action_threshold,
        }
    }
}

/// Persisted per-action nudge counters (`PersistedNudgeActionState`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NudgeActionState {
    pub manual_actions: u32,
    pub successful_uses: u32,
    pub last_triggered_tick: Option<u64>,
    pub suppressed: bool,
}

/// Per-player discovery nudge tracker (`ItemActionNudgeManager` + `NudgeSessionState`).
#[derive(Clone, Debug, Default)]
pub struct NudgeTracker {
    pub actions: BTreeMap<NudgeHintType, NudgeActionState>,
    pub session_nudges_shown: u32,
    pub last_global_nudge_tick: Option<u64>,
    /// Open container session tracking: (total item count at open, saw_take, saw_put).
    pub active_session: Option<(u64, bool, bool)>,
}

impl NudgeTracker {
    pub fn state_mut(&mut self, hint: NudgeHintType) -> &mut NudgeActionState {
        self.actions.entry(hint).or_default()
    }

    pub fn state(&self, hint: NudgeHintType) -> NudgeActionState {
        self.actions.get(&hint).cloned().unwrap_or_default()
    }

    /// Call when a player opens a qualifying storage container (`slot_count >= MIN_STORAGE_SLOTS`).
    pub fn on_container_opened(&mut self, player_item_total: u64, slot_count: usize) {
        if let Some(prev) = self.active_session.take() {
            self.finish_session(prev);
        }
        if slot_count >= MIN_STORAGE_SLOTS {
            self.active_session = Some((player_item_total, false, false));
        }
    }

    /// Call when the player's inventory changes while a container is open.
    pub fn on_inventory_delta(&mut self, new_player_item_total: u64) {
        if let Some((last_total, saw_restock, saw_deposit)) = &mut self.active_session {
            if new_player_item_total > *last_total {
                *saw_restock = true;
            } else if new_player_item_total < *last_total {
                *saw_deposit = true;
            }
            *last_total = new_player_item_total;
        }
    }

    /// Flush the currently active container session, updating manual counters.
    pub fn close_active_session(&mut self) {
        if let Some(session) = self.active_session.take() {
            self.finish_session(session);
        }
    }

    fn finish_session(&mut self, (_, saw_restock, saw_deposit): (u64, bool, bool)) {
        if !saw_restock && !saw_deposit {
            self.state_mut(NudgeHintType::Highlight).manual_actions += 1;
        } else {
            if saw_restock {
                self.state_mut(NudgeHintType::Restock).manual_actions += 1;
            }
            if saw_deposit {
                self.state_mut(NudgeHintType::Deposit).manual_actions += 1;
            }
        }
    }

    /// Record a successful keybind or command use of `hint`. Suppresses future nudges once
    /// `successful_uses >= max_successful_uses_before_suppressing`.
    pub fn record_successful_use(&mut self, hint: NudgeHintType, cfg: &NudgeConfig) {
        let s = self.state_mut(hint);
        s.successful_uses = s.successful_uses.saturating_add(1);
        s.manual_actions = 0;
        if s.successful_uses >= cfg.max_successful_uses_before_suppressing {
            s.suppressed = true;
        }
    }

    /// Evaluate whether any nudge should fire at `now_tick`. If so, marks it shown and returns it.
    pub fn evaluate(&mut self, now_tick: u64, cfg: &NudgeConfig) -> Option<NudgeHintType> {
        if !cfg.enabled || self.session_nudges_shown >= cfg.max_nudges_per_session {
            return None;
        }
        if let Some(last) = self.last_global_nudge_tick
            && now_tick.saturating_sub(last) < cfg.global_cooldown_ticks
        {
            return None;
        }

        for hint in NudgeHintType::ALL {
            if !cfg.is_hint_enabled(hint) {
                continue;
            }
            let threshold = cfg.threshold(hint);
            if threshold < 0 {
                continue;
            }
            let st = self.state(hint);
            if st.suppressed || st.successful_uses >= cfg.max_successful_uses_before_suppressing {
                continue;
            }
            if st.manual_actions < threshold as u32 {
                continue;
            }
            if let Some(last) = st.last_triggered_tick
                && now_tick.saturating_sub(last) < cfg.action_cooldown_ticks
            {
                continue;
            }
            let s = self.state_mut(hint);
            s.manual_actions = 0;
            s.last_triggered_tick = Some(now_tick);
            self.last_global_nudge_tick = Some(now_tick);
            self.session_nudges_shown += 1;
            return Some(hint);
        }
        None
    }

    /// Reset all counters and cooldowns.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

// ── Binary wire codecs (for Horizon custom payloads) ────────────────────────────────────────

/// Client -> server action triggered by a registered key mapping or container close event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ClientAction {
    Highlight = 1,
    Deposit = 2,
    Restock = 3,
    CloseContainer = 4,
}

impl ClientAction {
    pub fn encode(self) -> Vec<u8> {
        vec![self as u8]
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != 1 {
            return None;
        }
        match bytes[0] {
            1 => Some(Self::Highlight),
            2 => Some(Self::Deposit),
            3 => Some(Self::Restock),
            4 => Some(Self::CloseContainer),
            _ => None,
        }
    }
}

/// One highlighted container entry synced from server to client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncedHighlight {
    pub pos: [i32; 3],
    pub color: u32,
}

/// Server -> client highlight sync payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HighlightPacket {
    pub duration_ticks: u32,
    pub entries: Vec<SyncedHighlight>,
}

impl HighlightPacket {
    pub fn encode(&self) -> Vec<u8> {
        let count = self.entries.len().min(MAX_SYNCED_HIGHLIGHTS);
        let mut out = Vec::with_capacity(8 + count * 16);
        out.extend_from_slice(&self.duration_ticks.to_le_bytes());
        out.extend_from_slice(&(count as u32).to_le_bytes());
        for entry in self.entries.iter().take(count) {
            for coord in entry.pos {
                out.extend_from_slice(&coord.to_le_bytes());
            }
            out.extend_from_slice(&entry.color.to_le_bytes());
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 8 {
            return None;
        }
        let duration_ticks = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
        let count = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
        if count > MAX_SYNCED_HIGHLIGHTS || bytes.len() != 8 + count * 16 {
            return None;
        }
        let mut entries = Vec::with_capacity(count);
        for i in 0..count {
            let base = 8 + i * 16;
            let x = i32::from_le_bytes(bytes[base..base + 4].try_into().ok()?);
            let y = i32::from_le_bytes(bytes[base + 4..base + 8].try_into().ok()?);
            let z = i32::from_le_bytes(bytes[base + 8..base + 12].try_into().ok()?);
            let color = u32::from_le_bytes(bytes[base + 12..base + 16].try_into().ok()?);
            entries.push(SyncedHighlight {
                pos: [x, y, z],
                color,
            });
        }
        Some(Self {
            duration_ticks,
            entries,
        })
    }
}
