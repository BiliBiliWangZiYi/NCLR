//! Thin helpers bridging pure `rules` and Horizon host traits.

use std::time::{SystemTime, UNIX_EPOCH};

use mod_api::*;

use crate::rules::{self, ChunkManager, DimChunkPos};

/// File path under `horizon-mod-data/ftbchunks/` used for persistent claims/waypoints.
pub const STATE_FILE: &str = "state.txt";

/// Current wall-clock epoch seconds (server-side only, used for idle claim expiration).
pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Resolve a `DimensionKey` to its canonical string id.
///
/// NOTE: SDK `0342a42`'s `FakeHost` leaves `Backend::dimension_key_id` unimplemented.
pub fn command_dim_str(host: &dyn Host, key: DimensionKey) -> String {
    #[cfg(test)]
    {
        let _ = (host, key);
        return "minecraft:overworld".to_owned();
    }
    #[cfg(not(test))]
    {
        key.id(host)
            .unwrap_or_else(|| "minecraft:overworld".to_owned())
    }
}

/// Resolve a `LevelRef`'s dimension to its canonical string id.
///
/// NOTE: SDK `0342a42`'s `FakeHost` leaves `Backend::dimension_key_id` unimplemented.
pub fn level_dim_str(host: &dyn Host, level: LevelRef) -> String {
    #[cfg(test)]
    {
        let _ = (host, level);
        return "minecraft:overworld".to_owned();
    }
    #[cfg(not(test))]
    {
        level
            .dimension()
            .id(host)
            .unwrap_or_else(|| "minecraft:overworld".to_owned())
    }
}

/// Convert a `LevelDimension` to its canonical string key (`"minecraft:overworld"`, etc.).
pub fn dim_key_str(dim: LevelDimension) -> &'static str {
    dim.key().id()
}

/// Send a plain chat message to a player.
///
/// NOTE: SDK `0342a42`'s `FakeHost` leaves `BackendMut::player_tell` unimplemented.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    #[cfg(test)]
    {
        let _ = (host, player, text.into());
    }
    #[cfg(not(test))]
    {
        if let Some(p) = host.player(player) {
            let _ = p.tell(host, Text::literal(text.into()));
        }
    }
}

/// Show a short action-bar message to a player (used for zone enter/leave notifications).
pub fn action_bar(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal(text.into()));
    }
}

/// Send command feedback to the invoking source (console, player, or command block).
pub fn feedback(host: &mut dyn ServerHost, text: impl Into<String>) {
    let _ = host.commands().feedback(Text::literal(text.into()));
}

/// Strip blockstate properties (`minecraft:oak_stairs[facing=east]` -> `minecraft:oak_stairs`).
pub fn block_id_of(host: &dyn Host, state: BlockState) -> Option<String> {
    let raw = host.block_state_string(state)?;
    Some(raw.split('[').next().unwrap_or(&raw).to_owned())
}

/// Read the player's current `(dimension, position)` using `PlayerRef`.
///
/// NOTE: SDK `0342a42`'s `FakeHost` leaves `Backend::entity_position` unimplemented,
/// so under unit tests this returns `None` and callers fall back to `command.dimension`/`command.position`.
pub fn player_dim_and_pos(host: &dyn Host, player: PlayerRef) -> Option<(String, [f64; 3])> {
    #[cfg(test)]
    {
        let _ = (host, player);
        return None;
    }
    #[cfg(not(test))]
    {
        let dim = player.dimension(host)?.to_string();
        let pos = player.entity().position(host)?;
        Some((dim, pos))
    }
}

/// Read the active dimension id from `host`.
///
/// NOTE: SDK `0342a42`'s `FakeHost` leaves `Host::dimension` unimplemented.
pub fn current_dimension(host: &dyn Host) -> &str {
    #[cfg(test)]
    {
        let _ = host;
        return "minecraft:overworld";
    }
    #[cfg(not(test))]
    {
        host.dimension()
    }
}

/// Convert a floating-point position to floored block coordinates.
pub fn floor_block_pos(pos: [f64; 3]) -> [i32; 3] {
    [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32]
}

/// Apply or remove a persistent force-load ticket for `pos` using our `TicketController`.
pub fn apply_chunk_ticket(
    host: &mut dyn ServerHost,
    controller: Option<TicketController>,
    team_id: &str,
    pos: &DimChunkPos,
    forced: bool,
) -> bool {
    let Some(ctrl) = controller else {
        return false;
    };
    let Some(level) = host.level(&pos.dimension) else {
        return false;
    };
    let Some(chunk) = level.chunk_ref(host, [pos.x, pos.z]) else {
        return false;
    };
    let owner_uuid = u128::from_str_radix(team_id, 16).unwrap_or(0);
    chunk.set_mod_forced(host, ctrl, TicketOwner::Entity(owner_uuid), forced, true)
}

/// Re-synchronize all force-loaded chunk tickets belonging to `team_id`.
pub fn sync_team_tickets(
    host: &mut dyn ServerHost,
    controller: Option<TicketController>,
    manager: &ChunkManager,
    team_id: &str,
) {
    let targets: Vec<(DimChunkPos, bool)> = manager
        .claims
        .values()
        .filter(|c| c.team_id == team_id && c.is_force_loaded())
        .map(|c| (c.pos.clone(), manager.should_ticket_be_active(c)))
        .collect();
    for (pos, active) in targets {
        apply_chunk_ticket(host, controller, team_id, &pos, active);
    }
}

/// Re-synchronize every force-loaded chunk ticket across all teams.
pub fn sync_all_tickets(
    host: &mut dyn ServerHost,
    controller: Option<TicketController>,
    manager: &ChunkManager,
) {
    let targets: Vec<(String, DimChunkPos, bool)> = manager
        .claims
        .values()
        .filter(|c| c.is_force_loaded())
        .map(|c| {
            (
                c.team_id.clone(),
                c.pos.clone(),
                manager.should_ticket_be_active(c),
            )
        })
        .collect();
    for (team_id, pos, active) in targets {
        apply_chunk_ticket(host, controller, &team_id, &pos, active);
    }
}

/// Load persisted state from any [`ConfigFiles`] backend.
pub fn load_from_files(files: &dyn ConfigFiles, manager: &mut ChunkManager) {
    let Ok(path) = ConfigPath::new(STATE_FILE) else {
        return;
    };
    if let Ok(bytes) = files.read(&path)
        && let Ok(text) = std::str::from_utf8(&bytes)
    {
        manager.decode_state(text);
    }
}

/// Persist state to any [`ConfigFiles`] backend if marked dirty.
pub fn save_to_files(files: &dyn ConfigFiles, manager: &mut ChunkManager) {
    if !manager.dirty {
        return;
    }
    let Ok(path) = ConfigPath::new(STATE_FILE) else {
        return;
    };
    let encoded = manager.encode_state();
    if files.write(&path, encoded.as_bytes()).is_ok() {
        manager.dirty = false;
    }
}

/// Load persisted state from `horizon-mod-data/ftbchunks/state.txt` if present.
///
/// NOTE: SDK `0342a42`'s `FakeHost` leaves `Host::data_files` unimplemented.
pub fn load_state(host: &dyn Host, manager: &mut ChunkManager) {
    #[cfg(test)]
    {
        let _ = (host, manager);
    }
    #[cfg(not(test))]
    {
        load_from_files(host.data_files(), manager);
    }
}

/// Persist state to `horizon-mod-data/ftbchunks/state.txt` if marked dirty.
///
/// NOTE: SDK `0342a42`'s `FakeHost` leaves `Host::data_files` unimplemented.
pub fn save_state(host: &dyn Host, manager: &mut ChunkManager) {
    #[cfg(test)]
    {
        let _ = (host, manager);
    }
    #[cfg(not(test))]
    {
        save_to_files(host.data_files(), manager);
    }
}

/// Read the `Integer` argument value by name from a command invocation.
pub fn arg_int(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    match cmd.argument(name)? {
        CommandArgumentValue::Integer(v) => Some(*v),
        _ => None,
    }
}

pub fn arg_string<'a>(cmd: &'a CommandInvocation, name: &str) -> Option<&'a str> {
    match cmd.argument(name)? {
        CommandArgumentValue::String(v) => Some(v.as_str()),
        _ => None,
    }
}

pub fn arg_player(cmd: &CommandInvocation, name: &str) -> Option<PlayerRef> {
    match cmd.argument(name)? {
        CommandArgumentValue::Player(p) => Some(*p),
        _ => None,
    }
}

pub fn arg_block_pos(cmd: &CommandInvocation, name: &str) -> Option<[i32; 3]> {
    match cmd.argument(name)? {
        CommandArgumentValue::BlockPos(p) => Some(*p),
        _ => None,
    }
}

pub fn arg_dimension(cmd: &CommandInvocation, name: &str) -> Option<LevelRef> {
    match cmd.argument(name)? {
        CommandArgumentValue::Dimension(l) => Some(*l),
        _ => None,
    }
}

/// Check if an optional item stack id matches the claim protection policy.
pub fn should_block_item_use(
    host: &dyn Host,
    manager: &ChunkManager,
    player: u128,
    dimension: &str,
    pos: [i32; 3],
    stack: Option<&ItemStack>,
) -> bool {
    let item_id = stack.map(|s| s.item().id(host));
    manager
        .check_player_protection(
            player,
            dimension,
            pos,
            rules::ProtectionKind::RightClickItem,
            item_id.as_deref(),
        )
        .should_prevent()
}

/// Format a concise single-chunk status report matching `/ftbchunks info`.
pub fn format_chunk_info(manager: &ChunkManager, pos: &DimChunkPos) -> String {
    match manager.claims.get(pos) {
        None => format!(
            "Chunk ({}, {}) in {}: Unclaimed (Wilderness)",
            pos.x, pos.z, pos.dimension
        ),
        Some(claim) => {
            let owner_name = manager
                .teams
                .get(&claim.team_id)
                .map(|t| t.name.as_str())
                .unwrap_or(&claim.team_id);
            let loaded = if claim.is_force_loaded() { "Yes" } else { "No" };
            format!(
                "Chunk ({}, {}) in {} | Owner: {} | Force-loaded: {}",
                pos.x, pos.z, pos.dimension, owner_name, loaded
            )
        }
    }
}

/// Format a concise team summary matching `/ftbchunks team info`.
pub fn format_team_info(manager: &ChunkManager, team_id: &str) -> String {
    let Some(team) = manager.teams.get(team_id) else {
        return "No team data found.".to_owned();
    };
    let claimed = manager.claimed_count(team_id);
    let max_claimed = manager.max_claim_chunks_for_team(team_id);
    let loaded = manager.force_loaded_count(team_id);
    let max_loaded = manager.max_force_load_chunks_for_team(team_id);
    let p = &team.properties;
    format!(
        "Team '{}' | Claims: {claimed}/{max_claimed} | Force-loaded: {loaded}/{max_loaded} | Allies: {} | edit={} interact={} explosions={} mob_griefing={} pvp={} fake_players={} fake_by_id={}",
        team.name,
        team.allies.len(),
        p.block_edit_mode.as_str(),
        p.block_interact_mode.as_str(),
        p.allow_explosions,
        p.allow_mob_griefing,
        p.allow_pvp,
        p.allow_all_fake_players,
        p.allow_fake_players_by_id,
    )
}
