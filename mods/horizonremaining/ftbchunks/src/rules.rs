//! Pure domain rules for FTB Chunks (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Clean-room Rust implementation matching FTB Chunks 2101.1.22 server mechanics,
//! defaults, limits, protection policies, force-loading, waypoints, and persistence.

use std::collections::{BTreeMap, BTreeSet};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "ftbchunks";

/// Ticket controller name registered under the `ftbchunks` namespace.
pub const TICKET_CONTROLLER_NAME: &str = "force_loaded";

/// Maximum radius in blocks accepted by `/ftbchunks claim|unclaim|load|unload <radius>`.
pub const MAX_RADIUS_BLOCKS: i32 = 512;

/// Seconds in a real-world day, used for idle unclaim/unforce calculations.
pub const SECONDS_PER_DAY: u64 = 86_400;

/// Checks whether a string is a valid namespaced identifier segment or id.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// A chunk coordinate pair `(x, z)` in chunk units (`block >> 4`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

impl ChunkPos {
    /// Create a chunk position directly from chunk coordinates.
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    /// Convert a block position `[x, y, z]` to its containing chunk coordinate.
    pub const fn from_block_pos(pos: [i32; 3]) -> Self {
        Self {
            x: pos[0] >> 4,
            z: pos[2] >> 4,
        }
    }

    /// Convert an entity floating-point position `[x, y, z]` to its containing chunk coordinate.
    pub fn from_entity_pos(pos: [f64; 3]) -> Self {
        let bx = pos[0].floor() as i32;
        let bz = pos[2].floor() as i32;
        Self {
            x: bx >> 4,
            z: bz >> 4,
        }
    }

    /// Return the 32x32 chunk region coordinate `(rx, rz)` containing this chunk.
    pub const fn region_pos(self) -> (i32, i32) {
        (self.x >> 5, self.z >> 5)
    }

    /// Return the Euclidean distance in chunks to `other`.
    pub fn distance_to(self, other: Self) -> f64 {
        let dx = (self.x - other.x) as f64;
        let dz = (self.z - other.z) as f64;
        (dx * dx + dz * dz).sqrt()
    }
}

/// Compute all chunks within `radius_blocks` (clamped to `0..=MAX_RADIUS_BLOCKS`) of `center_block`.
///
/// Matches FTB Chunks' block-radius circle selection: radius `0` selects only the center chunk;
/// positive radii include every chunk whose nearest point or center falls within the block radius
/// (checked via center distance <= `radius_blocks + 8` or corner overlap, sorted by distance then coord).
pub fn chunks_in_radius(center_block: [i32; 3], radius_blocks: i32) -> Vec<ChunkPos> {
    let radius = radius_blocks.clamp(0, MAX_RADIUS_BLOCKS);
    let center = ChunkPos::from_block_pos(center_block);
    if radius == 0 {
        return vec![center];
    }
    let chunk_radius = (radius + 15) >> 4;
    let r2 = (radius as i64) * (radius as i64);
    let cx = center_block[0] as i64;
    let cz = center_block[2] as i64;
    let mut out = Vec::new();
    for dz in -chunk_radius..=chunk_radius {
        for dx in -chunk_radius..=chunk_radius {
            let chunk = ChunkPos::new(center.x + dx, center.z + dz);
            // Block bounds of this chunk.
            let min_x = (chunk.x as i64) << 4;
            let max_x = min_x + 15;
            let min_z = (chunk.z as i64) << 4;
            let max_z = min_z + 15;
            // Nearest point in the chunk to center_block.
            let nx = cx.clamp(min_x, max_x);
            let nz = cz.clamp(min_z, max_z);
            let ddx = nx - cx;
            let ddz = nz - cz;
            if ddx * ddx + ddz * ddz <= r2 {
                out.push(chunk);
            }
        }
    }
    out.sort_by(|a, b| {
        let da = (a.x - center.x) * (a.x - center.x) + (a.z - center.z) * (a.z - center.z);
        let db = (b.x - center.x) * (b.x - center.x) + (b.z - center.z) * (b.z - center.z);
        da.cmp(&db).then_with(|| a.cmp(b))
    });
    out
}

/// Dimension-qualified chunk coordinate.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DimChunkPos {
    pub dimension: String,
    pub x: i32,
    pub z: i32,
}

impl DimChunkPos {
    pub fn new(dimension: impl Into<String>, pos: ChunkPos) -> Self {
        Self {
            dimension: dimension.into(),
            x: pos.x,
            z: pos.z,
        }
    }

    pub fn from_block_pos(dimension: impl Into<String>, pos: [i32; 3]) -> Self {
        Self::new(dimension, ChunkPos::from_block_pos(pos))
    }

    pub const fn chunk_pos(&self) -> ChunkPos {
        ChunkPos::new(self.x, self.z)
    }
}

/// Global server ally override policy (`FTBChunksWorldConfig.ALLY_MODE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllyMode {
    Default,
    ForcedAll,
    ForcedNone,
}

/// Global server PvP policy (`FTBChunksWorldConfig.PVP_MODE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PvPMode {
    Always,
    Never,
    PerTeam,
}

/// Global server force-load policy (`FTBChunksWorldConfig.FORCE_LOAD_MODE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForceLoadMode {
    /// Only force-load while at least one team member is online.
    Default,
    /// Always keep force-loaded chunks active, even when all members are offline.
    Always,
    /// Disable chunk force-loading globally.
    Never,
}

/// How party claim / force-load limits are combined (`FTBChunksWorldConfig.PARTY_LIMIT_MODE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartyLimitMode {
    Largest,
    Owner,
    Sum,
    Average,
}

/// Team privacy level for claimed-chunk permissions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivacyMode {
    Public,
    Allies,
    Private,
}

impl PrivacyMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Allies => "allies",
            Self::Private => "private",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "public" => Some(Self::Public),
            "allies" => Some(Self::Allies),
            "private" => Some(Self::Private),
            _ => None,
        }
    }
}

/// Server-wide fake player policy (`FTBChunksWorldConfig.ALLOW_FAKE_PLAYERS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FakePlayerMode {
    Check,
    Allow,
    Deny,
}

/// Standard failure reasons matching `ClaimResult.StandardProblem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimProblem {
    NotOwner,
    NotEnoughPower,
    AlreadyClaimed,
    DimensionForbidden,
    NotClaimed,
    AlreadyLoaded,
    NotLoaded,
}

impl ClaimProblem {
    pub fn message(self) -> &'static str {
        match self {
            Self::NotOwner => "You do not own this chunk.",
            Self::NotEnoughPower => "You have reached your chunk limit.",
            Self::AlreadyClaimed => "This chunk is already claimed.",
            Self::DimensionForbidden => "Claiming is forbidden in this dimension.",
            Self::NotClaimed => "This chunk is not claimed.",
            Self::AlreadyLoaded => "This chunk is already force-loaded.",
            Self::NotLoaded => "This chunk is not force-loaded.",
        }
    }
}

/// Kind of protected action in a claimed chunk (`Protection`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtectionKind {
    EditBlock,
    InteractBlock,
    RightClickItem,
    EditFluid,
    InteractEntity,
    AttackNonlivingEntity,
    EditAndInteractBlock,
}

/// Decision returned by a protection check (`ProtectionPolicy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtectionPolicy {
    Check,
    Deny,
    Allow,
}

impl ProtectionPolicy {
    pub const fn should_prevent(self) -> bool {
        matches!(self, Self::Deny)
    }
}

/// Per-team claimed chunk protection & visibility settings (`FTBChunksProperties`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamProperties {
    pub allow_all_fake_players: bool,
    pub allow_fake_players_by_id: bool,
    pub block_edit_mode: PrivacyMode,
    pub block_interact_mode: PrivacyMode,
    pub block_edit_and_interact_mode: PrivacyMode,
    pub entity_interact_mode: PrivacyMode,
    pub nonliving_entity_attack_mode: PrivacyMode,
    pub allow_explosions: bool,
    pub allow_mob_griefing: bool,
    pub allow_pvp: bool,
    pub claim_visibility: PrivacyMode,
    pub location_mode: PrivacyMode,
}

impl Default for TeamProperties {
    fn default() -> Self {
        Self {
            allow_all_fake_players: false,
            allow_fake_players_by_id: true,
            block_edit_mode: PrivacyMode::Allies,
            block_interact_mode: PrivacyMode::Allies,
            block_edit_and_interact_mode: PrivacyMode::Allies,
            entity_interact_mode: PrivacyMode::Allies,
            nonliving_entity_attack_mode: PrivacyMode::Allies,
            allow_explosions: false,
            allow_mob_griefing: false,
            allow_pvp: true,
            claim_visibility: PrivacyMode::Public,
            location_mode: PrivacyMode::Allies,
        }
    }
}

/// World-level configuration matching `FTBChunksWorldConfig` defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldConfig {
    pub disable_protection: bool,
    pub ally_mode: AllyMode,
    pub pvp_mode: PvPMode,
    pub no_wilderness: bool,
    pub no_wilderness_dimensions: Vec<String>,
    pub force_disable_minimap: bool,
    pub long_range_tracker_interval: i32,
    pub protect_unknown_explosions: bool,
    pub piston_protection: bool,
    pub flowing_fluid_protection: bool,
    pub fire_spread_protection: bool,
    pub allow_fake_players: FakePlayerMode,
    pub max_claimed_chunks: i32,
    pub max_force_loaded_chunks: i32,
    pub hard_team_claim_limit: i32,
    pub hard_team_force_limit: i32,
    pub party_limit_mode: PartyLimitMode,
    pub force_load_mode: ForceLoadMode,
    pub max_idle_days_before_unclaim: f64,
    pub max_idle_days_before_unforce: f64,
    pub claim_dimension_blacklist: Vec<String>,
    pub claim_dimension_whitelist: Vec<String>,
    pub waypoint_sharing_server: bool,
    pub waypoint_sharing_party: bool,
    pub waypoint_sharing_players: bool,
    pub block_edit_whitelist: BTreeSet<String>,
    pub block_interact_whitelist: BTreeSet<String>,
    pub entity_interact_whitelist: BTreeSet<String>,
    pub entity_mob_griefing_blacklist: BTreeSet<String>,
    pub item_right_click_blacklist: BTreeSet<String>,
    pub item_right_click_whitelist: BTreeSet<String>,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self {
            disable_protection: false,
            ally_mode: AllyMode::Default,
            pvp_mode: PvPMode::Always,
            no_wilderness: false,
            no_wilderness_dimensions: Vec::new(),
            force_disable_minimap: false,
            long_range_tracker_interval: 20,
            protect_unknown_explosions: true,
            piston_protection: true,
            flowing_fluid_protection: false,
            fire_spread_protection: false,
            allow_fake_players: FakePlayerMode::Check,
            max_claimed_chunks: 500,
            max_force_loaded_chunks: 25,
            hard_team_claim_limit: 0,
            hard_team_force_limit: 0,
            party_limit_mode: PartyLimitMode::Largest,
            force_load_mode: ForceLoadMode::Default,
            max_idle_days_before_unclaim: 0.0,
            max_idle_days_before_unforce: 0.0,
            claim_dimension_blacklist: Vec::new(),
            claim_dimension_whitelist: Vec::new(),
            waypoint_sharing_server: true,
            waypoint_sharing_party: true,
            waypoint_sharing_players: true,
            block_edit_whitelist: BTreeSet::new(),
            block_interact_whitelist: ["minecraft:crafting_table", "minecraft:bell"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            entity_interact_whitelist: BTreeSet::new(),
            entity_mob_griefing_blacklist: ["minecraft:enderman"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            item_right_click_blacklist: [
                "minecraft:bucket",
                "minecraft:water_bucket",
                "minecraft:lava_bucket",
                "minecraft:lead",
                "minecraft:name_tag",
                "minecraft:splash_potion",
                "minecraft:lingering_potion",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            item_right_click_whitelist: [
                "minecraft:shield",
                "minecraft:firework_rocket",
                "minecraft:map",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        }
    }
}

/// Match a resource location against a wildcard pattern supporting `*`.
pub fn wildcard_matches(pattern: &str, value: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == value;
    }
    let mut rest = value;
    if !pattern.starts_with('*') {
        let first = parts[0];
        if !rest.starts_with(first) {
            return false;
        }
        rest = &rest[first.len()..];
    }
    let last_idx = parts.len() - 1;
    let end_exact = !pattern.ends_with('*');
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() || (i == 0 && !pattern.starts_with('*')) {
            continue;
        }
        if i == last_idx && end_exact {
            return rest.ends_with(part);
        }
        if let Some(pos) = rest.find(part) {
            rest = &rest[pos + part.len()..];
        } else {
            return false;
        }
    }
    true
}

/// Returns whether claiming is allowed in `dimension` per whitelist/blacklist (`DimensionFilter`).
pub fn is_dimension_allowed(config: &WorldConfig, dimension: &str) -> bool {
    if !config.claim_dimension_whitelist.is_empty()
        && !config
            .claim_dimension_whitelist
            .iter()
            .any(|p| wildcard_matches(p, dimension))
    {
        return false;
    }
    if config
        .claim_dimension_blacklist
        .iter()
        .any(|p| wildcard_matches(p, dimension))
    {
        return false;
    }
    true
}

/// Returns whether `no_wilderness` applies to `dimension`.
pub fn is_no_wilderness_dimension(config: &WorldConfig, dimension: &str) -> bool {
    if !config.no_wilderness {
        return false;
    }
    config.no_wilderness_dimensions.is_empty()
        || config
            .no_wilderness_dimensions
            .iter()
            .any(|p| wildcard_matches(p, dimension))
}

/// Team record owning claimed chunks and permissions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamData {
    pub id: String,
    pub name: String,
    pub owner: u128,
    pub members: BTreeSet<u128>,
    pub allies: BTreeSet<u128>,
    pub properties: TeamProperties,
    pub extra_claim_chunks: i32,
    pub extra_force_load_chunks: i32,
    pub last_login_secs: u64,
}

impl TeamData {
    pub fn new_player(uuid: u128, name: impl Into<String>, now_secs: u64) -> Self {
        let mut members = BTreeSet::new();
        members.insert(uuid);
        Self {
            id: format!("{uuid:032x}"),
            name: name.into(),
            owner: uuid,
            members,
            allies: BTreeSet::new(),
            properties: TeamProperties::default(),
            extra_claim_chunks: 0,
            extra_force_load_chunks: 0,
            last_login_secs: now_secs,
        }
    }
}

/// A single claimed chunk entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimedChunk {
    pub pos: DimChunkPos,
    pub team_id: String,
    pub time_claimed_ticks: u64,
    pub force_loaded_ticks: Option<u64>,
    pub force_load_expires_ticks: Option<u64>,
}

impl ClaimedChunk {
    pub const fn is_force_loaded(&self) -> bool {
        self.force_loaded_ticks.is_some()
    }
}

/// Type of waypoint (`WaypointType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaypointKind {
    Default,
    Death,
}

impl WaypointKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Death => "death",
        }
    }

    pub fn parse(s: &str) -> Self {
        if s == "death" {
            Self::Death
        } else {
            Self::Default
        }
    }
}

/// A player waypoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waypoint {
    pub id: u64,
    pub owner: u128,
    pub name: String,
    pub dimension: String,
    pub pos: [i32; 3],
    pub color_rgb: u32,
    pub hidden: bool,
    pub kind: WaypointKind,
    pub shared_with: BTreeSet<u128>,
}

/// Notification produced when a player crosses into a different claim zone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ZoneChange {
    Wilderness,
    Claimed { team_id: String, team_name: String },
}

/// Result summary for radius claim/unclaim/load/unload commands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchResult {
    pub changed: Vec<DimChunkPos>,
    pub skipped: usize,
    pub last_problem: Option<ClaimProblem>,
}

/// Pure-Rust authoritative manager for FTB Chunks state.
#[derive(Clone, Debug)]
pub struct ChunkManager {
    pub config: WorldConfig,
    pub teams: BTreeMap<String, TeamData>,
    pub player_team: BTreeMap<u128, String>,
    pub claims: BTreeMap<DimChunkPos, ClaimedChunk>,
    pub bypass_protection: BTreeSet<u128>,
    pub player_extra_claim_chunks: BTreeMap<u128, i32>,
    pub player_extra_force_load_chunks: BTreeMap<u128, i32>,
    pub waypoints: BTreeMap<u64, Waypoint>,
    pub next_waypoint_id: u64,
    pub last_zone: BTreeMap<u128, Option<String>>,
    pub online_players: BTreeSet<u128>,
    pub dirty: bool,
}

impl Default for ChunkManager {
    fn default() -> Self {
        Self::new(WorldConfig::default())
    }
}

impl ChunkManager {
    pub fn new(config: WorldConfig) -> Self {
        Self {
            config,
            teams: BTreeMap::new(),
            player_team: BTreeMap::new(),
            claims: BTreeMap::new(),
            bypass_protection: BTreeSet::new(),
            player_extra_claim_chunks: BTreeMap::new(),
            player_extra_force_load_chunks: BTreeMap::new(),
            waypoints: BTreeMap::new(),
            next_waypoint_id: 1,
            last_zone: BTreeMap::new(),
            online_players: BTreeSet::new(),
            dirty: false,
        }
    }

    /// Ensure a player has a team entry and return its `team_id`.
    pub fn ensure_player_team(&mut self, uuid: u128, name: &str, now_secs: u64) -> String {
        if let Some(id) = self.player_team.get(&uuid) {
            if let Some(team) = self.teams.get_mut(id) {
                if !name.is_empty() && team.owner == uuid && team.members.len() == 1 {
                    team.name = name.to_owned();
                }
                team.last_login_secs = team.last_login_secs.max(now_secs);
            }
            return id.clone();
        }
        let team = TeamData::new_player(uuid, name, now_secs);
        let id = team.id.clone();
        self.teams.insert(id.clone(), team);
        self.player_team.insert(uuid, id.clone());
        self.dirty = true;
        id
    }

    /// Lookup a player's team id if one exists.
    pub fn team_id_for_player(&self, uuid: u128) -> Option<&str> {
        self.player_team.get(&uuid).map(String::as_str)
    }

    /// Refresh a player's team's `last_login_secs` (called on login and logout).
    pub fn touch_team_login(&mut self, uuid: u128, now_secs: u64) {
        if let Some(tid) = self.player_team.get(&uuid)
            && let Some(team) = self.teams.get_mut(tid)
        {
            let next = team.last_login_secs.max(now_secs);
            if next != team.last_login_secs {
                team.last_login_secs = next;
                self.dirty = true;
            }
        }
    }

    /// Check whether `player` is treated as an ally of `team`.
    pub fn is_ally(&self, team: &TeamData, player: u128) -> bool {
        if team.members.contains(&player) {
            return true;
        }
        match self.config.ally_mode {
            AllyMode::ForcedAll => true,
            AllyMode::ForcedNone => false,
            AllyMode::Default => team.allies.contains(&player),
        }
    }

    /// Add `ally` to `owner`'s team ally list.
    pub fn add_ally(&mut self, owner: u128, owner_name: &str, ally: u128, now_secs: u64) -> bool {
        let tid = self.ensure_player_team(owner, owner_name, now_secs);
        if let Some(team) = self.teams.get_mut(&tid) {
            let added = team.allies.insert(ally);
            if added {
                self.dirty = true;
            }
            return added;
        }
        false
    }

    /// Remove `ally` from `owner`'s team ally list.
    pub fn remove_ally(&mut self, owner: u128, ally: u128) -> bool {
        let Some(tid) = self.player_team.get(&owner).cloned() else {
            return false;
        };
        if let Some(team) = self.teams.get_mut(&tid) {
            let removed = team.allies.remove(&ally);
            if removed {
                self.dirty = true;
            }
            return removed;
        }
        false
    }

    /// Toggle protection bypass for a player (admin command).
    pub fn toggle_bypass_protection(&mut self, player: u128) -> bool {
        self.dirty = true;
        if self.bypass_protection.remove(&player) {
            false
        } else {
            self.bypass_protection.insert(player);
            true
        }
    }

    /// Set extra claim chunks for a player.
    pub fn set_extra_claim_chunks(&mut self, player: u128, amount: i32) {
        self.player_extra_claim_chunks.insert(player, amount.max(0));
        self.dirty = true;
    }

    /// Add (or subtract, clamped >= 0) extra claim chunks for a player.
    pub fn add_extra_claim_chunks(&mut self, player: u128, delta: i32) -> i32 {
        let next = self
            .player_extra_claim_chunks
            .get(&player)
            .copied()
            .unwrap_or(0)
            .saturating_add(delta)
            .max(0);
        self.player_extra_claim_chunks.insert(player, next);
        self.dirty = true;
        next
    }

    /// Get extra claim chunks for a player.
    pub fn extra_claim_chunks(&self, player: u128) -> i32 {
        self.player_extra_claim_chunks.get(&player).copied().unwrap_or(0)
    }

    /// Set extra force-load chunks for a player.
    pub fn set_extra_force_load_chunks(&mut self, player: u128, amount: i32) {
        self.player_extra_force_load_chunks
            .insert(player, amount.max(0));
        self.dirty = true;
    }

    /// Add (or subtract, clamped >= 0) extra force-load chunks for a player.
    pub fn add_extra_force_load_chunks(&mut self, player: u128, delta: i32) -> i32 {
        let next = self
            .player_extra_force_load_chunks
            .get(&player)
            .copied()
            .unwrap_or(0)
            .saturating_add(delta)
            .max(0);
        self.player_extra_force_load_chunks.insert(player, next);
        self.dirty = true;
        next
    }

    /// Get extra force-load chunks for a player.
    pub fn extra_force_load_chunks(&self, player: u128) -> i32 {
        self.player_extra_force_load_chunks
            .get(&player)
            .copied()
            .unwrap_or(0)
    }

    fn combine_limit(&self, values: &[i32], hard_limit: i32) -> i32 {
        if values.is_empty() {
            return 0;
        }
        let combined = match self.config.party_limit_mode {
            PartyLimitMode::Largest => values.iter().copied().max().unwrap_or(0),
            PartyLimitMode::Owner => values[0],
            PartyLimitMode::Sum => values.iter().copied().fold(0i32, i32::saturating_add),
            PartyLimitMode::Average => {
                let sum: i64 = values.iter().map(|&v| v as i64).sum();
                (sum / values.len() as i64) as i32
            }
        };
        if hard_limit > 0 {
            combined.min(hard_limit)
        } else {
            combined
        }
    }

    /// Maximum claimed chunks allowed for `team_id` under `PartyLimitMode` and `hard_team_claim_limit`.
    pub fn max_claim_chunks_for_team(&self, team_id: &str) -> i32 {
        let Some(team) = self.teams.get(team_id) else {
            return 0;
        };
        let mut vals = Vec::with_capacity(team.members.len());
        // Place owner first for `PartyLimitMode::Owner`.
        vals.push(
            self.config
                .max_claimed_chunks
                .saturating_add(self.extra_claim_chunks(team.owner)),
        );
        for &m in &team.members {
            if m != team.owner {
                vals.push(
                    self.config
                        .max_claimed_chunks
                        .saturating_add(self.extra_claim_chunks(m)),
                );
            }
        }
        self.combine_limit(&vals, self.config.hard_team_claim_limit)
            .saturating_add(team.extra_claim_chunks)
    }

    /// Maximum force-loaded chunks allowed for `team_id` under `PartyLimitMode` and `hard_team_force_limit`.
    pub fn max_force_load_chunks_for_team(&self, team_id: &str) -> i32 {
        let Some(team) = self.teams.get(team_id) else {
            return 0;
        };
        let mut vals = Vec::with_capacity(team.members.len());
        vals.push(
            self.config
                .max_force_loaded_chunks
                .saturating_add(self.extra_force_load_chunks(team.owner)),
        );
        for &m in &team.members {
            if m != team.owner {
                vals.push(
                    self.config
                        .max_force_loaded_chunks
                        .saturating_add(self.extra_force_load_chunks(m)),
                );
            }
        }
        self.combine_limit(&vals, self.config.hard_team_force_limit)
            .saturating_add(team.extra_force_load_chunks)
    }

    /// Count chunks currently claimed by `team_id`.
    pub fn claimed_count(&self, team_id: &str) -> usize {
        self.claims.values().filter(|c| c.team_id == team_id).count()
    }

    /// Count chunks currently force-loaded by `team_id`.
    pub fn force_loaded_count(&self, team_id: &str) -> usize {
        self.claims
            .values()
            .filter(|c| c.team_id == team_id && c.is_force_loaded())
            .count()
    }

    /// Claim a single chunk for `team_id`.
    pub fn claim(
        &mut self,
        team_id: &str,
        pos: DimChunkPos,
        now_ticks: u64,
        ignore_limits: bool,
    ) -> Result<DimChunkPos, ClaimProblem> {
        if !ignore_limits && !is_dimension_allowed(&self.config, &pos.dimension) {
            return Err(ClaimProblem::DimensionForbidden);
        }
        if self.claims.contains_key(&pos) {
            return Err(ClaimProblem::AlreadyClaimed);
        }
        if !ignore_limits && self.claimed_count(team_id) as i32 >= self.max_claim_chunks_for_team(team_id) {
            return Err(ClaimProblem::NotEnoughPower);
        }
        self.claims.insert(
            pos.clone(),
            ClaimedChunk {
                pos: pos.clone(),
                team_id: team_id.to_owned(),
                time_claimed_ticks: now_ticks,
                force_loaded_ticks: None,
                force_load_expires_ticks: None,
            },
        );
        self.dirty = true;
        Ok(pos)
    }

    /// Claim all unclaimed chunks within `radius_blocks` of `center_block`.
    pub fn claim_radius(
        &mut self,
        team_id: &str,
        dimension: &str,
        center_block: [i32; 3],
        radius_blocks: i32,
        now_ticks: u64,
        ignore_limits: bool,
    ) -> BatchResult {
        let mut res = BatchResult::default();
        for c in chunks_in_radius(center_block, radius_blocks) {
            let dpos = DimChunkPos::new(dimension, c);
            match self.claim(team_id, dpos, now_ticks, ignore_limits) {
                Ok(p) => res.changed.push(p),
                Err(prob) => {
                    res.skipped += 1;
                    res.last_problem = Some(prob);
                    if prob == ClaimProblem::NotEnoughPower || prob == ClaimProblem::DimensionForbidden {
                        break;
                    }
                }
            }
        }
        res
    }

    /// Unclaim a single chunk owned by `team_id` (or any owner if `admin`).
    /// Returns `(pos, was_force_loaded)`.
    pub fn unclaim(
        &mut self,
        team_id: &str,
        pos: &DimChunkPos,
        admin: bool,
    ) -> Result<(DimChunkPos, bool), ClaimProblem> {
        let Some(existing) = self.claims.get(pos) else {
            return Err(ClaimProblem::NotClaimed);
        };
        if !admin && existing.team_id != team_id {
            return Err(ClaimProblem::NotOwner);
        }
        let removed = self.claims.remove(pos).expect("checked present");
        self.dirty = true;
        Ok((removed.pos, removed.force_loaded_ticks.is_some()))
    }

    /// Unclaim chunks within `radius_blocks` of `center_block`.
    pub fn unclaim_radius(
        &mut self,
        team_id: &str,
        dimension: &str,
        center_block: [i32; 3],
        radius_blocks: i32,
        admin: bool,
    ) -> (BatchResult, Vec<DimChunkPos>) {
        let mut res = BatchResult::default();
        let mut unforced = Vec::new();
        for c in chunks_in_radius(center_block, radius_blocks) {
            let dpos = DimChunkPos::new(dimension, c);
            match self.unclaim(team_id, &dpos, admin) {
                Ok((p, was_loaded)) => {
                    if was_loaded {
                        unforced.push(p.clone());
                    }
                    res.changed.push(p);
                }
                Err(prob) => {
                    res.skipped += 1;
                    res.last_problem = Some(prob);
                }
            }
        }
        (res, unforced)
    }

    /// Unclaim all chunks belonging to `team_id`. Returns `(unclaimed_count, unforced_positions)`.
    pub fn unclaim_all(&mut self, team_id: &str) -> (usize, Vec<DimChunkPos>) {
        let to_remove: Vec<DimChunkPos> = self
            .claims
            .iter()
            .filter(|(_, c)| c.team_id == team_id)
            .map(|(p, _)| p.clone())
            .collect();
        let mut unforced = Vec::new();
        for p in &to_remove {
            if let Some(c) = self.claims.remove(p)
                && c.is_force_loaded()
            {
                unforced.push(c.pos);
            }
        }
        if !to_remove.is_empty() {
            self.dirty = true;
        }
        (to_remove.len(), unforced)
    }

    /// Unclaim all chunks in `dimension`. Returns `(unclaimed_count, unforced_positions)`.
    pub fn unclaim_dimension(&mut self, dimension: &str) -> (usize, Vec<DimChunkPos>) {
        let to_remove: Vec<DimChunkPos> = self
            .claims
            .keys()
            .filter(|p| p.dimension == dimension)
            .cloned()
            .collect();
        let mut unforced = Vec::new();
        for p in &to_remove {
            if let Some(c) = self.claims.remove(p)
                && c.is_force_loaded()
            {
                unforced.push(c.pos);
            }
        }
        if !to_remove.is_empty() {
            self.dirty = true;
        }
        (to_remove.len(), unforced)
    }

    /// Unclaim every chunk in every dimension. Returns `(unclaimed_count, unforced_positions)`.
    pub fn unclaim_everything(&mut self) -> (usize, Vec<DimChunkPos>) {
        let count = self.claims.len();
        let unforced: Vec<DimChunkPos> = self
            .claims
            .values()
            .filter(|c| c.is_force_loaded())
            .map(|c| c.pos.clone())
            .collect();
        self.claims.clear();
        if count > 0 {
            self.dirty = true;
        }
        (count, unforced)
    }

    /// Force-load a claimed chunk (auto-claiming only if `auto_claim` is true and not claimed).
    pub fn force_load(
        &mut self,
        team_id: &str,
        pos: &DimChunkPos,
        now_ticks: u64,
        ignore_limits: bool,
    ) -> Result<DimChunkPos, ClaimProblem> {
        if self.config.force_load_mode == ForceLoadMode::Never && !ignore_limits {
            return Err(ClaimProblem::DimensionForbidden);
        }
        if !self.claims.contains_key(pos) {
            return Err(ClaimProblem::NotClaimed);
        }
        let owner_matches = self.claims.get(pos).is_some_and(|c| c.team_id == team_id);
        if !owner_matches && !ignore_limits {
            return Err(ClaimProblem::NotOwner);
        }
        if self.claims.get(pos).is_some_and(|c| c.is_force_loaded()) {
            return Err(ClaimProblem::AlreadyLoaded);
        }
        if !ignore_limits
            && self.force_loaded_count(team_id) as i32 >= self.max_force_load_chunks_for_team(team_id)
        {
            return Err(ClaimProblem::NotEnoughPower);
        }
        if let Some(c) = self.claims.get_mut(pos) {
            c.force_loaded_ticks = Some(now_ticks);
            self.dirty = true;
        }
        Ok(pos.clone())
    }

    /// Force-load claimed chunks within `radius_blocks` of `center_block`.
    pub fn force_load_radius(
        &mut self,
        team_id: &str,
        dimension: &str,
        center_block: [i32; 3],
        radius_blocks: i32,
        now_ticks: u64,
        ignore_limits: bool,
    ) -> BatchResult {
        let mut res = BatchResult::default();
        for c in chunks_in_radius(center_block, radius_blocks) {
            let dpos = DimChunkPos::new(dimension, c);
            match self.force_load(team_id, &dpos, now_ticks, ignore_limits) {
                Ok(p) => res.changed.push(p),
                Err(prob) => {
                    res.skipped += 1;
                    res.last_problem = Some(prob);
                    if prob == ClaimProblem::NotEnoughPower {
                        break;
                    }
                }
            }
        }
        res
    }

    /// Stop force-loading a chunk.
    pub fn unload(
        &mut self,
        team_id: &str,
        pos: &DimChunkPos,
        admin: bool,
    ) -> Result<DimChunkPos, ClaimProblem> {
        let Some(c) = self.claims.get_mut(pos) else {
            return Err(ClaimProblem::NotClaimed);
        };
        if !admin && c.team_id != team_id {
            return Err(ClaimProblem::NotOwner);
        }
        if !c.is_force_loaded() {
            return Err(ClaimProblem::NotLoaded);
        }
        c.force_loaded_ticks = None;
        c.force_load_expires_ticks = None;
        self.dirty = true;
        Ok(pos.clone())
    }

    /// Stop force-loading chunks within `radius_blocks` of `center_block`.
    pub fn unload_radius(
        &mut self,
        team_id: &str,
        dimension: &str,
        center_block: [i32; 3],
        radius_blocks: i32,
        admin: bool,
    ) -> BatchResult {
        let mut res = BatchResult::default();
        for c in chunks_in_radius(center_block, radius_blocks) {
            let dpos = DimChunkPos::new(dimension, c);
            match self.unload(team_id, &dpos, admin) {
                Ok(p) => res.changed.push(p),
                Err(prob) => {
                    res.skipped += 1;
                    res.last_problem = Some(prob);
                }
            }
        }
        res
    }

    /// Stop force-loading all chunks owned by `team_id`.
    pub fn unload_all(&mut self, team_id: &str) -> Vec<DimChunkPos> {
        let mut out = Vec::new();
        for c in self.claims.values_mut() {
            if c.team_id == team_id && c.is_force_loaded() {
                c.force_loaded_ticks = None;
                c.force_load_expires_ticks = None;
                out.push(c.pos.clone());
            }
        }
        if !out.is_empty() {
            self.dirty = true;
        }
        out
    }

    /// Stop force-loading every chunk globally.
    pub fn unload_everything(&mut self) -> Vec<DimChunkPos> {
        let mut out = Vec::new();
        for c in self.claims.values_mut() {
            if c.is_force_loaded() {
                c.force_loaded_ticks = None;
                c.force_load_expires_ticks = None;
                out.push(c.pos.clone());
            }
        }
        if !out.is_empty() {
            self.dirty = true;
        }
        out
    }

    /// Check whether a force-loaded chunk should hold an active chunk ticket right now.
    pub fn should_ticket_be_active(&self, chunk: &ClaimedChunk) -> bool {
        if !chunk.is_force_loaded() {
            return false;
        }
        match self.config.force_load_mode {
            ForceLoadMode::Always => true,
            ForceLoadMode::Never => false,
            ForceLoadMode::Default => {
                let Some(team) = self.teams.get(&chunk.team_id) else {
                    return false;
                };
                team.members.iter().any(|m| self.online_players.contains(m))
            }
        }
    }

    /// List `(team_id, pos)` for all force-loaded chunks in `dimension`.
    pub fn force_loaded_in_dimension(&self, dimension: &str) -> Vec<(String, DimChunkPos)> {
        self.claims
            .values()
            .filter(|c| c.is_force_loaded() && c.pos.dimension == dimension)
            .map(|c| (c.team_id.clone(), c.pos.clone()))
            .collect()
    }

    /// List `(team_id, pos)` for all force-loaded chunks across all dimensions.
    pub fn all_force_loaded(&self) -> Vec<(String, DimChunkPos)> {
        self.claims
            .values()
            .filter(|c| c.is_force_loaded())
            .map(|c| (c.team_id.clone(), c.pos.clone()))
            .collect()
    }

    /// Expire idle claims and force-loads based on `now_secs`.
    /// Returns `(unclaimed_positions, unforced_positions)`.
    pub fn expire_idle_claims(&mut self, now_secs: u64) -> (Vec<DimChunkPos>, Vec<DimChunkPos>) {
        let (unclaimed, unforced) = self.expire_idle_claims_with_owners(now_secs);
        (unclaimed, unforced.into_iter().map(|(_, p)| p).collect())
    }

    /// Expire idle claims and force-loads based on `now_secs`, keeping owner team IDs
    /// for each unforced chunk so host ticket controllers can release them accurately.
    pub fn expire_idle_claims_with_owners(
        &mut self,
        now_secs: u64,
    ) -> (Vec<DimChunkPos>, Vec<(String, DimChunkPos)>) {
        let mut unclaim_teams = Vec::new();
        let mut unforce_teams = Vec::new();
        for (tid, team) in &self.teams {
            if team.members.iter().any(|m| self.online_players.contains(m)) {
                continue;
            }
            let idle_days = now_secs.saturating_sub(team.last_login_secs) as f64 / SECONDS_PER_DAY as f64;
            if self.config.max_idle_days_before_unclaim > 0.0
                && idle_days > self.config.max_idle_days_before_unclaim
            {
                unclaim_teams.push(tid.clone());
            } else if self.config.max_idle_days_before_unforce > 0.0
                && idle_days > self.config.max_idle_days_before_unforce
            {
                unforce_teams.push(tid.clone());
            }
        }
        let mut unclaimed = Vec::new();
        let mut unforced = Vec::new();
        for tid in unclaim_teams {
            let keys: Vec<DimChunkPos> = self
                .claims
                .iter()
                .filter(|(_, c)| c.team_id == tid)
                .map(|(p, _)| p.clone())
                .collect();
            for k in keys {
                if let Some(c) = self.claims.remove(&k) {
                    if c.is_force_loaded() {
                        unforced.push((c.team_id, c.pos.clone()));
                    }
                    unclaimed.push(c.pos);
                }
            }
        }
        for tid in unforce_teams {
            for c in self.claims.values_mut() {
                if c.team_id == tid && c.is_force_loaded() {
                    c.force_loaded_ticks = None;
                    c.force_load_expires_ticks = None;
                    unforced.push((c.team_id.clone(), c.pos.clone()));
                }
            }
        }
        if !unclaimed.is_empty() || !unforced.is_empty() {
            self.dirty = true;
        }
        (unclaimed, unforced)
    }

    /// Evaluate whether `player` may perform `kind` at `block_pos` in `dimension`.
    /// `target_id` is an optional block, item, or entity type id for whitelist/blacklist tags.
    pub fn check_player_protection(
        &self,
        player: u128,
        dimension: &str,
        block_pos: [i32; 3],
        kind: ProtectionKind,
        target_id: Option<&str>,
    ) -> ProtectionPolicy {
        if self.config.disable_protection || self.bypass_protection.contains(&player) {
            return ProtectionPolicy::Allow;
        }

        // Check tag whitelists/blacklists before team privacy checks.
        if let Some(id) = target_id {
            match kind {
                ProtectionKind::EditBlock if self.config.block_edit_whitelist.contains(id) => {
                    return ProtectionPolicy::Allow;
                }
                ProtectionKind::InteractBlock if self.config.block_interact_whitelist.contains(id) => {
                    return ProtectionPolicy::Allow;
                }
                ProtectionKind::InteractEntity if self.config.entity_interact_whitelist.contains(id) => {
                    return ProtectionPolicy::Allow;
                }
                ProtectionKind::RightClickItem => {
                    if self.config.item_right_click_whitelist.contains(id) {
                        return ProtectionPolicy::Allow;
                    }
                    if !self.config.item_right_click_blacklist.contains(id) {
                        return ProtectionPolicy::Check;
                    }
                }
                _ => {}
            }
        }

        let dpos = DimChunkPos::from_block_pos(dimension, block_pos);
        let Some(claim) = self.claims.get(&dpos) else {
            if is_no_wilderness_dimension(&self.config, dimension) {
                return ProtectionPolicy::Deny;
            }
            return ProtectionPolicy::Allow;
        };
        let Some(team) = self.teams.get(&claim.team_id) else {
            return ProtectionPolicy::Allow;
        };
        if team.members.contains(&player) {
            return ProtectionPolicy::Allow;
        }

        let mode = match kind {
            ProtectionKind::EditBlock | ProtectionKind::EditFluid | ProtectionKind::RightClickItem => {
                team.properties.block_edit_mode
            }
            ProtectionKind::InteractBlock => team.properties.block_interact_mode,
            ProtectionKind::EditAndInteractBlock => team.properties.block_edit_and_interact_mode,
            ProtectionKind::InteractEntity => team.properties.entity_interact_mode,
            ProtectionKind::AttackNonlivingEntity => team.properties.nonliving_entity_attack_mode,
        };

        let allowed = match mode {
            PrivacyMode::Public => true,
            PrivacyMode::Allies => self.is_ally(team, player),
            PrivacyMode::Private => false,
        };
        if allowed {
            ProtectionPolicy::Allow
        } else {
            ProtectionPolicy::Deny
        }
    }

    /// Check whether an explosion may destroy the block at `block_pos`.
    pub fn can_explosion_affect(
        &self,
        dimension: &str,
        block_pos: [i32; 3],
        tnt_owner: Option<u128>,
    ) -> bool {
        if self.config.disable_protection {
            return true;
        }
        let dpos = DimChunkPos::from_block_pos(dimension, block_pos);
        let Some(claim) = self.claims.get(&dpos) else {
            return true;
        };
        let Some(team) = self.teams.get(&claim.team_id) else {
            return true;
        };
        if team.properties.allow_explosions {
            return true;
        }
        if let Some(owner) = tnt_owner {
            if self.bypass_protection.contains(&owner) || team.members.contains(&owner) {
                return true;
            }
            return false;
        }
        !self.config.protect_unknown_explosions
    }

    /// Check whether a piston may extend/retract touching `push` and `destroy` blocks.
    ///
    /// Matches upstream `PistonHelper`: cross-claim pushes/destroys are allowed when the
    /// target claim has public `block_edit_mode`.
    pub fn can_piston_move(
        &self,
        dimension: &str,
        piston_pos: [i32; 3],
        push: &[[i32; 3]],
        destroy: &[[i32; 3]],
    ) -> bool {
        if self.config.disable_protection || !self.config.piston_protection {
            return true;
        }
        let src_owner = self
            .claims
            .get(&DimChunkPos::from_block_pos(dimension, piston_pos))
            .map(|c| c.team_id.as_str());
        for &pos in push.iter().chain(destroy.iter()) {
            let dst_owner = self
                .claims
                .get(&DimChunkPos::from_block_pos(dimension, pos))
                .map(|c| c.team_id.as_str());
            if let Some(owner) = dst_owner
                && src_owner != Some(owner)
                && !self
                    .teams
                    .get(owner)
                    .is_some_and(|t| t.properties.block_edit_mode == PrivacyMode::Public)
            {
                return false;
            }
        }
        true
    }

    /// Check whether fluid flow or fire spread from `from` to `to` is permitted.
    pub fn can_block_spread(
        &self,
        dimension: &str,
        from: [i32; 3],
        to: [i32; 3],
        is_fire: bool,
    ) -> bool {
        if self.config.disable_protection {
            return true;
        }
        if is_fire && !self.config.fire_spread_protection {
            return true;
        }
        if !is_fire && !self.config.flowing_fluid_protection {
            return true;
        }
        let src_owner = self
            .claims
            .get(&DimChunkPos::from_block_pos(dimension, from))
            .map(|c| c.team_id.as_str());
        let dst_pos = DimChunkPos::from_block_pos(dimension, to);
        let Some(dst_claim) = self.claims.get(&dst_pos) else {
            return true;
        };
        if src_owner == Some(dst_claim.team_id.as_str()) {
            return true;
        }
        self.teams
            .get(&dst_claim.team_id)
            .is_some_and(|t| t.properties.block_edit_mode == PrivacyMode::Public)
    }

    /// Check whether fire may burn/ignite a block at `pos`.
    pub fn can_fire_affect(&self, dimension: &str, pos: [i32; 3], player: Option<u128>) -> bool {
        if self.config.disable_protection {
            return true;
        }
        if let Some(p) = player {
            return !self
                .check_player_protection(p, dimension, pos, ProtectionKind::EditBlock, None)
                .should_prevent();
        }
        if !self.config.fire_spread_protection {
            return true;
        }
        let dpos = DimChunkPos::from_block_pos(dimension, pos);
        let Some(claim) = self.claims.get(&dpos) else {
            return true;
        };
        self.teams
            .get(&claim.team_id)
            .is_some_and(|t| t.properties.block_edit_mode == PrivacyMode::Public)
    }

    /// Check whether a mob of type `entity_kind` may grief at `pos`.
    ///
    /// Matches upstream FTB Chunks 2101.1.22 (`entity_mob_griefing_blacklist`, default
    /// `minecraft:enderman`). Creeper explosions are handled separately via `allow_explosions`.
    pub fn can_mob_grief(&self, dimension: &str, pos: [i32; 3], entity_kind: &str) -> bool {
        if self.config.disable_protection {
            return true;
        }
        let dpos = DimChunkPos::from_block_pos(dimension, pos);
        let Some(claim) = self.claims.get(&dpos) else {
            return true;
        };
        let Some(team) = self.teams.get(&claim.team_id) else {
            return true;
        };
        if team.properties.allow_mob_griefing {
            return true;
        }
        !self.config.entity_mob_griefing_blacklist.contains(entity_kind)
    }

    /// Returns whether the chunk at `(dimension, pos)` is PvP-protected under `mode`.
    ///
    /// Matches upstream `FTBChunks.isPvPProtectedChunk`: `Never` protects all claimed chunks
    /// (wilderness remains unprotected), and `PerTeam` checks `team.properties.allow_pvp`.
    pub fn is_pvp_protected_chunk(&self, dimension: &str, pos: [i32; 3]) -> bool {
        if self.config.disable_protection {
            return false;
        }
        match self.config.pvp_mode {
            PvPMode::Always => false,
            PvPMode::Never | PvPMode::PerTeam => {
                let dpos = DimChunkPos::from_block_pos(dimension, pos);
                let Some(claim) = self.claims.get(&dpos) else {
                    return false;
                };
                if self.config.pvp_mode == PvPMode::Never {
                    return true;
                }
                self.teams
                    .get(&claim.team_id)
                    .is_some_and(|t| !t.properties.allow_pvp)
            }
        }
    }

    /// Check whether PvP damage from `attacker` at `(attacker_dim, attacker_pos)` to
    /// `victim` at `(victim_dim, victim_pos)` is allowed.
    ///
    /// Matches upstream `FTBChunks.onLivingHurt`: cancels if either player stands in a
    /// PvP-protected chunk.
    pub fn can_pvp_between(
        &self,
        attacker_dim: &str,
        attacker_pos: [i32; 3],
        victim_dim: &str,
        victim_pos: [i32; 3],
        attacker: u128,
        victim: u128,
    ) -> bool {
        if attacker == victim || self.config.disable_protection {
            return true;
        }
        if self.config.pvp_mode == PvPMode::Always {
            return true;
        }
        !self.is_pvp_protected_chunk(attacker_dim, attacker_pos)
            && !self.is_pvp_protected_chunk(victim_dim, victim_pos)
    }

    /// Check whether PvP damage from `attacker` to `victim` at `pos` is allowed.
    pub fn can_pvp(&self, dimension: &str, pos: [i32; 3], attacker: u128, victim: u128) -> bool {
        self.can_pvp_between(dimension, pos, dimension, pos, attacker, victim)
    }

    /// Check whether a player crossed into a different claim zone and return the transition.
    pub fn check_player_zone_change(
        &mut self,
        player: u128,
        dimension: &str,
        pos: [f64; 3],
    ) -> Option<ZoneChange> {
        let dpos = DimChunkPos::new(dimension, ChunkPos::from_entity_pos(pos));
        let current = self.claims.get(&dpos).map(|c| c.team_id.clone());
        let prev = self.last_zone.get(&player).cloned();
        if prev.as_ref() == Some(&current) {
            return None;
        }
        self.last_zone.insert(player, current.clone());
        // Don't spam on first login into wilderness.
        if prev.is_none() && current.is_none() {
            return None;
        }
        Some(match current {
            None => ZoneChange::Wilderness,
            Some(tid) => {
                let name = self
                    .teams
                    .get(&tid)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| tid.clone());
                ZoneChange::Claimed {
                    team_id: tid,
                    team_name: name,
                }
            }
        })
    }

    /// Set a single team property by name (`allow_explosions`, `allow_mob_griefing`, `allow_pvp`,
    /// `block_edit_mode`, `block_interact_mode`, `entity_interact_mode`, `nonliving_entity_attack_mode`).
    pub fn set_team_property(
        &mut self,
        team_id: &str,
        key: &str,
        value: &str,
    ) -> Result<(), &'static str> {
        let team = self.teams.get_mut(team_id).ok_or("Unknown team.")?;
        let parse_bool = |v: &str| match v.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok(true),
            "false" | "0" | "no" | "off" => Ok(false),
            _ => Err("Expected true or false."),
        };
        let parse_privacy =
            |v: &str| PrivacyMode::parse(v).ok_or("Expected public, allies, or private.");
        match key {
            "allow_explosions" => team.properties.allow_explosions = parse_bool(value)?,
            "allow_mob_griefing" => team.properties.allow_mob_griefing = parse_bool(value)?,
            "allow_pvp" => team.properties.allow_pvp = parse_bool(value)?,
            "allow_all_fake_players" => {
                team.properties.allow_all_fake_players = parse_bool(value)?
            }
            "allow_fake_players_by_id" => {
                team.properties.allow_fake_players_by_id = parse_bool(value)?
            }
            "block_edit_mode" => team.properties.block_edit_mode = parse_privacy(value)?,
            "block_interact_mode" => team.properties.block_interact_mode = parse_privacy(value)?,
            "block_edit_and_interact_mode" => {
                team.properties.block_edit_and_interact_mode = parse_privacy(value)?
            }
            "entity_interact_mode" => team.properties.entity_interact_mode = parse_privacy(value)?,
            "nonliving_entity_attack_mode" => {
                team.properties.nonliving_entity_attack_mode = parse_privacy(value)?
            }
            "claim_visibility" => team.properties.claim_visibility = parse_privacy(value)?,
            "location_mode" => team.properties.location_mode = parse_privacy(value)?,
            _ => return Err("Unknown team property."),
        }
        self.dirty = true;
        Ok(())
    }

    /// Add a waypoint and return its assigned id.
    pub fn add_waypoint(
        &mut self,
        owner: u128,
        name: impl Into<String>,
        dimension: impl Into<String>,
        pos: [i32; 3],
        color_rgb: u32,
        kind: WaypointKind,
    ) -> u64 {
        let id = self.next_waypoint_id;
        self.next_waypoint_id = self.next_waypoint_id.saturating_add(1);
        self.waypoints.insert(
            id,
            Waypoint {
                id,
                owner,
                name: name.into(),
                dimension: dimension.into(),
                pos,
                color_rgb: color_rgb & 0x00FF_FFFF,
                hidden: false,
                kind,
                shared_with: BTreeSet::new(),
            },
        );
        self.dirty = true;
        id
    }

    /// Record a death waypoint for `owner` (keeps only the latest death waypoint per player,
    /// matching FTB Chunks' `DEATH` waypoint behavior).
    pub fn record_death_waypoint(
        &mut self,
        owner: u128,
        dimension: impl Into<String>,
        pos: [i32; 3],
    ) -> u64 {
        self.waypoints
            .retain(|_, w| !(w.owner == owner && w.kind == WaypointKind::Death));
        self.add_waypoint(owner, "Death", dimension, pos, 0xFF5555, WaypointKind::Death)
    }

    /// Remove a waypoint owned by `owner`.
    pub fn remove_waypoint(&mut self, owner: u128, id: u64) -> bool {
        if let Some(w) = self.waypoints.get(&id)
            && w.owner == owner
        {
            self.waypoints.remove(&id);
            self.dirty = true;
            return true;
        }
        false
    }

    /// Share a waypoint owned by `owner` with `recipient`.
    pub fn share_waypoint(&mut self, owner: u128, id: u64, recipient: u128) -> bool {
        if !self.config.waypoint_sharing_players {
            return false;
        }
        if let Some(w) = self.waypoints.get_mut(&id)
            && w.owner == owner
        {
            let inserted = w.shared_with.insert(recipient);
            if inserted {
                self.dirty = true;
            }
            return inserted;
        }
        false
    }

    /// List waypoints owned by or shared with `player`.
    pub fn list_waypoints(&self, player: u128) -> Vec<&Waypoint> {
        self.waypoints
            .values()
            .filter(|w| w.owner == player || w.shared_with.contains(&player))
            .collect()
    }

    /// Deterministic line-based encoding of persistent state (zero external deps).
    pub fn encode_state(&self) -> String {
        let mut out = String::new();
        out.push_str("FTBCHUNKS_STATE 1\n");
        out.push_str(&format!("NEXT_WP {}\n", self.next_waypoint_id));
        for u in &self.bypass_protection {
            out.push_str(&format!("BYPASS {u:032x}\n"));
        }
        for (u, v) in &self.player_extra_claim_chunks {
            out.push_str(&format!("EXTRA_CLAIM {u:032x} {v}\n"));
        }
        for (u, v) in &self.player_extra_force_load_chunks {
            out.push_str(&format!("EXTRA_FORCE {u:032x} {v}\n"));
        }
        for t in self.teams.values() {
            let name = escape_field(&t.name);
            let members = t
                .members
                .iter()
                .map(|m| format!("{m:032x}"))
                .collect::<Vec<_>>()
                .join(",");
            let allies = t
                .allies
                .iter()
                .map(|a| format!("{a:032x}"))
                .collect::<Vec<_>>()
                .join(",");
            let p = &t.properties;
            out.push_str(&format!(
                "TEAM {} {} {:032x} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}\n",
                t.id,
                name,
                t.owner,
                if members.is_empty() { "-" } else { &members },
                if allies.is_empty() { "-" } else { &allies },
                t.extra_claim_chunks,
                t.extra_force_load_chunks,
                t.last_login_secs,
                p.allow_all_fake_players as u8,
                p.allow_fake_players_by_id as u8,
                p.block_edit_mode.as_str(),
                p.block_interact_mode.as_str(),
                p.block_edit_and_interact_mode.as_str(),
                p.entity_interact_mode.as_str(),
                p.nonliving_entity_attack_mode.as_str(),
                p.allow_explosions as u8,
                p.allow_mob_griefing as u8,
                p.allow_pvp as u8,
                p.claim_visibility.as_str(),
                p.location_mode.as_str(),
                "end"
            ));
        }
        for c in self.claims.values() {
            let fl = c
                .force_loaded_ticks
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".to_owned());
            let fle = c
                .force_load_expires_ticks
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".to_owned());
            out.push_str(&format!(
                "CLAIM {} {} {} {} {} {} {}\n",
                c.pos.dimension, c.pos.x, c.pos.z, c.team_id, c.time_claimed_ticks, fl, fle
            ));
        }
        for w in self.waypoints.values() {
            let shared = w
                .shared_with
                .iter()
                .map(|u| format!("{u:032x}"))
                .collect::<Vec<_>>()
                .join(",");
            out.push_str(&format!(
                "WP {} {:032x} {} {} {} {} {} {:06x} {} {} {}\n",
                w.id,
                w.owner,
                escape_field(&w.name),
                w.dimension,
                w.pos[0],
                w.pos[1],
                w.pos[2],
                w.color_rgb,
                w.hidden as u8,
                w.kind.as_str(),
                if shared.is_empty() { "-" } else { &shared }
            ));
        }
        out
    }

    /// Decode persisted state produced by [`Self::encode_state`].
    pub fn decode_state(&mut self, text: &str) {
        let mut lines = text.lines();
        let Some(header) = lines.next() else {
            return;
        };
        if !header.starts_with("FTBCHUNKS_STATE ") {
            return;
        }
        self.teams.clear();
        self.player_team.clear();
        self.claims.clear();
        self.bypass_protection.clear();
        self.player_extra_claim_chunks.clear();
        self.player_extra_force_load_chunks.clear();
        self.waypoints.clear();
        for line in lines {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.is_empty() {
                continue;
            }
            match parts[0] {
                "NEXT_WP" if parts.len() >= 2 => {
                    if let Ok(v) = parts[1].parse::<u64>() {
                        self.next_waypoint_id = v.max(1);
                    }
                }
                "BYPASS" if parts.len() >= 2 => {
                    if let Ok(u) = u128::from_str_radix(parts[1], 16) {
                        self.bypass_protection.insert(u);
                    }
                }
                "EXTRA_CLAIM" if parts.len() >= 3 => {
                    if let (Ok(u), Ok(v)) =
                        (u128::from_str_radix(parts[1], 16), parts[2].parse::<i32>())
                    {
                        self.player_extra_claim_chunks.insert(u, v.max(0));
                    }
                }
                "EXTRA_FORCE" if parts.len() >= 3 => {
                    if let (Ok(u), Ok(v)) =
                        (u128::from_str_radix(parts[1], 16), parts[2].parse::<i32>())
                    {
                        self.player_extra_force_load_chunks.insert(u, v.max(0));
                    }
                }
                "TEAM" if parts.len() >= 21 => {
                    let id = parts[1].to_owned();
                    let name = unescape_field(parts[2]);
                    let Ok(owner) = u128::from_str_radix(parts[3], 16) else {
                        continue;
                    };
                    let mut members = BTreeSet::new();
                    if parts[4] != "-" {
                        for m in parts[4].split(',') {
                            if let Ok(u) = u128::from_str_radix(m, 16) {
                                members.insert(u);
                            }
                        }
                    }
                    let mut allies = BTreeSet::new();
                    if parts[5] != "-" {
                        for a in parts[5].split(',') {
                            if let Ok(u) = u128::from_str_radix(a, 16) {
                                allies.insert(u);
                            }
                        }
                    }
                    let extra_claim_chunks = parts[6].parse().unwrap_or(0);
                    let extra_force_load_chunks = parts[7].parse().unwrap_or(0);
                    let last_login_secs = parts[8].parse().unwrap_or(0);
                    let properties = TeamProperties {
                        allow_all_fake_players: parts[9] == "1",
                        allow_fake_players_by_id: parts[10] == "1",
                        block_edit_mode: PrivacyMode::parse(parts[11]).unwrap_or(PrivacyMode::Allies),
                        block_interact_mode: PrivacyMode::parse(parts[12])
                            .unwrap_or(PrivacyMode::Allies),
                        block_edit_and_interact_mode: PrivacyMode::parse(parts[13])
                            .unwrap_or(PrivacyMode::Allies),
                        entity_interact_mode: PrivacyMode::parse(parts[14])
                            .unwrap_or(PrivacyMode::Allies),
                        nonliving_entity_attack_mode: PrivacyMode::parse(parts[15])
                            .unwrap_or(PrivacyMode::Allies),
                        allow_explosions: parts[16] == "1",
                        allow_mob_griefing: parts[17] == "1",
                        allow_pvp: parts[18] == "1",
                        claim_visibility: PrivacyMode::parse(parts[19])
                            .unwrap_or(PrivacyMode::Public),
                        location_mode: PrivacyMode::parse(parts[20]).unwrap_or(PrivacyMode::Allies),
                    };
                    for &m in &members {
                        self.player_team.insert(m, id.clone());
                    }
                    self.teams.insert(
                        id.clone(),
                        TeamData {
                            id,
                            name,
                            owner,
                            members,
                            allies,
                            properties,
                            extra_claim_chunks,
                            extra_force_load_chunks,
                            last_login_secs,
                        },
                    );
                }
                "CLAIM" if parts.len() >= 8 => {
                    let (Ok(x), Ok(z), Ok(time_claimed_ticks)) =
                        (parts[2].parse::<i32>(), parts[3].parse::<i32>(), parts[5].parse::<u64>())
                    else {
                        continue;
                    };
                    let force_loaded_ticks =
                        if parts[6] == "-" { None } else { parts[6].parse().ok() };
                    let force_load_expires_ticks =
                        if parts[7] == "-" { None } else { parts[7].parse().ok() };
                    let pos = DimChunkPos::new(parts[1], ChunkPos::new(x, z));
                    self.claims.insert(
                        pos.clone(),
                        ClaimedChunk {
                            pos,
                            team_id: parts[4].to_owned(),
                            time_claimed_ticks,
                            force_loaded_ticks,
                            force_load_expires_ticks,
                        },
                    );
                }
                "WP" if parts.len() >= 12 => {
                    let (Ok(id), Ok(owner), Ok(x), Ok(y), Ok(z), Ok(color_rgb)) = (
                        parts[1].parse::<u64>(),
                        u128::from_str_radix(parts[2], 16),
                        parts[5].parse::<i32>(),
                        parts[6].parse::<i32>(),
                        parts[7].parse::<i32>(),
                        u32::from_str_radix(parts[8], 16),
                    ) else {
                        continue;
                    };
                    let mut shared_with = BTreeSet::new();
                    if parts[11] != "-" {
                        for s in parts[11].split(',') {
                            if let Ok(u) = u128::from_str_radix(s, 16) {
                                shared_with.insert(u);
                            }
                        }
                    }
                    self.next_waypoint_id = self.next_waypoint_id.max(id.saturating_add(1));
                    self.waypoints.insert(
                        id,
                        Waypoint {
                            id,
                            owner,
                            name: unescape_field(parts[3]),
                            dimension: parts[4].to_owned(),
                            pos: [x, y, z],
                            color_rgb,
                            hidden: parts[9] == "1",
                            kind: WaypointKind::parse(parts[10]),
                            shared_with,
                        },
                    );
                }
                _ => {}
            }
        }
        self.dirty = false;
    }
}

fn escape_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'%' => out.push_str("%25"),
            b' ' => out.push_str("%20"),
            b'\t' => out.push_str("%09"),
            b'\n' => out.push_str("%0A"),
            b'\r' => out.push_str("%0D"),
            _ if b.is_ascii() => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    if out.is_empty() { "_".to_owned() } else { out }
}

fn unescape_field(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

const fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
