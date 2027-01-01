//! Horizon port of FTB Chunks (`ftbchunks`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, tested in `tests/logic`).
//! Horizon host glue lives in `game.rs` and the `Hooks` impl below.

mod game;
pub mod rules;

use std::sync::Mutex;

use mod_api::*;
use rules::{
    ChunkManager, ChunkPos, DimChunkPos, ProtectionKind, WaypointKind, ZoneChange,
    TICKET_CONTROLLER_NAME,
};

struct State {
    manager: ChunkManager,
    controller: Option<TicketController>,
    tick_counter: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            manager: ChunkManager::default(),
            controller: None,
            tick_counter: 0,
        }
    }
}

/// FTB Chunks Horizon mod entrypoint.
#[derive(Default)]
pub struct Ftbchunks {
    state: Mutex<State>,
}

impl Ftbchunks {
    fn lock_state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn resolve_source_player(
        &self,
        host: &dyn Host,
        source: &CommandSource,
        command: &CommandInvocation,
    ) -> Option<(u128, String, String, [i32; 3])> {
        match source {
            CommandSource::Player { player, .. } => {
                let uuid = player.uuid();
                let name = player
                    .name(host)
                    .unwrap_or_else(|| format!("{uuid:08x}"));
                let (dim, pos) = game::player_dim_and_pos(host, *player).unwrap_or_else(|| {
                    (game::command_dim_str(host, command.dimension), command.position)
                });
                Some((uuid, name, dim, game::floor_block_pos(pos)))
            }
            _ => None,
        }
    }

    fn handle_command(
        &self,
        host: &mut dyn ServerHost,
        source: &CommandSource,
        command: &CommandInvocation,
    ) -> Flow {
        let lits: Vec<&str> = command.literals.iter().map(String::as_str).collect();
        if lits.first().copied() != Some("ftbchunks") {
            return Flow::Continue;
        }
        let now_secs = game::now_epoch_secs();

        match lits.as_slice() {
            ["ftbchunks", "claim"] => {
                let radius = game::arg_int(command, "radius_in_blocks").unwrap_or(0);
                let Some((uuid, name, dim, pos)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let (res, team_id, used, max) = {
                    let mut st = self.lock_state();
                    let now_ticks = st.tick_counter;
                    let tid = st.manager.ensure_player_team(uuid, &name, now_secs);
                    let res = st
                        .manager
                        .claim_radius(&tid, &dim, pos, radius, now_ticks, false);
                    let used = st.manager.claimed_count(&tid);
                    let max = st.manager.max_claim_chunks_for_team(&tid);
                    game::save_state(host, &mut st.manager);
                    (res, tid, used, max)
                };
                let _ = team_id;
                let msg = if res.changed.is_empty() {
                    let reason = res
                        .last_problem
                        .map(|p| p.message())
                        .unwrap_or("No chunks claimed.");
                    format!("Claimed 0 chunk(s): {reason} ({used}/{max})")
                } else {
                    format!(
                        "Claimed {} chunk(s) ({used}/{max} used).",
                        res.changed.len()
                    )
                };
                game::feedback(host, msg);
                Flow::Cancel
            }
            ["ftbchunks", "unclaim"] => {
                let radius = game::arg_int(command, "radius_in_blocks").unwrap_or(0);
                let Some((uuid, name, dim, pos)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let (res, unforced, tid, ctrl, used, max) = {
                    let mut st = self.lock_state();
                    let tid = st.manager.ensure_player_team(uuid, &name, now_secs);
                    let (res, unforced) = st.manager.unclaim_radius(&tid, &dim, pos, radius, false);
                    let used = st.manager.claimed_count(&tid);
                    let max = st.manager.max_claim_chunks_for_team(&tid);
                    game::save_state(host, &mut st.manager);
                    (res, unforced, tid, st.controller, used, max)
                };
                for p in &unforced {
                    game::apply_chunk_ticket(host, ctrl, &tid, p, false);
                }
                let msg = if res.changed.is_empty() {
                    let reason = res
                        .last_problem
                        .map(|p| p.message())
                        .unwrap_or("No chunks unclaimed.");
                    format!("Unclaimed 0 chunk(s): {reason} ({used}/{max})")
                } else {
                    format!(
                        "Unclaimed {} chunk(s) ({used}/{max} used).",
                        res.changed.len()
                    )
                };
                game::feedback(host, msg);
                Flow::Cancel
            }
            ["ftbchunks", "load"] => {
                let radius = game::arg_int(command, "radius_in_blocks").unwrap_or(0);
                let Some((uuid, name, dim, pos)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let (res, tid, ctrl, used, max, active) = {
                    let mut st = self.lock_state();
                    let now_ticks = st.tick_counter;
                    let tid = st.manager.ensure_player_team(uuid, &name, now_secs);
                    let res = st
                        .manager
                        .force_load_radius(&tid, &dim, pos, radius, now_ticks, false);
                    let used = st.manager.force_loaded_count(&tid);
                    let max = st.manager.max_force_load_chunks_for_team(&tid);
                    let active: Vec<(DimChunkPos, bool)> = res
                        .changed
                        .iter()
                        .filter_map(|p| {
                            st.manager
                                .claims
                                .get(p)
                                .map(|c| (p.clone(), st.manager.should_ticket_be_active(c)))
                        })
                        .collect();
                    game::save_state(host, &mut st.manager);
                    (res, tid, st.controller, used, max, active)
                };
                for (p, should_force) in active {
                    if should_force {
                        game::apply_chunk_ticket(host, ctrl, &tid, &p, true);
                    }
                }
                let msg = if res.changed.is_empty() {
                    let reason = res
                        .last_problem
                        .map(|p| p.message())
                        .unwrap_or("No chunks force-loaded.");
                    format!("Force-loaded 0 chunk(s): {reason} ({used}/{max})")
                } else {
                    format!(
                        "Force-loaded {} chunk(s) ({used}/{max} used).",
                        res.changed.len()
                    )
                };
                game::feedback(host, msg);
                Flow::Cancel
            }
            ["ftbchunks", "unload"] => {
                let radius = game::arg_int(command, "radius_in_blocks").unwrap_or(0);
                let Some((uuid, name, dim, pos)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let (res, tid, ctrl, used, max) = {
                    let mut st = self.lock_state();
                    let tid = st.manager.ensure_player_team(uuid, &name, now_secs);
                    let res = st.manager.unload_radius(&tid, &dim, pos, radius, false);
                    let used = st.manager.force_loaded_count(&tid);
                    let max = st.manager.max_force_load_chunks_for_team(&tid);
                    game::save_state(host, &mut st.manager);
                    (res, tid, st.controller, used, max)
                };
                for p in &res.changed {
                    game::apply_chunk_ticket(host, ctrl, &tid, p, false);
                }
                let msg = if res.changed.is_empty() {
                    let reason = res
                        .last_problem
                        .map(|p| p.message())
                        .unwrap_or("No chunks unloaded.");
                    format!("Unloaded 0 chunk(s): {reason} ({used}/{max})")
                } else {
                    format!(
                        "Unloaded {} chunk(s) ({used}/{max} used).",
                        res.changed.len()
                    )
                };
                game::feedback(host, msg);
                Flow::Cancel
            }
            ["ftbchunks", "unclaim_all"] => {
                let Some((uuid, name, _, _)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let (count, unforced, tid, ctrl) = {
                    let mut st = self.lock_state();
                    let tid = st.manager.ensure_player_team(uuid, &name, now_secs);
                    let (count, unforced) = st.manager.unclaim_all(&tid);
                    game::save_state(host, &mut st.manager);
                    (count, unforced, tid, st.controller)
                };
                for p in &unforced {
                    game::apply_chunk_ticket(host, ctrl, &tid, p, false);
                }
                game::feedback(host, format!("Unclaimed {count} chunk(s)."));
                Flow::Cancel
            }
            ["ftbchunks", "unload_all"] => {
                let Some((uuid, name, _, _)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let (unforced, tid, ctrl) = {
                    let mut st = self.lock_state();
                    let tid = st.manager.ensure_player_team(uuid, &name, now_secs);
                    let unforced = st.manager.unload_all(&tid);
                    game::save_state(host, &mut st.manager);
                    (unforced, tid, st.controller)
                };
                for p in &unforced {
                    game::apply_chunk_ticket(host, ctrl, &tid, p, false);
                }
                game::feedback(host, format!("Unloaded {} chunk(s).", unforced.len()));
                Flow::Cancel
            }
            ["ftbchunks", "info"] => {
                let (dim, cpos) = if let (Some(x), Some(z)) =
                    (game::arg_int(command, "x"), game::arg_int(command, "z"))
                {
                    (
                        game::command_dim_str(host, command.dimension),
                        ChunkPos::new(x, z),
                    )
                } else if let Some((_, _, dim, pos)) =
                    self.resolve_source_player(host, source, command)
                {
                    (dim, ChunkPos::from_block_pos(pos))
                } else {
                    (
                        game::command_dim_str(host, command.dimension),
                        ChunkPos::from_entity_pos(command.position),
                    )
                };
                let dpos = DimChunkPos::new(dim, cpos);
                let msg = {
                    let st = self.lock_state();
                    game::format_chunk_info(&st.manager, &dpos)
                };
                game::feedback(host, msg);
                Flow::Cancel
            }
            ["ftbchunks", "waypoint", "add"] => {
                let Some((uuid, _, player_dim, cur_pos)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let wp_name = game::arg_string(command, "name")
                    .unwrap_or("Waypoint")
                    .to_owned();
                let wp_pos = game::arg_block_pos(command, "pos").unwrap_or(cur_pos);
                let dim = game::arg_dimension(command, "dim")
                    .map(|l| game::level_dim_str(host, l))
                    .unwrap_or(player_dim);
                let id = {
                    let mut st = self.lock_state();
                    let id = st.manager.add_waypoint(
                        uuid,
                        &wp_name,
                        &dim,
                        wp_pos,
                        0x55FF55,
                        WaypointKind::Default,
                    );
                    game::save_state(host, &mut st.manager);
                    id
                };
                game::feedback(
                    host,
                    format!(
                        "Added waypoint #{id} '{wp_name}' at ({}, {}, {}) in {dim}.",
                        wp_pos[0], wp_pos[1], wp_pos[2]
                    ),
                );
                Flow::Cancel
            }
            ["ftbchunks", "waypoint", "share"] => {
                let Some((uuid, name, _, _)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let id = game::arg_int(command, "id").unwrap_or(0).max(0) as u64;
                let Some(target) = game::arg_player(command, "target") else {
                    game::feedback(host, "Target player not found.");
                    return Flow::Cancel;
                };
                let target_uuid = target.uuid();
                let target_name = target
                    .name(host)
                    .unwrap_or_else(|| format!("{target_uuid:08x}"));
                let (shared, wp_name) = {
                    let mut st = self.lock_state();
                    let ok = st.manager.share_waypoint(uuid, id, target_uuid);
                    let wname = st
                        .manager
                        .waypoints
                        .get(&id)
                        .map(|w| w.name.clone())
                        .unwrap_or_default();
                    if ok {
                        game::save_state(host, &mut st.manager);
                    }
                    (ok, wname)
                };
                if shared {
                    game::feedback(host, format!("Shared waypoint #{id} '{wp_name}' with {target_name}."));
                    game::tell(
                        host,
                        target_uuid,
                        format!("{name} shared waypoint '{wp_name}' (#{id}) with you."),
                    );
                } else {
                    game::feedback(host, format!("Could not share waypoint #{id} with {target_name}."));
                }
                Flow::Cancel
            }
            ["ftbchunks", "waypoint", "list"] => {
                let Some((uuid, _, _, _)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let msg = {
                    let st = self.lock_state();
                    let wps = st.manager.list_waypoints(uuid);
                    if wps.is_empty() {
                        "No waypoints saved.".to_owned()
                    } else {
                        wps.iter()
                            .map(|w| {
                                format!(
                                    "#{id} {name} [{dim}] ({x}, {y}, {z})",
                                    id = w.id,
                                    name = w.name,
                                    dim = w.dimension,
                                    x = w.pos[0],
                                    y = w.pos[1],
                                    z = w.pos[2]
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                };
                game::feedback(host, msg);
                Flow::Cancel
            }
            ["ftbchunks", "waypoint", "remove"] => {
                let Some((uuid, _, _, _)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let id = game::arg_int(command, "id").unwrap_or(0).max(0) as u64;
                let removed = {
                    let mut st = self.lock_state();
                    let ok = st.manager.remove_waypoint(uuid, id);
                    if ok {
                        game::save_state(host, &mut st.manager);
                    }
                    ok
                };
                if removed {
                    game::feedback(host, format!("Removed waypoint #{id}."));
                } else {
                    game::feedback(host, format!("Waypoint #{id} not found."));
                }
                Flow::Cancel
            }
            ["ftbchunks", "ally", "add"] => {
                let Some((uuid, name, _, _)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let Some(target) = game::arg_player(command, "target") else {
                    game::feedback(host, "Target player not found.");
                    return Flow::Cancel;
                };
                let target_uuid = target.uuid();
                let target_name = target
                    .name(host)
                    .unwrap_or_else(|| format!("{target_uuid:08x}"));
                let added = {
                    let mut st = self.lock_state();
                    let ok = st.manager.add_ally(uuid, &name, target_uuid, now_secs);
                    game::save_state(host, &mut st.manager);
                    ok
                };
                let msg = if added {
                    format!("Added {target_name} as an ally.")
                } else {
                    format!("{target_name} is already an ally.")
                };
                game::feedback(host, msg);
                Flow::Cancel
            }
            ["ftbchunks", "ally", "remove"] => {
                let Some((uuid, _, _, _)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let Some(target) = game::arg_player(command, "target") else {
                    game::feedback(host, "Target player not found.");
                    return Flow::Cancel;
                };
                let target_uuid = target.uuid();
                let target_name = target
                    .name(host)
                    .unwrap_or_else(|| format!("{target_uuid:08x}"));
                let removed = {
                    let mut st = self.lock_state();
                    let ok = st.manager.remove_ally(uuid, target_uuid);
                    game::save_state(host, &mut st.manager);
                    ok
                };
                let msg = if removed {
                    format!("Removed {target_name} from allies.")
                } else {
                    format!("{target_name} was not an ally.")
                };
                game::feedback(host, msg);
                Flow::Cancel
            }
            ["ftbchunks", "team", "info"] => {
                let Some((uuid, name, _, _)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let msg = {
                    let mut st = self.lock_state();
                    let tid = st.manager.ensure_player_team(uuid, &name, now_secs);
                    game::format_team_info(&st.manager, &tid)
                };
                game::feedback(host, msg);
                Flow::Cancel
            }
            ["ftbchunks", "team", "property"] => {
                let Some((uuid, name, _, _)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let key = game::arg_string(command, "key").unwrap_or("").to_owned();
                let value = game::arg_string(command, "value").unwrap_or("").to_owned();
                let result = {
                    let mut st = self.lock_state();
                    let tid = st.manager.ensure_player_team(uuid, &name, now_secs);
                    let r = st.manager.set_team_property(&tid, &key, &value);
                    if r.is_ok() {
                        game::save_state(host, &mut st.manager);
                    }
                    r
                };
                match result {
                    Ok(()) => game::feedback(host, format!("Set team property '{key}' = '{value}'.")),
                    Err(err) => game::feedback(host, format!("Invalid property update: {err}")),
                }
                Flow::Cancel
            }
            ["ftbchunks", "admin", "bypass_protection"] => {
                let Some((uuid, _, _, _)) = self.resolve_source_player(host, source, command) else {
                    game::feedback(host, "This command must be run by a player.");
                    return Flow::Cancel;
                };
                let enabled = {
                    let mut st = self.lock_state();
                    let enabled = st.manager.toggle_bypass_protection(uuid);
                    game::save_state(host, &mut st.manager);
                    enabled
                };
                game::feedback(
                    host,
                    format!(
                        "Bypass protection: {}.",
                        if enabled { "enabled" } else { "disabled" }
                    ),
                );
                Flow::Cancel
            }
            ["ftbchunks", "admin", "extra_claim_chunks", "get"] => {
                let Some(target) = game::arg_player(command, "target") else {
                    game::feedback(host, "Target player not found.");
                    return Flow::Cancel;
                };
                let name = target
                    .name(host)
                    .unwrap_or_else(|| format!("{:08x}", target.uuid()));
                let val = self.lock_state().manager.extra_claim_chunks(target.uuid());
                game::feedback(host, format!("{name} extra claim chunks: {val}."));
                Flow::Cancel
            }
            ["ftbchunks", "admin", "extra_claim_chunks", "set"] => {
                let Some(target) = game::arg_player(command, "target") else {
                    game::feedback(host, "Target player not found.");
                    return Flow::Cancel;
                };
                let num = game::arg_int(command, "number").unwrap_or(0).max(0);
                let name = target
                    .name(host)
                    .unwrap_or_else(|| format!("{:08x}", target.uuid()));
                {
                    let mut st = self.lock_state();
                    st.manager.set_extra_claim_chunks(target.uuid(), num);
                    game::save_state(host, &mut st.manager);
                }
                game::feedback(host, format!("Set {name} extra claim chunks to {num}."));
                Flow::Cancel
            }
            ["ftbchunks", "admin", "extra_claim_chunks", "add"] => {
                let Some(target) = game::arg_player(command, "target") else {
                    game::feedback(host, "Target player not found.");
                    return Flow::Cancel;
                };
                let delta = game::arg_int(command, "number").unwrap_or(0);
                let name = target
                    .name(host)
                    .unwrap_or_else(|| format!("{:08x}", target.uuid()));
                let next = {
                    let mut st = self.lock_state();
                    let v = st.manager.add_extra_claim_chunks(target.uuid(), delta);
                    game::save_state(host, &mut st.manager);
                    v
                };
                game::feedback(host, format!("{name} extra claim chunks: {next}."));
                Flow::Cancel
            }
            ["ftbchunks", "admin", "extra_force_load_chunks", "get"] => {
                let Some(target) = game::arg_player(command, "target") else {
                    game::feedback(host, "Target player not found.");
                    return Flow::Cancel;
                };
                let name = target
                    .name(host)
                    .unwrap_or_else(|| format!("{:08x}", target.uuid()));
                let val = self
                    .lock_state()
                    .manager
                    .extra_force_load_chunks(target.uuid());
                game::feedback(host, format!("{name} extra force-load chunks: {val}."));
                Flow::Cancel
            }
            ["ftbchunks", "admin", "extra_force_load_chunks", "set"] => {
                let Some(target) = game::arg_player(command, "target") else {
                    game::feedback(host, "Target player not found.");
                    return Flow::Cancel;
                };
                let num = game::arg_int(command, "number").unwrap_or(0).max(0);
                let name = target
                    .name(host)
                    .unwrap_or_else(|| format!("{:08x}", target.uuid()));
                {
                    let mut st = self.lock_state();
                    st.manager.set_extra_force_load_chunks(target.uuid(), num);
                    game::save_state(host, &mut st.manager);
                }
                game::feedback(
                    host,
                    format!("Set {name} extra force-load chunks to {num}."),
                );
                Flow::Cancel
            }
            ["ftbchunks", "admin", "extra_force_load_chunks", "add"] => {
                let Some(target) = game::arg_player(command, "target") else {
                    game::feedback(host, "Target player not found.");
                    return Flow::Cancel;
                };
                let delta = game::arg_int(command, "number").unwrap_or(0);
                let name = target
                    .name(host)
                    .unwrap_or_else(|| format!("{:08x}", target.uuid()));
                let next = {
                    let mut st = self.lock_state();
                    let v = st.manager.add_extra_force_load_chunks(target.uuid(), delta);
                    game::save_state(host, &mut st.manager);
                    v
                };
                game::feedback(host, format!("{name} extra force-load chunks: {next}."));
                Flow::Cancel
            }
            ["ftbchunks", "admin", "claim_as"] => {
                let Some(target) = game::arg_player(command, "target") else {
                    game::feedback(host, "Target player not found.");
                    return Flow::Cancel;
                };
                let radius = game::arg_int(command, "radius_in_blocks").unwrap_or(0);
                let target_uuid = target.uuid();
                let target_name = target
                    .name(host)
                    .unwrap_or_else(|| format!("{target_uuid:08x}"));
                let (dim, pos) = game::player_dim_and_pos(host, target).unwrap_or_else(|| {
                    (game::command_dim_str(host, command.dimension), command.position)
                });
                let block_pos = game::floor_block_pos(pos);
                let res = {
                    let mut st = self.lock_state();
                    let now_ticks = st.tick_counter;
                    let tid = st.manager.ensure_player_team(target_uuid, &target_name, now_secs);
                    let res = st
                        .manager
                        .claim_radius(&tid, &dim, block_pos, radius, now_ticks, true);
                    game::save_state(host, &mut st.manager);
                    res
                };
                game::feedback(
                    host,
                    format!("Claimed {} chunk(s) for {target_name}.", res.changed.len()),
                );
                Flow::Cancel
            }
            ["ftbchunks", "admin", "unclaim_as"] => {
                let Some(target) = game::arg_player(command, "target") else {
                    game::feedback(host, "Target player not found.");
                    return Flow::Cancel;
                };
                let radius = game::arg_int(command, "radius_in_blocks").unwrap_or(0);
                let target_uuid = target.uuid();
                let target_name = target
                    .name(host)
                    .unwrap_or_else(|| format!("{target_uuid:08x}"));
                let (dim, pos) = game::player_dim_and_pos(host, target).unwrap_or_else(|| {
                    (game::command_dim_str(host, command.dimension), command.position)
                });
                let block_pos = game::floor_block_pos(pos);
                let (res, unforced, tid, ctrl) = {
                    let mut st = self.lock_state();
                    let tid = st.manager.ensure_player_team(target_uuid, &target_name, now_secs);
                    let (res, unforced) = st
                        .manager
                        .unclaim_radius(&tid, &dim, block_pos, radius, false);
                    game::save_state(host, &mut st.manager);
                    (res, unforced, tid, st.controller)
                };
                for p in &unforced {
                    game::apply_chunk_ticket(host, ctrl, &tid, p, false);
                }
                game::feedback(
                    host,
                    format!("Unclaimed {} chunk(s) for {target_name}.", res.changed.len()),
                );
                Flow::Cancel
            }
            ["ftbchunks", "admin", "unclaim_everything"] => {
                let (count, targets, ctrl) = {
                    let mut st = self.lock_state();
                    let targets = st.manager.all_force_loaded();
                    let (count, _unforced) = st.manager.unclaim_everything();
                    game::save_state(host, &mut st.manager);
                    (count, targets, st.controller)
                };
                for (tid, p) in &targets {
                    game::apply_chunk_ticket(host, ctrl, tid, p, false);
                }
                game::feedback(host, format!("Unclaimed all {count} chunk(s)."));
                Flow::Cancel
            }
            ["ftbchunks", "admin", "unclaim_dimension"] => {
                let dim = game::arg_dimension(command, "dim")
                    .map(|l| game::level_dim_str(host, l))
                    .unwrap_or_else(|| game::command_dim_str(host, command.dimension));
                let (count, targets, ctrl) = {
                    let mut st = self.lock_state();
                    let targets = st.manager.force_loaded_in_dimension(&dim);
                    let (count, _unforced) = st.manager.unclaim_dimension(&dim);
                    game::save_state(host, &mut st.manager);
                    (count, targets, st.controller)
                };
                for (tid, p) in &targets {
                    game::apply_chunk_ticket(host, ctrl, tid, p, false);
                }
                game::feedback(host, format!("Unclaimed {count} chunk(s) in {dim}."));
                Flow::Cancel
            }
            ["ftbchunks", "admin", "view_loaded_chunks"] => {
                let msg = {
                    let st = self.lock_state();
                    let loaded = st.manager.all_force_loaded();
                    if loaded.is_empty() {
                        "Chunks Loaded: 0.".to_owned()
                    } else {
                        let sample: Vec<String> = loaded
                            .iter()
                            .take(10)
                            .map(|(_, p)| format!("{} ({}, {})", p.dimension, p.x, p.z))
                            .collect();
                        format!("Chunks Loaded: {}. {}", loaded.len(), sample.join(", "))
                    }
                };
                game::feedback(host, msg);
                Flow::Cancel
            }
            ["ftbchunks", "admin", "unload_everything"] => {
                let (count, targets, ctrl) = {
                    let mut st = self.lock_state();
                    let targets: Vec<(String, DimChunkPos)> = st
                        .manager
                        .claims
                        .values()
                        .filter(|c| c.is_force_loaded())
                        .map(|c| (c.team_id.clone(), c.pos.clone()))
                        .collect();
                    let unloaded = st.manager.unload_everything();
                    game::save_state(host, &mut st.manager);
                    (unloaded.len(), targets, st.controller)
                };
                for (tid, p) in &targets {
                    game::apply_chunk_ticket(host, ctrl, tid, p, false);
                }
                game::feedback(host, format!("Unloaded all {count} force-loaded chunk(s)."));
                Flow::Cancel
            }
            ["ftbchunks", "admin", "info"] => {
                let msg = {
                    let st = self.lock_state();
                    let total = st.manager.claims.len();
                    let loaded = st
                        .manager
                        .claims
                        .values()
                        .filter(|c| c.is_force_loaded())
                        .count();
                    let teams = st.manager.teams.len();
                    let wps = st.manager.waypoints.len();
                    format!(
                        "FTB Chunks: {total} claimed, {loaded} force-loaded, {teams} teams, {wps} waypoints."
                    )
                };
                game::feedback(host, msg);
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    fn check_player_block_action(
        &self,
        host: &dyn Host,
        player: u128,
        dimension: &str,
        pos: [i32; 3],
        kind: ProtectionKind,
        target_id: Option<&str>,
    ) -> bool {
        let _ = host;
        self.lock_state()
            .manager
            .check_player_protection(player, dimension, pos, kind, target_id)
            .should_prevent()
    }
}

#[mod_api::horizon_mod]
impl Hooks for Ftbchunks {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let ctrl = r.register_ticket_controller(TICKET_CONTROLLER_NAME, true);
        self.lock_state().controller = Some(ctrl);
    }

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        let (snapshot, ctrl) = {
            let mut st = self.lock_state();
            game::load_state(host, &mut st.manager);
            (st.manager.clone(), st.controller)
        };
        game::sync_all_tickets(host, ctrl, &snapshot);
    }

    fn server_stopped(&self, host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        let mut st = self.lock_state();
        game::save_state(host, &mut st.manager);
    }

    fn level_save(&self, host: &mut dyn ServerHost, _event: &mut LevelSaveEvent<'_>) {
        let mut st = self.lock_state();
        game::save_state(host, &mut st.manager);
    }

    fn validate_tickets(&self, _host: &mut dyn ServerHost, event: &mut ValidateTicketsEvent<'_>) {
        let st = self.lock_state();
        let entity_tickets = event.validation.entity_tickets();
        for (owner_uuid, set) in entity_tickets {
            let team_id = format!("{owner_uuid:032x}");
            for chunk in set
                .non_natural_spawning
                .iter()
                .chain(set.natural_spawning.iter())
            {
                let dpos = DimChunkPos::new(event.dimension, ChunkPos::new(chunk[0], chunk[1]));
                let keep = st.manager.claims.get(&dpos).is_some_and(|c| {
                    c.team_id == team_id && c.is_force_loaded()
                });
                if !keep {
                    event.validation.remove_entity_ticket(owner_uuid, *chunk, false);
                    event.validation.remove_entity_ticket(owner_uuid, *chunk, true);
                }
            }
        }
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        let now_secs = game::now_epoch_secs();
        let (tid, snapshot, ctrl) = {
            let mut st = self.lock_state();
            let tid = st
                .manager
                .ensure_player_team(event.player, event.name, now_secs);
            st.manager.online_players.insert(event.player);
            (tid, st.manager.clone(), st.controller)
        };
        game::sync_team_tickets(host, ctrl, &snapshot, &tid);
    }

    fn player_logged_out(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        let now_secs = game::now_epoch_secs();
        let (tid_opt, snapshot, ctrl) = {
            let mut st = self.lock_state();
            st.manager.touch_team_login(event.player, now_secs);
            st.manager.online_players.remove(&event.player);
            let tid = st
                .manager
                .team_id_for_player(event.player)
                .map(str::to_owned);
            game::save_state(host, &mut st.manager);
            (tid, st.manager.clone(), st.controller)
        };
        if let Some(tid) = tid_opt {
            game::sync_team_tickets(host, ctrl, &snapshot, &tid);
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(
            event.phase,
            ServerTickPhase::ServerTickEnd {
                world_running: true
            }
        ) {
            return;
        }
        let tick = {
            let mut st = self.lock_state();
            st.tick_counter = st.tick_counter.saturating_add(1);
            st.tick_counter
        };

        // Check player zone enter/leave notifications once per second (20 ticks).
        if tick % 20 == 0 {
            let online: Vec<u128> = self
                .lock_state()
                .manager
                .online_players
                .iter()
                .copied()
                .collect();
            let mut notices: Vec<(u128, ZoneChange)> = Vec::new();
            for uuid in online {
                let Some(player) = host.player(uuid) else {
                    continue;
                };
                let Some((dim, pos)) = game::player_dim_and_pos(host, player) else {
                    continue;
                };
                if let Some(change) = self
                    .lock_state()
                    .manager
                    .check_player_zone_change(uuid, &dim, pos)
                {
                    notices.push((uuid, change));
                }
            }
            for (uuid, change) in notices {
                let msg = match change {
                    ZoneChange::Wilderness => "Wilderness".to_owned(),
                    ZoneChange::Claimed { team_name, .. } => format!("{team_name}'s Claim"),
                };
                game::action_bar(host, uuid, msg);
            }
        }

        // Expire idle claims & autosave dirty state once per minute (1200 ticks).
        if tick % 1200 == 0 {
            let now_secs = game::now_epoch_secs();
            let (unforced, ctrl) = {
                let mut st = self.lock_state();
                let (_unclaimed, unforced) = st.manager.expire_idle_claims_with_owners(now_secs);
                game::save_state(host, &mut st.manager);
                (unforced, st.controller)
            };
            for (tid, p) in &unforced {
                game::apply_chunk_ticket(host, ctrl, tid, p, false);
            }
        }
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        let cmds = [
            Command::new("ftbchunks claim"),
            Command::new("ftbchunks claim <radius_in_blocks:integer>"),
            Command::new("ftbchunks unclaim"),
            Command::new("ftbchunks unclaim <radius_in_blocks:integer>"),
            Command::new("ftbchunks load"),
            Command::new("ftbchunks load <radius_in_blocks:integer>"),
            Command::new("ftbchunks unload"),
            Command::new("ftbchunks unload <radius_in_blocks:integer>"),
            Command::new("ftbchunks unclaim_all"),
            Command::new("ftbchunks unload_all"),
            Command::new("ftbchunks info"),
            Command::new("ftbchunks info <x:integer> <z:integer>"),
            Command::new("ftbchunks waypoint add <name:string>"),
            Command::new("ftbchunks waypoint add <name:string> <pos:block_pos>"),
            Command::new("ftbchunks waypoint add <name:string> <pos:block_pos> <dim:dimension>"),
            Command::new("ftbchunks waypoint list"),
            Command::new("ftbchunks waypoint remove <id:integer>"),
            Command::new("ftbchunks waypoint share <id:integer> <target:player>"),
            Command::new("ftbchunks ally add <target:player>"),
            Command::new("ftbchunks ally remove <target:player>"),
            Command::new("ftbchunks team info"),
            Command::new("ftbchunks team property <key:word> <value:word>"),
            Command::op("ftbchunks admin bypass_protection", 2),
            Command::op("ftbchunks admin extra_claim_chunks <target:player> get", 2),
            Command::op(
                "ftbchunks admin extra_claim_chunks <target:player> set <number:integer>",
                2,
            ),
            Command::op(
                "ftbchunks admin extra_claim_chunks <target:player> add <number:integer>",
                2,
            ),
            Command::op(
                "ftbchunks admin extra_force_load_chunks <target:player> get",
                2,
            ),
            Command::op(
                "ftbchunks admin extra_force_load_chunks <target:player> set <number:integer>",
                2,
            ),
            Command::op(
                "ftbchunks admin extra_force_load_chunks <target:player> add <number:integer>",
                2,
            ),
            Command::op("ftbchunks admin claim_as <target:player>", 2),
            Command::op(
                "ftbchunks admin claim_as <target:player> <radius_in_blocks:integer>",
                2,
            ),
            Command::op("ftbchunks admin unclaim_as <target:player>", 2),
            Command::op(
                "ftbchunks admin unclaim_as <target:player> <radius_in_blocks:integer>",
                2,
            ),
            Command::op("ftbchunks admin unclaim_everything", 2),
            Command::op("ftbchunks admin unclaim_dimension", 2),
            Command::op("ftbchunks admin unclaim_dimension <dim:dimension>", 2),
            Command::op("ftbchunks admin unload_everything", 2),
            Command::op("ftbchunks admin view_loaded_chunks", 2),
            Command::op("ftbchunks admin info", 2),
        ];
        event.commands.extend(cmds);
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        self.handle_command(host, event.source, event.command)
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        let dim = game::current_dimension(host);
        let block_id = game::block_id_of(host, event.state);
        if self.check_player_block_action(
            host,
            player.uuid(),
            dim,
            event.pos,
            ProtectionKind::EditBlock,
            block_id.as_deref(),
        ) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        let dim = game::current_dimension(host);
        let block_id = game::block_id_of(host, event.state);
        if self.check_player_block_action(
            host,
            player.uuid(),
            dim,
            event.pos,
            ProtectionKind::EditBlock,
            block_id.as_deref(),
        ) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        let dim = game::current_dimension(host);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(placer) = event.placer else {
            return Flow::Continue;
        };
        let kind = placer.kind(host);
        if let Some(player) = host.acting_player() {
            let block_id = game::block_id_of(host, event.state);
            if self.check_player_block_action(
                host,
                player.uuid(),
                dim,
                pos,
                ProtectionKind::EditBlock,
                block_id.as_deref(),
            ) {
                return Flow::Cancel;
            }
            return Flow::Continue;
        }
        if let Some(k) = kind {
            let kind_id = k.id(host);
            if !self.lock_state().manager.can_mob_grief(dim, pos, &kind_id) {
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }

    fn right_click_block(
        &self,
        host: HostSide,
        event: &mut RightClickBlockEvent<'_>,
    ) -> Flow {
        let HostSide::Server(server) = host else {
            return Flow::Continue;
        };
        let dim = game::dim_key_str(event.click.dimension);
        let pos = event.click.pos;
        let player = event.click.player;
        let block_id = server
            .level(dim)
            .and_then(|l| l.block_state(server, pos))
            .and_then(|s| game::block_id_of(server, s));
        let st = self.lock_state();
        let block_denied = st
            .manager
            .check_player_protection(
                player,
                dim,
                pos,
                ProtectionKind::InteractBlock,
                block_id.as_deref(),
            )
            .should_prevent();
        let item_denied =
            game::should_block_item_use(server, &st.manager, player, dim, pos, event.click.stack);
        if block_denied {
            *event.use_block = TriState::False;
        }
        if item_denied {
            *event.use_item = TriState::False;
        }
        if block_denied && (item_denied || event.click.stack.is_none()) {
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn right_click_item(
        &self,
        host: HostSide,
        event: &mut RightClickItemEvent<'_>,
    ) -> Flow {
        let HostSide::Server(server) = host else {
            return Flow::Continue;
        };
        let dim = game::dim_key_str(event.click.dimension);
        let pos = event.click.pos;
        let player = event.click.player;
        let item_denied = game::should_block_item_use(
            server,
            &self.lock_state().manager,
            player,
            dim,
            pos,
            Some(event.click.stack),
        );
        if item_denied {
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn entity_interact(
        &self,
        host: HostSide,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        let Some(player) = server.acting_player() else {
            return None;
        };
        let pos = server
            .entity(event.entity.max(0) as u32)
            .and_then(|e| e.position(server))
            .map(game::floor_block_pos)
            .or_else(|| player.entity().position(server).map(game::floor_block_pos))?;
        if self
            .lock_state()
            .manager
            .check_player_protection(
                player.uuid(),
                event.dimension,
                pos,
                ProtectionKind::InteractEntity,
                Some(event.kind),
            )
            .should_prevent()
        {
            return Some(InteractionResult::Fail);
        }
        None
    }

    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        let pos = game::floor_block_pos(event.pos);
        let st = self.lock_state();
        if event.kind == "minecraft:player" {
            let (attacker_dim, attacker_pos) = game::player_dim_and_pos(host, player)
                .map(|(d, p)| (d, game::floor_block_pos(p)))
                .unwrap_or_else(|| (event.dimension.to_owned(), pos));
            if let Some(target_uuid) = host
                .entity(event.entity.max(0) as u32)
                .and_then(|e| e.uuid(host))
                && !st.manager.can_pvp_between(
                    &attacker_dim,
                    attacker_pos,
                    event.dimension,
                    pos,
                    player.uuid(),
                    target_uuid,
                )
            {
                return Flow::Cancel;
            }
            return Flow::Continue;
        }
        if st
            .manager
            .check_player_protection(
                player.uuid(),
                event.dimension,
                pos,
                ProtectionKind::AttackNonlivingEntity,
                Some(event.kind),
            )
            .should_prevent()
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn hanging_break(&self, _host: &mut dyn ServerHost, event: &mut HangingBreakEvent<'_>) -> Flow {
        let Some(player) = event.player else {
            return Flow::Continue;
        };
        if self
            .lock_state()
            .manager
            .check_player_protection(
                player,
                event.dimension,
                event.pos,
                ProtectionKind::AttackNonlivingEntity,
                Some(event.kind),
            )
            .should_prevent()
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn hanging_place(&self, host: &mut dyn ServerHost, event: &mut HangingPlaceEvent<'_>) -> Flow {
        let dim = game::current_dimension(host);
        if self
            .lock_state()
            .manager
            .check_player_protection(
                event.player,
                dim,
                event.pos,
                ProtectionKind::EditBlock,
                Some(event.kind),
            )
            .should_prevent()
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn armor_stand_manipulate(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ArmorStandManipulateEvent<'_>,
    ) -> Flow {
        let dim = game::current_dimension(host);
        let pos = host
            .entity(event.stand_id.max(0) as u32)
            .and_then(|e| e.position(host))
            .map(game::floor_block_pos)
            .or_else(|| {
                host.player(event.player)
                    .and_then(|p| p.entity().position(host))
                    .map(game::floor_block_pos)
            });
        let Some(pos) = pos else {
            return Flow::Continue;
        };
        if self
            .lock_state()
            .manager
            .check_player_protection(
                event.player,
                dim,
                pos,
                ProtectionKind::InteractEntity,
                Some("minecraft:armor_stand"),
            )
            .should_prevent()
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn fill_bucket(&self, host: &mut dyn ServerHost, event: &mut FillBucketEvent<'_>) -> Flow {
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        let dim = game::current_dimension(host);
        let item_id = event.stack.item().id(host);
        if self
            .lock_state()
            .manager
            .check_player_protection(
                player.uuid(),
                dim,
                event.pos,
                ProtectionKind::EditFluid,
                Some(item_id.as_str()),
            )
            .should_prevent()
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn bucket_empty(&self, host: &mut dyn ServerHost, event: &mut BucketEmptyEvent<'_>) -> Flow {
        let dim = game::current_dimension(host);
        if self
            .lock_state()
            .manager
            .check_player_protection(
                event.player,
                dim,
                event.pos,
                ProtectionKind::EditFluid,
                Some(event.fluid),
            )
            .should_prevent()
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn explosion_detonate(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut ExplosionDetonateEvent<'_>,
    ) {
        let st = self.lock_state();
        event
            .blocks
            .retain(|pos| st.manager.can_explosion_affect(event.dimension, *pos, None));
    }

    fn piston_pre(&self, _level: &dyn LevelHost, event: &mut PistonPreEvent<'_>) -> Flow {
        let dim = game::dim_key_str(event.dimension);
        let push: Vec<[i32; 3]> = event.push.iter().map(|p| [p.x, p.y, p.z]).collect();
        let destroy: Vec<[i32; 3]> = event.destroy.iter().map(|p| [p.x, p.y, p.z]).collect();
        if !self.lock_state().manager.can_piston_move(
            dim,
            [event.piston.x, event.piston.y, event.piston.z],
            &push,
            &destroy,
        ) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn block_spread(&self, _level: &dyn LevelHost, event: &mut BlockSpreadEvent<'_>) -> Flow {
        let dim = game::dim_key_str(event.dimension);
        let is_fire = event.kind.contains("fire");
        if !self.lock_state().manager.can_block_spread(
            dim,
            [event.from.x, event.from.y, event.from.z],
            [event.to.x, event.to.y, event.to.z],
            is_fire,
        ) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn block_burn(&self, _level: &dyn LevelHost, event: &mut BlockBurnEvent) -> Flow {
        let dim = game::dim_key_str(event.dimension);
        if !self
            .lock_state()
            .manager
            .can_fire_affect(dim, [event.pos.x, event.pos.y, event.pos.z], None)
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn block_ignite(&self, _level: &dyn LevelHost, event: &mut BlockIgniteEvent<'_>) -> Flow {
        let dim = game::dim_key_str(event.dimension);
        if !self.lock_state().manager.can_fire_affect(
            dim,
            [event.pos.x, event.pos.y, event.pos.z],
            event.player,
        ) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn entity_mob_griefing(&self, host: &dyn Host, event: &mut EntityMobGriefingEvent) {
        if !event.can_grief {
            return;
        }
        let Some(pos) = event.entity.position(host).map(game::floor_block_pos) else {
            return;
        };
        let dim = game::current_dimension(host);
        let kind = event
            .entity
            .kind(host)
            .map(|k| k.id(host))
            .unwrap_or_default();
        if !self.lock_state().manager.can_mob_grief(dim, pos, &kind) {
            event.can_grief = false;
        }
    }

    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        if event.kind != "minecraft:player" {
            return Flow::Continue;
        }
        let Some(entity) = host.entity(event.entity) else {
            return Flow::Continue;
        };
        let Some(uuid) = entity.uuid(host) else {
            return Flow::Continue;
        };
        let dim = game::current_dimension(host).to_owned();
        let pos = entity
            .position(host)
            .map(game::floor_block_pos)
            .unwrap_or([0, 0, 0]);
        let id = {
            let mut st = self.lock_state();
            let id = st.manager.record_death_waypoint(uuid, &dim, pos);
            game::save_state(host, &mut st.manager);
            id
        };
        game::tell(
            host,
            uuid,
            format!(
                "Death waypoint #{id} saved at ({}, {}, {}) in {dim}.",
                pos[0], pos[1], pos[2]
            ),
        );
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::PlayersHost;
    use mod_api::testing::{self, FakeHost};

    const ALICE: u128 = 0x1111_2222_3333_4444_5555_6666_7777_8888;
    const BOB: u128 = 0xaaaa_bbbb_cccc_dddd_eeee_ffff_0000_1111;

    struct DummyLevelHost;
    impl LevelHost for DummyLevelHost {}

    fn join_player(host: &mut FakeHost, uuid: u128, entity: u32) -> PlayerRef {
        host.join(uuid, entity);
        host.player(uuid).unwrap()
    }

    fn run_cmd(
        mod_inst: &Ftbchunks,
        host: &mut FakeHost,
        source: &CommandSource,
        literals: &[&str],
        args: Vec<CommandArgument>,
    ) -> Flow {
        let cmd = CommandInvocation::new(
            literals.iter().map(|s| (*s).to_owned()).collect(),
            args,
            DimensionKey::OVERWORLD,
            [8.0, 64.0, 8.0],
        );
        let mut event = RunModCommandEvent {
            source,
            command: &cmd,
            cancelled: false,
        };
        mod_inst.run_mod_command(host, &mut event)
    }

    fn with_world_test(f: impl FnOnce()) {
        let entries = vec![ModEntry::new("ftbchunks", Box::new(Ftbchunks::default()))];
        testing::with_mods(entries.into(), || {
            let _world =
                mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
            f();
        });
    }

    #[test]
    fn registers_commands_and_ticket_controller() {
        let mod_inst = Ftbchunks::default();
        with_world_test(|| {
            let mut host = FakeHost::new();
            let mut commands = Vec::new();
            let mut event = RegisterCommandsEvent {
                commands: &mut commands,
            };
            mod_inst.register_commands(&mut host, &mut event);
            assert!(commands.len() >= 30, "expected full command tree, got {}", commands.len());
            assert!(commands.iter().any(|c| c.usage == "ftbchunks claim"));
            assert!(commands.iter().any(|c| c.usage == "ftbchunks claim <radius_in_blocks:integer>"));
            assert!(commands.iter().any(|c| c.usage == "ftbchunks waypoint share <id:integer> <target:player>"));
            assert!(commands.iter().any(|c| c.usage == "ftbchunks team info"));
            assert!(commands.iter().any(|c| c.usage == "ftbchunks admin bypass_protection" && c.level == 2));
            assert!(commands.iter().any(|c| c.usage == "ftbchunks admin claim_as <target:player>" && c.level == 2));
            assert!(commands.iter().any(|c| c.usage == "ftbchunks admin unclaim_as <target:player>" && c.level == 2));
            assert!(commands.iter().any(|c| c.usage == "ftbchunks admin unclaim_dimension" && c.level == 2));
            assert!(commands.iter().any(|c| c.usage == "ftbchunks admin unclaim_dimension <dim:dimension>"));
            assert!(commands.iter().any(|c| c.usage == "ftbchunks admin view_loaded_chunks" && c.level == 2));
        });
    }

    #[test]
    fn claim_load_info_waypoint_unclaim_flow() {
        with_world_test(|| {
            let mod_inst = Ftbchunks::default();
            let mut host = FakeHost::new();
            let alice = join_player(&mut host, ALICE, 1);
            let source = CommandSource::Player {
                player: alice,
                permission: PermissionLevel::All,
            };

            assert_eq!(
                run_cmd(&mod_inst, &mut host, &source, &["ftbchunks", "claim"], vec![]),
                Flow::Cancel
            );
            assert_eq!(
                mod_inst.lock_state().manager.claims.len(),
                1
            );

            assert_eq!(
                run_cmd(&mod_inst, &mut host, &source, &["ftbchunks", "load"], vec![]),
                Flow::Cancel
            );
            let claimed = mod_inst
                .lock_state()
                .manager
                .claims
                .values()
                .next()
                .cloned()
                .unwrap();
            assert!(claimed.is_force_loaded());

            assert_eq!(
                run_cmd(&mod_inst, &mut host, &source, &["ftbchunks", "info"], vec![]),
                Flow::Cancel
            );

            assert_eq!(
                run_cmd(
                    &mod_inst,
                    &mut host,
                    &source,
                    &["ftbchunks", "waypoint", "add"],
                    vec![CommandArgument::new(
                        "name".to_owned(),
                        CommandArgumentValue::String("Home".to_owned()),
                    )],
                ),
                Flow::Cancel
            );
            assert_eq!(mod_inst.lock_state().manager.list_waypoints(ALICE).len(), 1);

            assert_eq!(
                run_cmd(&mod_inst, &mut host, &source, &["ftbchunks", "unload"], vec![]),
                Flow::Cancel
            );
            assert_eq!(
                run_cmd(&mod_inst, &mut host, &source, &["ftbchunks", "unclaim"], vec![]),
                Flow::Cancel
            );
            assert!(mod_inst.lock_state().manager.claims.is_empty());
        });
    }

    #[test]
    fn protection_hooks_cancel_stranger_and_allow_owner() {
        with_world_test(|| {
            let mod_inst = Ftbchunks::default();
            let mut host = FakeHost::new();
            let _alice = join_player(&mut host, ALICE, 1);
            let _bob = join_player(&mut host, BOB, 2);

            {
                let mut st = mod_inst.lock_state();
                let tid = st.manager.ensure_player_team(ALICE, "Alice", 100);
                st.manager
                    .claim(
                        &tid,
                        DimChunkPos::from_block_pos("minecraft:overworld", [4, 64, 4]),
                        0,
                        false,
                    )
                    .unwrap();
            }

            // Hanging break by stranger is cancelled; owner is allowed.
            let mut hb_bob = HangingBreakEvent {
                dimension: "minecraft:overworld",
                player: Some(BOB),
                kind: "minecraft:item_frame",
                pos: [4, 64, 4],
                cancelled: false,
            };
            assert_eq!(mod_inst.hanging_break(&mut host, &mut hb_bob), Flow::Cancel);

            let mut hb_alice = HangingBreakEvent {
                dimension: "minecraft:overworld",
                player: Some(ALICE),
                kind: "minecraft:item_frame",
                pos: [4, 64, 4],
                cancelled: false,
            };
            assert_eq!(mod_inst.hanging_break(&mut host, &mut hb_alice), Flow::Continue);

            // Bucket empty by stranger is cancelled.
            let mut be_bob = BucketEmptyEvent {
                player: BOB,
                name: "Bob",
                pos: [5, 64, 5],
                fluid: "minecraft:lava",
                cancelled: false,
            };
            assert_eq!(mod_inst.bucket_empty(&mut host, &mut be_bob), Flow::Cancel);

            // ABI 1 does not expose the exploding TNT's owner. With the default
            // protect_unknown_explosions setting, an ownerless explosion strips protected blocks.
            let mut blocks = vec![[4, 64, 4], [100, 64, 100]];
            let mut entities = Vec::new();
            let mut exp = ExplosionDetonateEvent {
                dimension: "minecraft:overworld",
                center: [4.0, 64.0, 4.0],
                entities: &mut entities,
                blocks: &mut blocks,
            };
            mod_inst.explosion_detonate(&mut host, &mut exp);
            assert_eq!(blocks, vec![[100, 64, 100]]);
        });
    }

    #[test]
    fn piston_and_fire_spread_respect_claims() {
        with_world_test(|| {
            let mod_inst = Ftbchunks::default();
            let level = DummyLevelHost;
            {
                let mut st = mod_inst.lock_state();
                st.manager.config.fire_spread_protection = true;
                st.manager.config.flowing_fluid_protection = true;
                let tid = st.manager.ensure_player_team(ALICE, "Alice", 100);
                st.manager
                    .claim(
                        &tid,
                        DimChunkPos::from_block_pos("minecraft:overworld", [0, 64, 0]),
                        0,
                        false,
                    )
                    .unwrap();
            }

            let push = [BlockPos::new(0, 64, 0)];
            let destroy = [];
            let mut piston = PistonPreEvent {
                dimension: LevelDimension::Overworld,
                piston: BlockPos::new(-1, 64, 0),
                direction: [1, 0, 0],
                extending: true,
                push: &push,
                destroy: &destroy,
                cancelled: false,
            };
            assert_eq!(mod_inst.piston_pre(&level, &mut piston), Flow::Cancel);

            let mut spread = BlockSpreadEvent {
                dimension: LevelDimension::Overworld,
                kind: "minecraft:fire",
                from: BlockPos::new(-1, 64, 0),
                to: BlockPos::new(0, 64, 0),
                cancelled: false,
            };
            assert_eq!(mod_inst.block_spread(&level, &mut spread), Flow::Cancel);

            let mut burn = BlockBurnEvent {
                dimension: LevelDimension::Overworld,
                pos: BlockPos::new(2, 64, 2),
                cancelled: false,
            };
            assert_eq!(mod_inst.block_burn(&level, &mut burn), Flow::Cancel);
        });
    }

    #[test]
    fn admin_extra_chunks_and_bypass_protection_work() {
        with_world_test(|| {
            let mod_inst = Ftbchunks::default();
            let mut host = FakeHost::new();
            let alice = join_player(&mut host, ALICE, 1);
            let op_source = CommandSource::Player {
                player: alice,
                permission: PermissionLevel::Owners,
            };

            assert_eq!(
                run_cmd(
                    &mod_inst,
                    &mut host,
                    &op_source,
                    &["ftbchunks", "admin", "extra_claim_chunks", "set"],
                    vec![
                        CommandArgument::new("target".to_owned(), CommandArgumentValue::Player(alice)),
                        CommandArgument::new("number".to_owned(), CommandArgumentValue::Integer(50)),
                    ],
                ),
                Flow::Cancel
            );
            assert_eq!(mod_inst.lock_state().manager.extra_claim_chunks(ALICE), 50);

            assert_eq!(
                run_cmd(
                    &mod_inst,
                    &mut host,
                    &op_source,
                    &["ftbchunks", "admin", "extra_claim_chunks", "add"],
                    vec![
                        CommandArgument::new("target".to_owned(), CommandArgumentValue::Player(alice)),
                        CommandArgument::new("number".to_owned(), CommandArgumentValue::Integer(10)),
                    ],
                ),
                Flow::Cancel
            );
            assert_eq!(mod_inst.lock_state().manager.extra_claim_chunks(ALICE), 60);

            assert_eq!(
                run_cmd(
                    &mod_inst,
                    &mut host,
                    &op_source,
                    &["ftbchunks", "admin", "bypass_protection"],
                    vec![],
                ),
                Flow::Cancel
            );
            assert!(mod_inst.lock_state().manager.bypass_protection.contains(&ALICE));
        });
    }

    #[test]
    fn waypoint_share_team_info_and_admin_commands_work() {
        with_world_test(|| {
            let mod_inst = Ftbchunks::default();
            let mut host = FakeHost::new();
            let alice = join_player(&mut host, ALICE, 1);
            let bob = join_player(&mut host, BOB, 2);
            let alice_src = CommandSource::Player {
                player: alice,
                permission: PermissionLevel::Owners,
            };

            // Add + share + remove waypoint.
            assert_eq!(
                run_cmd(
                    &mod_inst,
                    &mut host,
                    &alice_src,
                    &["ftbchunks", "waypoint", "add"],
                    vec![CommandArgument::new(
                        "name".to_owned(),
                        CommandArgumentValue::String("Base".to_owned()),
                    )],
                ),
                Flow::Cancel
            );
            assert_eq!(
                run_cmd(
                    &mod_inst,
                    &mut host,
                    &alice_src,
                    &["ftbchunks", "waypoint", "share"],
                    vec![
                        CommandArgument::new("id".to_owned(), CommandArgumentValue::Integer(1)),
                        CommandArgument::new("target".to_owned(), CommandArgumentValue::Player(bob)),
                    ],
                ),
                Flow::Cancel
            );
            assert_eq!(mod_inst.lock_state().manager.list_waypoints(BOB).len(), 1);

            // Team info & property.
            assert_eq!(
                run_cmd(
                    &mod_inst,
                    &mut host,
                    &alice_src,
                    &["ftbchunks", "team", "property"],
                    vec![
                        CommandArgument::new("key".to_owned(), CommandArgumentValue::String("allow_explosions".to_owned())),
                        CommandArgument::new("value".to_owned(), CommandArgumentValue::String("true".to_owned())),
                    ],
                ),
                Flow::Cancel
            );
            assert_eq!(
                run_cmd(&mod_inst, &mut host, &alice_src, &["ftbchunks", "team", "info"], vec![]),
                Flow::Cancel
            );

            // Admin claim_as, view_loaded_chunks, unclaim_dimension, unclaim_as, unclaim_everything.
            assert_eq!(
                run_cmd(
                    &mod_inst,
                    &mut host,
                    &alice_src,
                    &["ftbchunks", "admin", "claim_as"],
                    vec![CommandArgument::new("target".to_owned(), CommandArgumentValue::Player(bob))],
                ),
                Flow::Cancel
            );
            assert_eq!(mod_inst.lock_state().manager.claims.len(), 1);
            let bob_tid = mod_inst.lock_state().manager.team_id_for_player(BOB).unwrap().to_owned();
            let pos = mod_inst.lock_state().manager.claims.keys().next().unwrap().clone();
            assert_eq!(mod_inst.lock_state().manager.claims.get(&pos).unwrap().team_id, bob_tid);

            assert_eq!(
                run_cmd(&mod_inst, &mut host, &alice_src, &["ftbchunks", "admin", "view_loaded_chunks"], vec![]),
                Flow::Cancel
            );
            assert_eq!(
                run_cmd(
                    &mod_inst,
                    &mut host,
                    &alice_src,
                    &["ftbchunks", "admin", "unclaim_as"],
                    vec![CommandArgument::new("target".to_owned(), CommandArgumentValue::Player(bob))],
                ),
                Flow::Cancel
            );
            assert!(mod_inst.lock_state().manager.claims.is_empty());

            // unclaim_dimension clears current dim when no dim arg supplied.
            assert_eq!(
                run_cmd(&mod_inst, &mut host, &alice_src, &["ftbchunks", "claim"], vec![]),
                Flow::Cancel
            );
            assert_eq!(
                run_cmd(&mod_inst, &mut host, &alice_src, &["ftbchunks", "load"], vec![]),
                Flow::Cancel
            );
            assert_eq!(
                run_cmd(&mod_inst, &mut host, &alice_src, &["ftbchunks", "admin", "unclaim_dimension"], vec![]),
                Flow::Cancel
            );
            assert!(mod_inst.lock_state().manager.claims.is_empty());
        });
    }

    #[test]
    fn config_files_persistence_round_trip() {
        use std::collections::BTreeMap;
        use std::sync::Mutex;

        #[derive(Default)]
        struct MemFiles(Mutex<BTreeMap<String, Vec<u8>>>);

        impl ConfigFiles for MemFiles {
            fn read(&self, file: &ConfigPath) -> Result<Vec<u8>, ConfigFileError> {
                self.0
                    .lock()
                    .unwrap()
                    .get(file.as_str())
                    .cloned()
                    .ok_or(ConfigFileError::NotFound)
            }
            fn write(&self, file: &ConfigPath, bytes: &[u8]) -> Result<(), ConfigFileError> {
                self.0
                    .lock()
                    .unwrap()
                    .insert(file.as_str().to_owned(), bytes.to_vec());
                Ok(())
            }
            fn list(
                &self,
                _folder: &ConfigPath,
                _after: Option<&str>,
                _limit: u32,
            ) -> Result<Vec<ConfigEntry>, ConfigFileError> {
                Ok(Vec::new())
            }
            fn stat(&self, _path: &ConfigPath) -> Result<Option<ConfigStat>, ConfigFileError> {
                Ok(None)
            }
            fn delete(&self, file: &ConfigPath) -> Result<(), ConfigFileError> {
                self.0.lock().unwrap().remove(file.as_str());
                Ok(())
            }
        }

        let files = MemFiles::default();
        let mut mgr = ChunkManager::default();
        let tid = mgr.ensure_player_team(ALICE, "Alice", 500);
        let pos = DimChunkPos::new("minecraft:overworld", ChunkPos::new(3, -4));
        mgr.claim(&tid, pos.clone(), 42, false).unwrap();
        mgr.force_load(&tid, &pos, 43, false).unwrap();
        mgr.add_waypoint(ALICE, "Outpost", "minecraft:overworld", [48, 70, -64], 0x00AAFF, WaypointKind::Default);
        game::save_to_files(&files, &mut mgr);
        assert!(!mgr.dirty);

        let mut loaded = ChunkManager::default();
        game::load_from_files(&files, &mut loaded);
        assert_eq!(loaded.claims.len(), 1);
        assert!(loaded.claims.get(&pos).unwrap().is_force_loaded());
        assert_eq!(loaded.list_waypoints(ALICE).len(), 1);
    }
}
