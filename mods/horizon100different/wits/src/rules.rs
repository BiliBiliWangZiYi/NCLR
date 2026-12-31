//! Pure domain rules for Wits (zero Horizon types; unit-tested in tests/logic).

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "wits";

/// Root literal for the player/self structure-inspection command.
pub const CMD_WITS: &str = "wits";

/// Root literal for the operator dimension+location structure-inspection command.
pub const CMD_WITSOP: &str = "witsop";

/// Usage string for `/wits`.
pub const USAGE_WITS: &str = "wits";

/// Usage string for `/witsop <dimension> <location>`.
pub const USAGE_WITSOP: &str = "witsop <dimension:dimension> <location:vec3>";

/// Required operator permission level for `/witsop` (matches vanilla `hasPermission(2)`).
pub const WITSOP_PERMISSION_LEVEL: u8 = 2;

/// Argument name for the dimension argument in `/witsop`.
pub const ARG_DIMENSION: &str = "dimension";

/// Argument name for the location argument in `/witsop`.
pub const ARG_LOCATION: &str = "location";

/// Exact message sent when `/wits` finds no structures at the caller's location.
pub const MSG_NO_STRUCTURES_SELF: &str = "There's no structures at your location.";

/// Exact message sent when `/witsop` finds no structures at the target location.
pub const MSG_NO_STRUCTURES_AT: &str = "There's no structures at the location.";

/// Exact header when `/wits` finds one or more structures.
pub const MSG_HEADER_SELF: &str = "Structure(s) at your location:";

/// Exact header prefix when `/witsop` finds one or more structures.
pub const MSG_HEADER_AT_PREFIX: &str = "Structure(s) at ";

/// Exact header suffix when `/witsop` finds one or more structures.
pub const MSG_HEADER_AT_SUFFIX: &str = ":";

/// Separator placed before each structure id (matches `§r\n - §6` structure without legacy codes).
pub const MSG_ENTRY_PREFIX: &str = "\n - ";

/// Translation key used by vanilla `WITSCommand` for coordinates in `/witsop`.
pub const COORDS_TRANSLATION_KEY: &str = "chat.coordinates";

/// Fallback format for `chat.coordinates`.
pub const COORDS_FALLBACK: &str = "%s, %s, %s";

/// Translation key used by vanilla `ComponentUtils.copyOnClickText` hover tooltip.
pub const COPY_CLICK_TRANSLATION_KEY: &str = "chat.copy.click";

/// Fallback text for `chat.copy.click`.
pub const COPY_CLICK_FALLBACK: &str = "Click to Copy to Clipboard";

/// Minecraft color name matching `§6` in vanilla `WITSCommand`.
pub const ENTRY_COLOR: &str = "gold";

/// Honest error message when `/wits` cannot resolve structures at the caller's location.
pub const MSG_UNAVAILABLE_SELF: &str =
    "Unable to inspect structures at your location (chunk not loaded or no generated terrain).";

/// Honest error message when `/witsop` cannot resolve structures at the target location.
pub const MSG_UNAVAILABLE_AT: &str =
    "Unable to inspect structures at the location (chunk not loaded or no generated terrain).";

/// Error message when `/witsop` receives non-finite or out-of-range coordinates.
pub const MSG_INVALID_COORDS: &str = "Invalid location coordinates.";

/// Error message when the target dimension level is not loaded.
pub const MSG_LEVEL_UNAVAILABLE: &str = "The target dimension is not loaded.";

/// Error message when `/witsop` is invoked without operator permission level 2+.
pub const MSG_NO_PERMISSION: &str = "You do not have permission to use this command.";

/// Which Wits command a literal path invokes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandKind {
    /// `/wits`
    Wits,
    /// `/witsop <dimension> <location>`
    WitsOp,
    /// Any unrelated command.
    Other,
}

/// Pure representation of a structure query hit at a block position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructureEntry {
    /// Registry id of the structure (e.g. `minecraft:village_plains`).
    pub id: String,
    /// True when the structure start's bounding box contains the queried block position.
    pub in_box: bool,
    /// True when one of the placed pieces contains the queried block position.
    pub in_piece: bool,
}

/// Result of inspecting structures at a block position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WitsReport {
    /// Query succeeded and no structure start bounding box contains `pos`.
    Empty { caller_position: bool },
    /// Query succeeded and one or more structure start bounding boxes contain `pos`.
    Found {
        caller_position: bool,
        pos: [i32; 3],
        structures: Vec<String>,
    },
    /// Chunk is not loaded or the level cannot resolve structure references.
    Unavailable {
        caller_position: bool,
        pos: [i32; 3],
    },
}

impl WitsReport {
    /// Whether this report represents an error/unavailable query rather than a normal result.
    pub fn is_failure(&self) -> bool {
        matches!(self, Self::Unavailable { .. })
    }

    /// Plain-text rendering matching vanilla `WITSCommand` output.
    pub fn format_plain(&self) -> String {
        match self {
            Self::Empty {
                caller_position: true,
            } => MSG_NO_STRUCTURES_SELF.to_owned(),
            Self::Empty {
                caller_position: false,
            } => MSG_NO_STRUCTURES_AT.to_owned(),
            Self::Unavailable {
                caller_position: true,
                ..
            } => MSG_UNAVAILABLE_SELF.to_owned(),
            Self::Unavailable {
                caller_position: false,
                ..
            } => MSG_UNAVAILABLE_AT.to_owned(),
            Self::Found {
                caller_position,
                pos,
                structures,
            } => {
                let mut out = if *caller_position {
                    MSG_HEADER_SELF.to_owned()
                } else {
                    format!(
                        "{MSG_HEADER_AT_PREFIX}{}, {}, {}{MSG_HEADER_AT_SUFFIX}",
                        pos[0], pos[1], pos[2]
                    )
                };
                for id in structures {
                    out.push_str(MSG_ENTRY_PREFIX);
                    out.push_str(id);
                }
                out
            }
        }
    }
}

/// Validate a Horizon-style namespaced or bare lowercase identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Classify a command invocation's literal path.
pub fn classify_command<S: AsRef<str>>(literals: &[S]) -> CommandKind {
    match literals {
        [root] if root.as_ref() == CMD_WITS => CommandKind::Wits,
        [root] if root.as_ref() == CMD_WITSOP => CommandKind::WitsOp,
        _ => CommandKind::Other,
    }
}

/// Convert a floating-point world coordinate to a block coordinate via floor (`BlockPos.containing`).
/// Returns `None` if any component is non-finite or outside `i32` range.
pub fn block_pos_from_vec3(pos: [f64; 3]) -> Option<[i32; 3]> {
    let mut out = [0i32; 3];
    for i in 0..3 {
        let v = pos[i];
        if !v.is_finite() {
            return None;
        }
        let floored = v.floor();
        if floored < f64::from(i32::MIN) || floored > f64::from(i32::MAX) {
            return None;
        }
        out[i] = floored as i32;
    }
    Some(out)
}

/// Convert a block position to its chunk coordinates (`new ChunkPos(BlockPos)`).
pub fn chunk_pos_from_block_pos(pos: [i32; 3]) -> [i32; 2] {
    [pos[0] >> 4, pos[2] >> 4]
}

/// Keep only structures whose start bounding box holds the queried block position.
/// Matches `WITSCommand`: `ss.getBoundingBox().isInside(centerPos)`.
pub fn filter_structures_in_box(entries: &[StructureEntry]) -> Vec<String> {
    entries
        .iter()
        .filter(|entry| entry.in_box)
        .map(|entry| entry.id.clone())
        .collect()
}

/// Build a `WitsReport` from queried structure entries.
pub fn build_report(entries: &[StructureEntry], pos: [i32; 3], caller_position: bool) -> WitsReport {
    let structures = filter_structures_in_box(entries);
    if structures.is_empty() {
        WitsReport::Empty { caller_position }
    } else {
        WitsReport::Found {
            caller_position,
            pos,
            structures,
        }
    }
}

/// Whether command success feedback should broadcast to ops/console (`!source.isPlayer()`).
pub fn should_broadcast(caller_is_player: bool) -> bool {
    !caller_is_player
}

/// Whether a permission level satisfies `/witsop`'s `hasPermission(2)` requirement.
pub fn has_witsop_permission(level: u8) -> bool {
    level >= WITSOP_PERMISSION_LEVEL
}

/// Resolve the block position queried by `/wits` matching vanilla `WITSCommand`:
/// - Player executor (`source.isPlayer()`): uses player's `blockPosition()`, falling back to floored `command.position`.
/// - Non-player executor (console, command block, function, or `execute as <non-player>`): always `[0, 0, 0]`.
pub fn resolve_wits_pos(
    player_block_pos: Option<[i32; 3]>,
    fallback_pos: [f64; 3],
    executor_is_player: bool,
) -> Option<[i32; 3]> {
    if executor_is_player {
        player_block_pos.or_else(|| block_pos_from_vec3(fallback_pos))
    } else {
        Some([0, 0, 0])
    }
}
