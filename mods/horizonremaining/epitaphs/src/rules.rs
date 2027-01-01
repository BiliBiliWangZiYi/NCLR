//! Pure domain rules for Epitaphs (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Mirrors ATM10 Aeronautics Epitaphs 2.2.0 (`dev.satherov.epitaphs`):
//! - Server config defaults (`EPConfig$Server`)
//! - Exact `MathUtils.split` and `SoulboundHandler.extractExperience` quartering
//! - Soulbound / Experience Soulbound enchantment ID checks & inventory partition
//! - Grave access control (owner / op permission >= 2 / denied)
//! - Safe grave spot selection matching `GraveBlock.findSafeSpot`
//! - Backup types, naming, pruning, and lossless text backup codec
//! - Location history & tracked-location distance calculations
//! - Exact `en_us.json` message formatting

use std::cmp::Ordering;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "epitaphs";
/// Registry ID for the grave block and its block item.
pub const GRAVE_BLOCK_ID: &str = "epitaphs:grave";
/// Registry ID for the grave block entity type.
pub const GRAVE_BLOCK_ENTITY_ID: &str = "epitaphs:grave";
/// Enchantment ID that keeps an item across death.
pub const SOULBOUND_ENCHANTMENT: &str = "epitaphs:soulbound";
/// Enchantment ID on armor that preserves 25% of total XP per piece (up to 4 pieces).
pub const EXPERIENCE_SOULBOUND_ENCHANTMENT: &str = "epitaphs:experience_soulbound";
/// Op permission level required to bypass grave ownership and run admin commands.
pub const OP_PERMISSION_LEVEL: u8 = 2;
/// Persistent-data key guarding against double `living_death` firing for one death.
pub const KEY_PLAYER_IS_DEAD: &str = "epitaphs:player_is_dead";
/// Persistent-data key storing serialized death location history.
pub const KEY_LOCATIONS: &str = "epitaphs:locations";
/// Persistent-data key storing active tracked highlight location.
pub const KEY_TRACKED: &str = "epitaphs:tracked_location";
/// Magic header identifying our plain-text lossless Epitaphs backup format.
const BACKUP_MAGIC: &str = "EPITAPHS_BACKUP_V1";

/// Validate a resource/mod identifier segment.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Server configuration mirroring `EPConfig$Server`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerConfig {
    /// Minutes between automatic backups of all online players (`0` disables).
    pub backup_interval_minutes: u32,
    /// Maximum number of live `SAVE` backups retained per player (min 1).
    pub max_backups: usize,
    /// Maximum number of claimed/broken (`old_`) death backups retained per player (min 1).
    pub max_old_deaths: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            backup_interval_minutes: 10,
            max_backups: 10,
            max_old_deaths: 5,
        }
    }
}

impl ServerConfig {
    /// Clamp configured limits to Epitaphs' valid `@Range` bounds.
    pub fn normalized(self) -> Self {
        Self {
            backup_interval_minutes: self.backup_interval_minutes,
            max_backups: self.max_backups.max(1),
            max_old_deaths: self.max_old_deaths.max(1),
        }
    }
}

/// Exact port of `dev.satherov.epitaphs.util.MathUtils.split(total, parts)`.
///
/// Splits `total` into `parts` integer buckets differing by at most 1, with the
/// remainder distributed across the earliest buckets.
pub fn split_evenly(total: i32, parts: usize) -> Vec<i32> {
    if parts == 0 {
        return Vec::new();
    }
    let parts_i32 = i32::try_from(parts).unwrap_or(i32::MAX);
    let base = total / parts_i32;
    let rem = total % parts_i32;
    let mut out = vec![base; parts];
    if rem > 0 {
        let count = usize::try_from(rem).unwrap_or(0).min(parts);
        for slot in &mut out[..count] {
            *slot += 1;
        }
    }
    out
}

/// Exact port of `SoulboundHandler.extractExperience`: splits `total_xp` into
/// 4 buckets and sums the first `min(xp_bound_armor_pieces, 4)` buckets.
pub fn soulbound_xp_to_save(total_xp: i32, xp_bound_armor_pieces: usize) -> i32 {
    if total_xp <= 0 || xp_bound_armor_pieces == 0 {
        return 0;
    }
    let quarters = split_evenly(total_xp, 4);
    let take = xp_bound_armor_pieces.min(4);
    quarters[..take].iter().sum()
}

/// Returns true if an enchantment ID grants Experience Soulbound.
pub fn is_xp_soulbound_enchant(id: &str) -> bool {
    id == EXPERIENCE_SOULBOUND_ENCHANTMENT
}

/// Returns true if an enchantment ID keeps the item on death (Soulbound OR Experience Soulbound).
pub fn is_soulbound_enchant(id: &str) -> bool {
    id == SOULBOUND_ENCHANTMENT || id == EXPERIENCE_SOULBOUND_ENCHANTMENT
}

/// True if a raw player inventory slot index is an armor slot (36..=39).
pub fn is_armor_slot(slot: u32) -> bool {
    (36..=39).contains(&slot)
}

/// Partition `(slot, item)` entries into `(soulbound_kept, grave_items)`.
pub fn partition_inventory<T>(
    slots: Vec<(u32, T)>,
    mut is_soulbound: impl FnMut(&T) -> bool,
) -> (Vec<(u32, T)>, Vec<(u32, T)>) {
    let mut kept = Vec::new();
    let mut grave = Vec::new();
    for entry in slots {
        if is_soulbound(&entry.1) {
            kept.push(entry);
        } else {
            grave.push(entry);
        }
    }
    (kept, grave)
}

/// Count how many armor-slot items carry `epitaphs:experience_soulbound`.
pub fn count_xp_bound_armor<T>(
    slots: &[(u32, T)],
    mut is_xp_bound: impl FnMut(&T) -> bool,
) -> usize {
    slots
        .iter()
        .filter(|(slot, item)| is_armor_slot(*slot) && is_xp_bound(item))
        .count()
}

/// Access decision when a player right-clicks a grave block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessDecision {
    /// Acting player owns the grave.
    Owner,
    /// Acting player is an operator (`permission_level >= 2`) bypassing ownership.
    OpBypass,
    /// Denied; message names the grave owner.
    Denied { owner_name: String },
}

/// Determine whether `actor_uuid` with `permission_level` may claim a grave owned by `owner_uuid`.
pub fn evaluate_grave_access(
    actor_uuid: u128,
    permission_level: u8,
    owner_uuid: u128,
    owner_name: &str,
) -> AccessDecision {
    if actor_uuid == owner_uuid {
        AccessDecision::Owner
    } else if permission_level >= OP_PERMISSION_LEVEL {
        AccessDecision::OpBypass
    } else {
        AccessDecision::Denied {
            owner_name: owner_name.to_owned(),
        }
    }
}

/// Candidate position checked during `find_safe_spot`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpotCandidate {
    /// Block position.
    pub pos: [i32; 3],
    /// Whether the block at `pos` is air or replaceable.
    pub replaceable: bool,
    /// Whether the block directly below `pos` is non-air and non-replaceable (solid support).
    pub below_supported: bool,
    /// Whether both `pos` and `pos.below()` are inside world build bounds.
    pub in_bounds: bool,
}

/// Clamp `y` into `[min_y + 1, max_y - 1]` (or `min_y` if range is degenerate).
pub fn clamp_grave_y(y: i32, min_y: i32, max_y: i32) -> i32 {
    let lo = min_y + 1;
    let hi = max_y - 1;
    if lo > hi { min_y } else { y.clamp(lo, hi) }
}

/// Remove any positions matching `is_grave` from an explosion's affected block list.
pub fn filter_non_grave_positions(
    blocks: &mut Vec<[i32; 3]>,
    mut is_grave: impl FnMut([i32; 3]) -> bool,
) {
    blocks.retain(|&pos| !is_grave(pos));
}

/// Squared Euclidean distance between two block positions.
pub fn dist_sq(a: [i32; 3], b: [i32; 3]) -> i64 {
    let dx = i64::from(a[0]) - i64::from(b[0]);
    let dy = i64::from(a[1]) - i64::from(b[1]);
    let dz = i64::from(a[2]) - i64::from(b[2]);
    dx * dx + dy * dy + dz * dz
}

/// Euclidean distance between two block positions.
pub fn distance_blocks(a: [i32; 3], b: [i32; 3]) -> f64 {
    (dist_sq(a, b) as f64).sqrt()
}

/// Pure port of `GraveBlock.findSafeSpot`:
/// 1. Prefer the closest in-bounds replaceable spot whose block below is supported.
/// 2. Fall back to the closest in-bounds replaceable spot.
/// 3. Fall back to the Y-clamped origin.
pub fn choose_safe_spot(origin: [i32; 3], min_y: i32, max_y: i32, candidates: &[SpotCandidate]) -> [i32; 3] {
    let clamped = [origin[0], clamp_grave_y(origin[1], min_y, max_y), origin[2]];

    let cmp = |a: &&SpotCandidate, b: &&SpotCandidate| -> Ordering {
        dist_sq(a.pos, clamped)
            .cmp(&dist_sq(b.pos, clamped))
            .then_with(|| a.pos.cmp(&b.pos))
    };

    if let Some(best) = candidates
        .iter()
        .filter(|c| c.in_bounds && c.replaceable && c.below_supported)
        .min_by(cmp)
    {
        return best.pos;
    }
    if let Some(best) = candidates
        .iter()
        .filter(|c| c.in_bounds && c.replaceable)
        .min_by(cmp)
    {
        return best.pos;
    }
    clamped
}

/// True when the scheduled backup interval has elapsed (`interval_minutes == 0` disables backups).
pub fn should_run_backup(last_backup_ms: i64, now_ms: i64, interval_minutes: u32) -> bool {
    if interval_minutes == 0 {
        return false;
    }
    if last_backup_ms <= 0 {
        return true;
    }
    let interval_ms = i64::from(interval_minutes) * 60_000;
    now_ms.saturating_sub(last_backup_ms) >= interval_ms
}

/// Backup classification matching `dev.satherov.epitaphs.common.data.BackupType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupType {
    /// Active death grave backup (`death_<ts>.epb`).
    Death,
    /// Periodic or `/epitaphs save` snapshot (`save_<ts>.epb`).
    Save,
    /// Invalidated (claimed or broken) death backup (`old_<ts>.epb`).
    OldDeath,
    /// Query wildcard matching any backup type.
    Any,
}

impl BackupType {
    /// File name prefix used for this backup type.
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Death => "death_",
            Self::Save => "save_",
            Self::OldDeath => "old_",
            Self::Any => "",
        }
    }

    /// Format a backup file name for `timestamp_ms`.
    pub fn filename(self, timestamp_ms: i64) -> String {
        format!("{}{}.epb", self.prefix(), timestamp_ms)
    }

    /// Parse `(BackupType, timestamp_ms)` from a backup file name.
    pub fn parse_filename(name: &str) -> Option<(Self, i64)> {
        let stem = name.strip_suffix(".epb")?;
        if let Some(ts) = stem.strip_prefix("death_") {
            return Some((Self::Death, ts.parse::<i64>().ok()?));
        }
        if let Some(ts) = stem.strip_prefix("save_") {
            return Some((Self::Save, ts.parse::<i64>().ok()?));
        }
        if let Some(ts) = stem.strip_prefix("old_") {
            return Some((Self::OldDeath, ts.parse::<i64>().ok()?));
        }
        None
    }

    /// Whether this backup entry matches a filter type.
    pub fn matches(self, filter: Self) -> bool {
        filter == Self::Any || self == filter
    }
}

/// Select backup filenames to delete so at most `limit` newest entries of `kind` remain.
pub fn select_backups_to_prune(entries: &[(BackupType, i64, String)], kind: BackupType, limit: usize) -> Vec<String> {
    let mut matching: Vec<(i64, &str)> = entries
        .iter()
        .filter(|(t, _, _)| *t == kind)
        .map(|(_, ts, name)| (*ts, name.as_str()))
        .collect();
    // Sort newest first.
    matching.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(a.1)));
    if matching.len() <= limit {
        return Vec::new();
    }
    matching[limit..].iter().map(|(_, name)| (*name).to_owned()).collect()
}

/// Grave ownership metadata stored on the grave block entity NBT (`uuid`, `name`, `timestamp`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraveData {
    /// Owner player UUID (dashed lowercase canonical form).
    pub owner_uuid: u128,
    /// Owner display name at death time.
    pub owner_name: String,
    /// Death timestamp in epoch milliseconds.
    pub timestamp_ms: i64,
}

/// Recorded death location stored in `LocationData`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocationEntry {
    /// Death timestamp in epoch milliseconds.
    pub timestamp_ms: i64,
    /// Dimension registry ID (e.g. `minecraft:overworld`).
    pub dimension: String,
    /// Grave block coordinates.
    pub pos: [i32; 3],
}

/// Player's active grave locations, mirroring `LocationData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocationData {
    entries: Vec<LocationEntry>,
}

impl LocationData {
    /// Record a new grave location.
    pub fn add(&mut self, entry: LocationEntry) {
        self.entries.retain(|e| e.timestamp_ms != entry.timestamp_ms);
        self.entries.push(entry);
        self.entries.sort_by(|a, b| b.timestamp_ms.cmp(&a.timestamp_ms));
    }

    /// Remove the location matching `timestamp_ms`. Returns true if removed.
    pub fn remove(&mut self, timestamp_ms: i64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.timestamp_ms != timestamp_ms);
        self.entries.len() != before
    }

    /// Most recent recorded grave location.
    pub fn latest(&self) -> Option<&LocationEntry> {
        self.entries.first()
    }

    /// Look up a recorded location by exact timestamp.
    pub fn get(&self, timestamp_ms: i64) -> Option<&LocationEntry> {
        self.entries.iter().find(|e| e.timestamp_ms == timestamp_ms)
    }

    /// All recorded locations sorted newest first.
    pub fn all(&self) -> &[LocationEntry] {
        &self.entries
    }

    /// Whether there are no recorded grave locations.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Encode to compact line-safe string for player `persistent_data`.
    pub fn encode(&self) -> String {
        self.entries
            .iter()
            .map(|e| {
                format!(
                    "{}|{}|{}|{}|{}",
                    e.timestamp_ms,
                    escape_field(&e.dimension),
                    e.pos[0],
                    e.pos[1],
                    e.pos[2]
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Decode from string written by [`Self::encode`].
    pub fn decode(raw: &str) -> Self {
        let mut out = Self::default();
        for line in raw.lines() {
            let parts: Vec<&str> = line.split('|').collect();
            if parts.len() != 5 {
                continue;
            }
            let (Ok(ts), Ok(x), Ok(y), Ok(z)) = (
                parts[0].parse::<i64>(),
                parts[2].parse::<i32>(),
                parts[3].parse::<i32>(),
                parts[4].parse::<i32>(),
            ) else {
                continue;
            };
            out.add(LocationEntry {
                timestamp_ms: ts,
                dimension: unescape_field(parts[1]),
                pos: [x, y, z],
            });
        }
        out
    }
}

/// Active highlighted grave target, mirroring `TrackedLocation`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackedLocation {
    /// Target dimension ID.
    pub dimension: String,
    /// Target block coordinates.
    pub pos: [i32; 3],
}

impl TrackedLocation {
    /// Encode to string for player `persistent_data`.
    pub fn encode(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            escape_field(&self.dimension),
            self.pos[0],
            self.pos[1],
            self.pos[2]
        )
    }

    /// Decode from string written by [`Self::encode`].
    pub fn decode(raw: &str) -> Option<Self> {
        let parts: Vec<&str> = raw.trim().split('|').collect();
        if parts.len() != 4 {
            return None;
        }
        Some(Self {
            dimension: unescape_field(parts[0]),
            pos: [
                parts[1].parse().ok()?,
                parts[2].parse().ok()?,
                parts[3].parse().ok()?,
            ],
        })
    }

    /// True when the tracked location matches `(dimension, pos)`.
    pub fn matches(&self, dimension: &str, pos: [i32; 3]) -> bool {
        self.dimension == dimension && self.pos == pos
    }
}

/// Serialized item entry stored inside a backup file (hex-encoded lossless NBT bytes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedItem {
    /// Inventory slot index.
    pub slot: u32,
    /// Network NBT bytes of the `ItemStack`, encoded as lowercase hex.
    pub nbt_hex: String,
}

/// Complete player snapshot written to `death_<ts>.epb` / `save_<ts>.epb` / `old_<ts>.epb`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupRecord {
    /// Owner UUID.
    pub owner_uuid: u128,
    /// Owner display name at snapshot time.
    pub owner_name: String,
    /// Snapshot timestamp in epoch milliseconds.
    pub timestamp_ms: i64,
    /// Backup type.
    pub kind: BackupType,
    /// Dimension where the snapshot was taken.
    pub dimension: String,
    /// Block position where the snapshot was taken.
    pub pos: [i32; 3],
    /// Saved total experience points (excluding XP retained by `experience_soulbound`).
    pub total_xp: i32,
    /// Saved inventory entries.
    pub items: Vec<SavedItem>,
}

impl BackupRecord {
    /// True if there are neither items nor experience points stored.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.total_xp <= 0
    }

    /// Serialize to a deterministic, human-readable, line-oriented format.
    pub fn encode(&self) -> String {
        let mut lines = Vec::with_capacity(self.items.len() + 8);
        lines.push(BACKUP_MAGIC.to_owned());
        lines.push(format!("uuid={}", format_uuid_dashed(self.owner_uuid)));
        lines.push(format!("name={}", escape_field(&self.owner_name)));
        lines.push(format!("timestamp={}", self.timestamp_ms));
        lines.push(format!("kind={}", self.kind.prefix().trim_end_matches('_')));
        lines.push(format!("dimension={}", escape_field(&self.dimension)));
        lines.push(format!("pos={},{},{}", self.pos[0], self.pos[1], self.pos[2]));
        lines.push(format!("xp={}", self.total_xp));
        for item in &self.items {
            lines.push(format!("item={}@{}", item.slot, item.nbt_hex));
        }
        lines.join("\n") + "\n"
    }

    /// Parse a backup written by [`Self::encode`].
    pub fn decode(raw: &str) -> Option<Self> {
        let mut lines = raw.lines();
        if lines.next()?.trim() != BACKUP_MAGIC {
            return None;
        }
        let mut owner_uuid: Option<u128> = None;
        let mut owner_name = String::from("Unknown");
        let mut timestamp_ms: Option<i64> = None;
        let mut kind = BackupType::Death;
        let mut dimension = String::from("minecraft:overworld");
        let mut pos = [0i32; 3];
        let mut total_xp = 0i32;
        let mut items = Vec::new();

        for line in lines {
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("uuid=") {
                owner_uuid = parse_uuid_str(rest);
            } else if let Some(rest) = line.strip_prefix("name=") {
                owner_name = unescape_field(rest);
            } else if let Some(rest) = line.strip_prefix("timestamp=") {
                timestamp_ms = rest.parse().ok();
            } else if let Some(rest) = line.strip_prefix("kind=") {
                kind = match rest {
                    "death" => BackupType::Death,
                    "save" => BackupType::Save,
                    "old" => BackupType::OldDeath,
                    _ => return None,
                };
            } else if let Some(rest) = line.strip_prefix("dimension=") {
                dimension = unescape_field(rest);
            } else if let Some(rest) = line.strip_prefix("pos=") {
                let coords: Vec<&str> = rest.split(',').collect();
                if coords.len() != 3 {
                    return None;
                }
                pos = [
                    coords[0].parse().ok()?,
                    coords[1].parse().ok()?,
                    coords[2].parse().ok()?,
                ];
            } else if let Some(rest) = line.strip_prefix("xp=") {
                total_xp = rest.parse().ok()?;
            } else if let Some(rest) = line.strip_prefix("item=") {
                let (slot_s, hex) = rest.split_once('@')?;
                let slot = slot_s.parse::<u32>().ok()?;
                if !hex.bytes().all(|b| b.is_ascii_hexdigit()) || hex.len() % 2 != 0 {
                    return None;
                }
                items.push(SavedItem {
                    slot,
                    nbt_hex: hex.to_owned(),
                });
            }
        }

        Some(Self {
            owner_uuid: owner_uuid?,
            owner_name,
            timestamp_ms: timestamp_ms?,
            kind,
            dimension,
            pos,
            total_xp,
            items,
        })
    }
}

/// Encode bytes as lowercase hexadecimal.
pub fn bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Decode a hexadecimal string into raw bytes.
pub fn hex_to_bytes(hex: &str) -> Option<Vec<u8>> {
    if hex.len() % 2 != 0 {
        return None;
    }
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = from_hex_nibble(pair[0])?;
        let lo = from_hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn from_hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn escape_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '|' => out.push_str("\\p"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('p') => out.push('|'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Format a `u128` UUID in canonical dashed lowercase form (`8-4-4-4-12`).
pub fn format_uuid_dashed(uuid: u128) -> String {
    let h = format!("{uuid:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// Parse a dashed or undashed UUID string into `u128`.
pub fn parse_uuid_str(raw: &str) -> Option<u128> {
    let compact: String = raw.trim().chars().filter(|&c| c != '-').collect();
    if compact.len() != 32 || !compact.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(&compact, 16).ok()
}

/// Format coordinates `[x, y, z]` matching Minecraft's `chat.coordinates`.
pub fn format_coords(pos: [i32; 3]) -> String {
    format!("[{}, {}, {}]", pos[0], pos[1], pos[2])
}

/// Suggest-command string for teleporting to a grave location (matching upstream `lambda$onLivingDeath$0`).
pub fn teleport_command(dimension: &str, pos: [i32; 3]) -> String {
    format!(
        "/execute in {dimension} run tp @s {} {} {}",
        pos[0], pos[1], pos[2]
    )
}

/// Suggest-command string for highlighting the latest grave.
pub fn highlight_latest_command() -> &'static str {
    "/epitaphs highlight latest"
}

/// Suggest-command string for recovering a backup from `/epitaphs files`.
pub fn recover_command(is_uuid: bool, target: &str, timestamp_ms: i64) -> String {
    let kind = if is_uuid { "uuid" } else { "player" };
    format!("/epitaphs recover {kind} {target} {timestamp_ms}")
}

/// `message.epitaphs.autofill_command`
pub fn msg_autofill_command() -> &'static str {
    "Autofill command"
}

/// `message.epitaphs.copy_to_clipboard`
pub fn msg_copy_to_clipboard() -> &'static str {
    "Copy to clipboard"
}

/// `message.epitaphs.grave_created`
pub fn msg_grave_created(pos: [i32; 3]) -> String {
    format!("Created a grave with your items at {}", format_coords(pos))
}

/// `message.epitaphs.highlight_info`
pub fn msg_highlight_info() -> String {
    "Use [/epitaphs highlight latest] to find your way back to your grave".to_owned()
}

/// `message.epitaphs.grave_no_access`
pub fn msg_grave_no_access(owner_name: &str) -> String {
    format!("This grave belongs to {owner_name}. You cannot access it")
}

/// `message.epitaphs.grave_op_bypass`
pub fn msg_grave_op_bypass() -> String {
    "You have sufficient permission to bypass this grave's access".to_owned()
}

/// `message.epitaphs.restore_failed`
pub fn msg_restore_failed() -> String {
    "Something went wrong trying to restore your items".to_owned()
}

/// `message.epitaphs.distance_to_grave`
pub fn msg_distance_to_grave(distance: f64) -> String {
    format!("Distance to grave: {distance:.1}")
}

/// `command.epitaphs.uuid.result`
pub fn msg_uuid_result(player_name: &str, uuid: u128) -> String {
    format!(
        "Player {player_name} has the following uuid {}",
        format_uuid_dashed(uuid)
    )
}

/// `command.epitaphs.list.empty`
pub fn msg_list_empty(target: &str) -> String {
    format!("No position data available for {target}")
}

/// `command.epitaphs.list.latest`
pub fn msg_list_latest(pos: [i32; 3], dimension: &str) -> String {
    format!("Your latest death was at {} in {dimension}", format_coords(pos))
}

/// `command.epitaphs.list.success`
pub fn msg_list_success(target: &str) -> String {
    format!("Player {target} has the following grave locations:")
}

/// `command.epitaphs.highlight.clear`
pub fn msg_highlight_clear() -> String {
    "Cleared last tracked location".to_owned()
}

/// `command.epitaphs.highlight.invalid`
pub fn msg_highlight_invalid(timestamp: &str) -> String {
    format!("Invalid death timestamp '{timestamp}'")
}

/// `command.epitaphs.highlight.success`
pub fn msg_highlight_success(pos: [i32; 3], dimension: &str) -> String {
    format!("Set new highlight location to {} in {dimension}", format_coords(pos))
}

/// `command.epitaphs.files.empty`
pub fn msg_files_empty(target: &str) -> String {
    format!("No backups available for {target}")
}

/// `command.epitaphs.files.success`
pub fn msg_files_success(target: &str) -> String {
    format!("The following backups are available for {target}:")
}

/// `command.epitaphs.recover.success`
pub fn msg_recover_success(timestamp: &str, target: &str) -> String {
    format!("Successfully recovered {timestamp} to {target}")
}

/// `command.epitaphs.recover.failure`
pub fn msg_recover_failure(timestamp: &str, target: &str) -> String {
    format!("Failed to recover {timestamp} to {target}")
}

/// `command.epitaphs.reset.success`
pub fn msg_reset_success(timestamp: &str, target: &str) -> String {
    format!("Successfully reset {timestamp} to {target}")
}

/// `command.epitaphs.reset.failure`
pub fn msg_reset_failure(timestamp: &str, target: &str) -> String {
    format!("Failed to reset {timestamp} to {target}")
}

/// `command.epitaphs.save.success.single`
pub fn msg_save_success_single(target: &str, timestamp: i64) -> String {
    format!("Successfully saved player {target} at {timestamp}")
}

/// `command.epitaphs.save.failure.single`
pub fn msg_save_failure_single(target: &str, timestamp: i64) -> String {
    format!("Failed to save player {target} at {timestamp}")
}

/// `command.epitaphs.save.success.full`
pub fn msg_save_success_full(timestamp: i64) -> String {
    format!("Successfully saved all players at {timestamp}")
}

/// `command.epitaphs.save.failure.full`
pub fn msg_save_failure_full(timestamp: i64) -> String {
    format!("Failed to save any player at {timestamp}")
}

/// `command.epitaphs.save.failure.partial`
pub fn msg_save_failure_partial(timestamp: i64) -> String {
    format!("Failed to save some players at {timestamp}")
}

/// Command permission refusal message.
pub fn msg_no_permission() -> String {
    "You do not have permission to run this command".to_owned()
}
