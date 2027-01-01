//! Pure domain rules for Entangled (`entangled`).
//!
//! Zero Horizon types live here so every rule, state machine, validation check,
//! and formatting helper can be unit-tested standalone in `tests/logic/`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "entangled";

/// Registry ID of the Entangled Block.
pub const BLOCK_ID: &str = "entangled:block";

/// Registry ID of the Entangled Binder item.
pub const BINDER_ID: &str = "entangled:item";

/// Registry ID of the Entangled block entity type.
pub const BLOCK_ENTITY_ID: &str = "entangled:tile";

/// Data component ID storing a binder's selected target block.
pub const BINDER_TARGET_COMPONENT: &str = "entangled:binder_target";

/// Data component ID storing a carried binding on an Entangled Block item.
pub const BLOCK_BINDING_COMPONENT: &str = "entangled:block_binding";

/// Block tag controlling invalid targets (or valid targets when `use_whitelist` is true).
pub const INVALID_TARGETS_TAG: &str = "entangled:invalid_targets";

/// Block tag controlling render blacklist.
pub const RENDER_BLACKLIST_BLOCK_TAG: &str = "entangled:render_blacklist";

/// Block entity type tag controlling render blacklist.
pub const RENDER_BLACKLIST_BE_TAG: &str = "entangled:render_blacklist";

/// Maximum recursion depth for entangled-to-entangled forwarding (matches upstream `callDepth < 10`).
pub const MAX_CALL_DEPTH: u32 = 10;

/// Entangled Block physical hardness (upstream `destroyTime = 1.0f`).
pub const BLOCK_HARDNESS: f32 = 1.0;

/// Entangled Block explosion resistance (upstream `explosionResistance = 2.0f`).
pub const BLOCK_RESISTANCE: f32 = 2.0;

/// Entangled Binder max stack size (upstream `maxStackSize = 1`).
pub const BINDER_MAX_STACK: u32 = 1;

/// Capability namespaces excluded from proxying (matches upstream `EntangledBlockApiProviders.isApiAllowed`).
pub const EXCLUDED_CAP_NAMESPACES: &[&str] = &["ae2", "refinedstorage"];

/// NBT field keys matching upstream `EntangledBlockEntity`.
pub mod nbt_keys {
    pub const BOUND: &str = "bound";
    pub const VALID: &str = "valid";
    pub const BOUND_X: &str = "boundx";
    pub const BOUND_Y: &str = "boundy";
    pub const BOUND_Z: &str = "boundz";
    pub const DIMENSION: &str = "dimension";
    pub const BLOCK_ID: &str = "block_id";
    pub const ANALOG: &str = "analogOutputSignal";

    /// Key for cached weak redstone signal on face index `0..6`.
    pub fn redstone_key(dir_idx: usize) -> String {
        format!("redstone{dir_idx}")
    }

    /// Key for cached direct redstone signal on face index `0..6`.
    pub fn direct_redstone_key(dir_idx: usize) -> String {
        format!("directRedstone{dir_idx}")
    }
}

/// Configuration mirroring upstream `EntangledConfig`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntangledConfig {
    /// Client: highlight bound block when looking at an entangled block.
    pub render_block_highlight: bool,
    /// Client: rotate rendered block inside entangled blocks.
    pub rotate_rendered_block: bool,
    /// General: allow binding across different dimensions.
    pub allow_dimensional: bool,
    /// General: max same-dimension binding range in blocks, or `-1` for infinite.
    pub max_distance: i32,
    /// General: treat `entangled:invalid_targets` tag as a whitelist instead of a blacklist.
    pub use_whitelist: bool,
}

impl Default for EntangledConfig {
    fn default() -> Self {
        Self {
            render_block_highlight: true,
            rotate_rendered_block: true,
            allow_dimensional: true,
            max_distance: -1,
            use_whitelist: false,
        }
    }
}

impl EntangledConfig {
    /// Validate and update `max_distance` (`-1` or `>= 0`).
    pub fn set_max_distance(&mut self, value: i32) -> Result<(), &'static str> {
        if value < -1 {
            return Err("max_distance must be -1 (infinite) or >= 0");
        }
        self.max_distance = value;
        Ok(())
    }

    /// Format the block item's range/dimension capability tooltip line.
    pub fn range_tooltip(&self) -> String {
        match (self.allow_dimensional, self.max_distance) {
            (true, -1) => "Can be bound to other blocks".to_string(),
            (true, d) => {
                format!("Can be bound to blocks up to {d} blocks away or to blocks in other dimensions")
            }
            (false, -1) => "Can be bound to blocks in the same dimension".to_string(),
            (false, d) => {
                format!("Can be bound to blocks in the same dimension up to {d} blocks away")
            }
        }
    }

    /// Format a summary line for `/entangled info`.
    pub fn summary(&self) -> String {
        let range = if self.max_distance == -1 {
            "infinite".to_string()
        } else {
            self.max_distance.to_string()
        };
        format!(
            "Entangled config: allowDimensional={}, maxDistance={}, useWhitelist={}, renderBlockHighlight={}, rotateRenderedBlock={}",
            self.allow_dimensional,
            range,
            self.use_whitelist,
            self.render_block_highlight,
            self.rotate_rendered_block
        )
    }
}

/// Visual blockstate property `state` on `entangled:block`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockVisualState {
    Unbound,
    BoundValid,
    BoundInvalid,
}

impl BlockVisualState {
    /// Exact blockstate property value matching `blockstates/block.json`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unbound => "unbound",
            Self::BoundValid => "bound_valid",
            Self::BoundInvalid => "bound_invalid",
        }
    }

    /// Parse from blockstate property string.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "unbound" => Some(Self::Unbound),
            "bound_valid" => Some(Self::BoundValid),
            "bound_invalid" => Some(Self::BoundInvalid),
            _ => None,
        }
    }

    /// Whether the state represents a bound block (valid or invalid).
    pub fn is_bound(self) -> bool {
        matches!(self, Self::BoundValid | Self::BoundInvalid)
    }

    /// Compute state from `(bound, valid)` flags (matches `EntangledBlockEntity.updateStateAndNeighbors`).
    pub fn from_flags(bound: bool, valid: bool) -> Self {
        if bound && valid {
            Self::BoundValid
        } else if bound {
            Self::BoundInvalid
        } else {
            Self::Unbound
        }
    }
}

/// Target stored on an Entangled Binder item (`entangled:binder_target`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BinderTarget {
    pub dimension: String,
    pub pos: [i32; 3],
    pub block_id: Option<String>,
}

impl BinderTarget {
    /// Whether this target already refers to `(dimension, pos)`.
    pub fn matches(&self, dimension: &str, pos: [i32; 3]) -> bool {
        self.dimension == dimension && self.pos == pos
    }

    /// Human-readable tooltip line for the binder item.
    pub fn format_tooltip(&self) -> String {
        let [x, y, z] = self.pos;
        match &self.block_id {
            Some(id) if !id.is_empty() => {
                format!("Linked to {id} in {} at ({x}, {y}, {z})", self.dimension)
            }
            _ => format!("Linked to a block in {} at ({x}, {y}, {z})", self.dimension),
        }
    }
}

/// Exact reasons binding an Entangled Block to a target can fail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BindError {
    UnknownDimension(String),
    WrongDimension,
    SelfBind,
    TooFar { max_distance: i32 },
}

impl BindError {
    /// Clean-room player-facing error message matching upstream semantics.
    pub fn message(&self) -> String {
        match self {
            Self::UnknownDimension(dim) => format!("Binder is bound to unknown dimension '{dim}'!"),
            Self::WrongDimension => "The targeted block must be in the same dimension!".to_string(),
            Self::SelfBind => "Can't bind a block to itself!".to_string(),
            Self::TooFar { .. } => "The targeted block is too far away!".to_string(),
        }
    }
}

/// Squared Euclidean distance between two block positions.
pub fn distance_sq(a: [i32; 3], b: [i32; 3]) -> f64 {
    let dx = f64::from(a[0]) - f64::from(b[0]);
    let dy = f64::from(a[1]) - f64::from(b[1]);
    let dz = f64::from(a[2]) - f64::from(b[2]);
    dx * dx + dy * dy + dz * dz
}

/// Validate binding an Entangled Block at `(block_dim, block_pos)` to `(target_dim, target_pos)`.
///
/// Mirrors upstream `EntangledBlock.canBindTo` exactly:
/// 1. Target dimension must exist (`known_target_dim`).
/// 2. Cross-dimension binding checks `config.allow_dimensional` (and ignores `max_distance`).
/// 3. Same-dimension binding rejects self-binding (`block_pos == target_pos`).
/// 4. If `config.max_distance != -1`, requires `distance < max_distance + 0.5`
///    (matching vanilla `BlockPos.closerThan(target, maxDistance + 0.5)`).
pub fn can_bind_to(
    config: &EntangledConfig,
    known_target_dim: bool,
    block_dim: &str,
    block_pos: [i32; 3],
    target_dim: &str,
    target_pos: [i32; 3],
) -> Result<(), BindError> {
    if !known_target_dim {
        return Err(BindError::UnknownDimension(target_dim.to_string()));
    }
    if block_dim != target_dim {
        return if config.allow_dimensional {
            Ok(())
        } else {
            Err(BindError::WrongDimension)
        };
    }
    if block_pos == target_pos {
        return Err(BindError::SelfBind);
    }
    if config.max_distance != -1 {
        let limit = f64::from(config.max_distance) + 0.5;
        if distance_sq(block_pos, target_pos) >= limit * limit {
            return Err(BindError::TooFar {
                max_distance: config.max_distance,
            });
        }
    }
    Ok(())
}

/// Check whether a target block is valid given `use_whitelist` and membership in `entangled:invalid_targets`.
///
/// Mirrors upstream `EntangledBlockEntity.isValidBlock`:
/// `useWhitelist == state.is(BLACKLISTED_BLOCKS)`.
pub fn is_valid_target(use_whitelist: bool, in_invalid_tag: bool) -> bool {
    use_whitelist == in_invalid_tag
}

/// Check whether a block capability ID is allowed to be proxied.
///
/// Mirrors upstream `EntangledBlockApiProviders.isApiAllowed`: excludes `ae2` and `refinedstorage`.
pub fn is_api_allowed(capability_id: &str) -> bool {
    let Some((namespace, path)) = capability_id.split_once(':') else {
        return false;
    };
    if namespace.is_empty() || path.is_empty() {
        return false;
    }
    !EXCLUDED_CAP_NAMESPACES.contains(&namespace)
}

/// Check whether a namespaced or bare resource ID is syntactically valid.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Cached redstone & comparator signals on an Entangled Block (matches upstream `EntangledBlockEntity`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedstoneCache {
    /// Weak signal per face (`0..6`, matching MC `Direction.get3DDataValue()`).
    pub weak: [u8; 6],
    /// Direct/strong signal per face (`0..6`).
    pub direct: [u8; 6],
    /// Analog comparator output (`-1` sentinel when never computed, else `0..=15`).
    pub analog: i32,
}

impl Default for RedstoneCache {
    fn default() -> Self {
        Self {
            weak: [0; 6],
            direct: [0; 6],
            analog: -1,
        }
    }
}

impl RedstoneCache {
    /// Clamp a raw signal integer to `0..=15`.
    pub fn clamp_signal(raw: i32) -> u8 {
        raw.clamp(0, 15) as u8
    }

    /// Update cached signals. Returns `true` if any value changed.
    pub fn update(&mut self, weak: [u8; 6], direct: [u8; 6], analog: i32) -> bool {
        let clamped_weak = weak.map(|v| v.min(15));
        let clamped_direct = direct.map(|v| v.min(15));
        let clamped_analog = analog.clamp(0, 15);
        let changed = self.weak != clamped_weak
            || self.direct != clamped_direct
            || self.analog != clamped_analog;
        if changed {
            self.weak = clamped_weak;
            self.direct = clamped_direct;
            self.analog = clamped_analog;
        }
        changed
    }

    /// Read weak signal for face index `0..6`.
    pub fn weak_signal(&self, dir_idx: usize) -> u8 {
        self.weak.get(dir_idx).copied().unwrap_or(0).min(15)
    }

    /// Read direct signal for face index `0..6`.
    pub fn direct_signal(&self, dir_idx: usize) -> u8 {
        self.direct.get(dir_idx).copied().unwrap_or(0).min(15)
    }

    /// Read analog comparator output clamped to `0..=15` (`-1` sentinel reads as `0`).
    pub fn analog_signal(&self) -> u8 {
        self.analog.clamp(0, 15) as u8
    }

    /// Maximum weak signal across all 6 faces.
    pub fn max_weak(&self) -> u8 {
        self.weak.iter().copied().max().unwrap_or(0)
    }

    /// Whether the analog signal has never been initialized.
    pub fn needs_init(&self) -> bool {
        self.analog == -1
    }
}

/// Vanilla container comparator formula: `0` if empty/zero-size, else `1 + floor(14 * sum_ratio / slots)`.
pub fn container_comparator_signal(slots: &[(u32, u32)]) -> u8 {
    if slots.is_empty() {
        return 0;
    }
    let mut non_empty = false;
    let mut total = 0.0_f64;
    for &(amount, capacity) in slots {
        if amount > 0 && capacity > 0 {
            non_empty = true;
            let clamped = amount.min(capacity);
            total += f64::from(clamped) / f64::from(capacity);
        }
    }
    if !non_empty {
        0
    } else {
        let scaled = (total / (slots.len() as f64) * 14.0).floor() as i32 + 1;
        scaled.clamp(0, 15) as u8
    }
}

/// Vanilla/energy comparator formula: `0` when empty or zero-capacity, else `1 + floor(14 * min(amount, cap) / cap)`.
pub fn ratio_comparator_signal(amount: u64, capacity: u64) -> u8 {
    if amount == 0 || capacity == 0 {
        0
    } else {
        let clamped = amount.min(capacity);
        (1 + (u128::from(clamped) * 14) / u128::from(capacity)).min(15) as u8
    }
}

/// Complete domain state for an Entangled Block entity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindingState {
    pub bound: bool,
    pub valid: bool,
    pub target_dimension: Option<String>,
    pub target_pos: Option<[i32; 3]>,
    pub cached_block_id: Option<String>,
    pub redstone: RedstoneCache,
}

impl Default for BindingState {
    fn default() -> Self {
        Self {
            bound: false,
            valid: true,
            target_dimension: None,
            target_pos: None,
            cached_block_id: None,
            redstone: RedstoneCache::default(),
        }
    }
}

impl BindingState {
    /// Whether this block entity is bound and its target is currently valid.
    pub fn is_bound_and_valid(&self) -> bool {
        self.bound
            && self.valid
            && self.target_dimension.is_some()
            && self.target_pos.is_some()
    }

    /// Compute the block's visual state (`unbound` / `bound_valid` / `bound_invalid`).
    pub fn visual_state(&self) -> BlockVisualState {
        BlockVisualState::from_flags(self.bound, self.valid)
    }

    /// Bind to `(dimension, pos)`, resetting cached block data and redstone signals.
    pub fn bind(&mut self, dimension: String, pos: [i32; 3]) {
        self.bound = true;
        self.valid = true;
        self.target_dimension = Some(dimension);
        self.target_pos = Some(pos);
        self.cached_block_id = None;
        self.redstone = RedstoneCache::default();
    }

    /// Unbind and clear all cached target data.
    pub fn unbind(&mut self) {
        self.bound = false;
        self.valid = true;
        self.target_dimension = None;
        self.target_pos = None;
        self.cached_block_id = None;
        self.redstone = RedstoneCache::default();
    }

    /// Apply a live refresh from the target block. Returns `true` if anything changed.
    pub fn apply_refresh(
        &mut self,
        block_id: Option<String>,
        valid: bool,
        weak: [u8; 6],
        direct: [u8; 6],
        analog: i32,
    ) -> bool {
        let mut changed = false;
        if self.cached_block_id != block_id {
            self.cached_block_id = block_id;
            changed = true;
        }
        if self.valid != valid {
            self.valid = valid;
            changed = true;
        }
        if self.redstone.update(weak, direct, analog) {
            changed = true;
        }
        changed
    }

    /// Format a tooltip line if bound, matching upstream `entangled.entangled_block.info.bound`.
    pub fn format_bound_tooltip(&self) -> Option<String> {
        if !self.bound {
            return None;
        }
        let dim = self.target_dimension.as_deref()?;
        let [x, y, z] = self.target_pos?;
        let block = self.cached_block_id.as_deref().unwrap_or("unknown");
        Some(format!("Bound to {block} in {dim} at ({x}, {y}, {z})"))
    }

    /// Format a concise status line for `/entangled inspect <pos>`.
    pub fn inspect_line(&self, pos: [i32; 3]) -> String {
        if !self.bound {
            return format!("Entangled Block at ({}, {}, {}): unbound", pos[0], pos[1], pos[2]);
        }
        let dim = self.target_dimension.as_deref().unwrap_or("unknown");
        let [tx, ty, tz] = self.target_pos.unwrap_or([0, 0, 0]);
        let block = self.cached_block_id.as_deref().unwrap_or("unloaded");
        let status = if self.valid { "valid" } else { "invalid" };
        format!(
            "Entangled Block at ({}, {}, {}): bound ({status}) -> {block} in {dim} at ({tx}, {ty}, {tz}) [redstone={}, analog={}]",
            pos[0],
            pos[1],
            pos[2],
            self.redstone.max_weak(),
            self.redstone.analog_signal()
        )
    }
}

/// Pure recursion-depth guard helper matching upstream `callDepth < 10`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallDepthTracker {
    depth: u32,
}

impl CallDepthTracker {
    /// Enter one level of entangled forwarding. Returns `true` if allowed (`depth < MAX_CALL_DEPTH`).
    pub fn enter(&mut self) -> bool {
        if self.depth >= MAX_CALL_DEPTH {
            return false;
        }
        self.depth += 1;
        true
    }

    /// Exit one level of entangled forwarding.
    pub fn exit(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Current depth.
    pub fn depth(&self) -> u32 {
        self.depth
    }
}

/// Canonical MC 3D direction index names (`0..6`).
pub const DIRECTION_NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

/// Player feedback messages (clean-room strings matching upstream Entangled semantics).
pub mod messages {
    pub const BLOCK_UNBOUND: &str = "Block unbound!";
    pub const BLOCK_BOUND: &str = "Block bound!";
    pub const BLOCK_NO_SELECTION: &str = "No block selected!";
    pub const BINDER_SELECT: &str = "Block selected!";
    pub const BINDER_CLEAR: &str = "Connection cleared!";
    pub const BINDER_INFO: &str = "Can bind entangled blocks to other blocks";
}
