//! Horizon port of Epitaphs (`epitaphs`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Thin host/persistence glue lives in `game.rs`; `Hooks` and `BlockEntityPart` live here.

pub mod rules;
mod game;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use mod_api::*;

use rules::{
    AccessDecision, BackupRecord, BackupType, GraveData, LocationEntry, SavedItem, ServerConfig,
    TrackedLocation,
};

/// Command definitions registered with Horizon's dispatcher (matching `EPCommands`).
pub const COMMANDS: [&str; 18] = [
    "epitaphs uuid <player:player>",
    "epitaphs list",
    "epitaphs list latest",
    "epitaphs list player <player:word>",
    "epitaphs list uuid <uuid:word>",
    "epitaphs highlight clear",
    "epitaphs highlight latest",
    "epitaphs highlight deaths <timestamp:word>",
    "epitaphs highlight player <player:word> <timestamp:word>",
    "epitaphs highlight uuid <uuid:word> <timestamp:word>",
    "epitaphs files player <player:word>",
    "epitaphs files uuid <uuid:word>",
    "epitaphs recover player <player:word> <timestamp:word>",
    "epitaphs recover uuid <uuid:word> <timestamp:word>",
    "epitaphs reset player <player:word> <timestamp:word>",
    "epitaphs reset uuid <uuid:word> <timestamp:word>",
    "epitaphs save",
    "epitaphs save <players:players>",
];

/// In-memory soulbound items and XP awaiting player respawn.
#[derive(Clone, Debug, Default)]
struct PendingSoulbound {
    experience: i32,
    items: Vec<SavedItem>,
}

/// Shared mutable state held by `Epitaphs` across hooks.
#[derive(Default)]
struct State {
    config: ServerConfig,
    soulbound: HashMap<u128, PendingSoulbound>,
    /// Player entity IDs whose vanilla death XP orb drops must be suppressed.
    suppressed_xp_entities: HashMap<u32, u128>,
    /// Player entity IDs whose vanilla death item drops must be suppressed.
    suppressed_drop_entities: HashMap<u32, u128>,
    last_backup_ms: i64,
    tick_counter: u64,
    /// In-memory fallback grave index when a host lacks block entity storage (e.g. minimal tests).
    fallback_backups: HashMap<(u128, i64), BackupRecord>,
}

/// Marker block/block-entity part for `epitaphs:grave`.
struct GravePart;

#[mod_api::horizon_part]
impl BlockPart for GravePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for GravePart {}

/// Horizon native mod implementation for Epitaphs.
#[derive(Default)]
pub struct Epitaphs {
    state: Arc<Mutex<State>>,
}

impl Epitaphs {
    /// Save a backup record to disk (or fallback map if `world_dir` is unavailable).
    fn persist_backup(&self, host: &dyn ServerHost, record: BackupRecord, cfg: ServerConfig) -> bool {
        if game::save_backup_file(host, &record, cfg).is_some() {
            return true;
        }
        if let Ok(mut s) = self.state.lock() {
            s.fallback_backups
                .insert((record.owner_uuid, record.timestamp_ms), record);
            return true;
        }
        false
    }

    /// Load a backup record from disk (or fallback map).
    fn load_backup(
        &self,
        host: &dyn ServerHost,
        uuid: u128,
        timestamp_ms: i64,
        filter: BackupType,
    ) -> Option<BackupRecord> {
        if let Some(rec) = game::read_backup_file(host, uuid, timestamp_ms, filter) {
            return Some(rec);
        }
        let s = self.state.lock().ok()?;
        let rec = s.fallback_backups.get(&(uuid, timestamp_ms))?;
        if rec.kind.matches(filter) {
            Some(rec.clone())
        } else {
            None
        }
    }

    /// Invalidate an active death backup after claiming or breaking a grave.
    fn invalidate_backup(&self, host: &dyn ServerHost, uuid: u128, timestamp_ms: i64) {
        let cfg = self
            .state
            .lock()
            .map(|s| s.config)
            .unwrap_or_default();
        game::invalidate_death_backup(host, uuid, timestamp_ms, cfg);
        if let Ok(mut s) = self.state.lock() {
            if let Some(rec) = s.fallback_backups.get_mut(&(uuid, timestamp_ms)) {
                rec.kind = BackupType::OldDeath;
            }
        }
    }

    /// List backups for a UUID from disk plus any in-memory fallback entries.
    fn list_backups(
        &self,
        host: &dyn ServerHost,
        uuid: u128,
        filter: BackupType,
    ) -> Vec<(BackupType, i64, String)> {
        let mut entries = game::list_backup_files(host, uuid, filter);
        if let Ok(s) = self.state.lock() {
            for ((u, ts), rec) in &s.fallback_backups {
                if *u == uuid && rec.kind.matches(filter) {
                    let name = rec.kind.filename(*ts);
                    if !entries.iter().any(|(_, t, _)| *t == *ts) {
                        entries.push((rec.kind, *ts, name));
                    }
                }
            }
        }
        entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
        entries
    }

    /// Handle player death: extract soulbound data, write backup, place grave, clear inventory.
    fn handle_player_death(&self, host: &mut dyn ServerHost, player_uuid: u128, entity_id: u32) {
        if game::get_player_bool(host, player_uuid, rules::KEY_PLAYER_IS_DEAD) {
            return;
        }
        let Some(player) = host.player(player_uuid) else {
            return;
        };
        let dim = player
            .dimension(host)
            .map(|d| d.to_string())
            .unwrap_or_else(|| host.dimension().to_owned());
        let Some(level) = host.level(&dim) else {
            return;
        };
        if game::is_keep_inventory(host, level) {
            return;
        }
        game::set_player_bool(host, player_uuid, rules::KEY_PLAYER_IS_DEAD, true);

        let name = player.name(host).unwrap_or_else(|| "Unknown".to_owned());
        let origin = player.entity().block_position(host).unwrap_or([0, 64, 0]);
        let all_slots = player.inventory_slots(host).unwrap_or_default();
        let total_xp = player.experience(host).map(|e| e.total).unwrap_or(0);

        // Extract soulbound items and experience_soulbound XP quarters.
        let xp_bound_armor = rules::count_xp_bound_armor(&all_slots, game::stack_is_xp_bound);
        let saved_xp = rules::soulbound_xp_to_save(total_xp, xp_bound_armor);
        let remaining_xp = (total_xp - saved_xp).max(0);
        let (kept_slots, grave_slots) =
            rules::partition_inventory(all_slots, game::stack_is_soulbound);

        if saved_xp > 0 || !kept_slots.is_empty() {
            let encoded_kept: Vec<SavedItem> = kept_slots
                .iter()
                .filter_map(|(slot, stack)| game::encode_item(host, *slot, stack))
                .collect();
            if let Ok(mut s) = self.state.lock() {
                s.soulbound
                    .entry(player_uuid)
                    .or_insert_with(|| PendingSoulbound {
                        experience: saved_xp,
                        items: encoded_kept,
                    });
                if saved_xp > 0 {
                    s.suppressed_xp_entities.insert(entity_id, player_uuid);
                }
            }
            if saved_xp > 0 {
                let _ = player.set_experience_points(host, remaining_xp);
            }
        }

        let timestamp_ms = game::now_epoch_ms();
        let grave_items: Vec<SavedItem> = grave_slots
            .iter()
            .filter_map(|(slot, stack)| game::encode_item(host, *slot, stack))
            .collect();
        let record = BackupRecord {
            owner_uuid: player_uuid,
            owner_name: name.clone(),
            timestamp_ms,
            kind: BackupType::Death,
            dimension: dim.clone(),
            pos: origin,
            total_xp: remaining_xp,
            items: grave_items,
        };

        let cfg = self
            .state
            .lock()
            .map(|s| s.config)
            .unwrap_or_default();
        if !self.persist_backup(host, record.clone(), cfg) {
            return;
        }
        if record.is_empty() {
            if saved_xp > 0 {
                game::clear_player_xp(host, player);
            }
            if !kept_slots.is_empty() {
                let _ = player.take_inventory(host);
                if let Ok(mut s) = self.state.lock() {
                    s.suppressed_drop_entities.insert(entity_id, player_uuid);
                }
            }
            return;
        }

        // Locate safe grave placement spot and ensure solid block beneath.
        let grave_pos = game::find_safe_grave_spot(host, level, origin);
        let below = [grave_pos[0], grave_pos[1] - 1, grave_pos[2]];
        if let Some(below_state) = level.block_state(host, below) {
            if game::is_replaceable_state(host, below_state) {
                game::set_block(host, level, below, "minecraft:dirt");
            }
        }
        if !game::set_block(host, level, grave_pos, rules::GRAVE_BLOCK_ID) {
            return;
        }

        let grave_data = GraveData {
            owner_uuid: player_uuid,
            owner_name: name,
            timestamp_ms,
        };
        let _ = game::write_grave_data(host, level, grave_pos, &grave_data);

        // Track location on player and notify with clickable coordinates + highlight command link.
        let mut locations = game::load_locations(host, player_uuid);
        locations.add(LocationEntry {
            timestamp_ms,
            dimension: dim.clone(),
            pos: grave_pos,
        });
        game::save_locations(host, player_uuid, &locations);

        game::tell_text(host, player_uuid, game::grave_created_text(&dim, grave_pos));
        game::tell_text(host, player_uuid, game::highlight_info_text());

        // Clear player inventory/XP and mark entity so vanilla death hooks do not duplicate drops/orbs.
        if let Ok(mut s) = self.state.lock() {
            s.suppressed_xp_entities.insert(entity_id, player_uuid);
            s.suppressed_drop_entities.insert(entity_id, player_uuid);
        }
        let _ = player.take_inventory(host);
        game::clear_player_xp(host, player);
    }

    /// Handle claiming a grave block via right-click.
    fn handle_grave_claim(
        &self,
        host: &mut dyn ServerHost,
        actor_uuid: u128,
        dim: &str,
        pos: [i32; 3],
    ) -> bool {
        let Some(level) = host.level(dim) else {
            return false;
        };
        if !game::is_grave_block(host, level, pos) {
            return false;
        }
        let Some(grave_data) = game::read_grave_data(host, level, pos) else {
            return true;
        };
        let perm = host
            .player(actor_uuid)
            .and_then(|p| p.permission_level(host))
            .unwrap_or(0);

        match rules::evaluate_grave_access(
            actor_uuid,
            perm,
            grave_data.owner_uuid,
            &grave_data.owner_name,
        ) {
            AccessDecision::Denied { owner_name } => {
                game::tell_action_bar(host, actor_uuid, rules::msg_grave_no_access(&owner_name));
                return true;
            }
            AccessDecision::OpBypass => {
                game::tell_action_bar(host, actor_uuid, rules::msg_grave_op_bypass());
            }
            AccessDecision::Owner => {}
        }

        let Some(record) =
            self.load_backup(host, grave_data.owner_uuid, grave_data.timestamp_ms, BackupType::Death)
        else {
            game::tell_action_bar(host, actor_uuid, rules::msg_restore_failed());
            return true;
        };

        if !game::restore_record_to_player(host, actor_uuid, &record, false) {
            game::tell_action_bar(host, actor_uuid, rules::msg_restore_failed());
            return true;
        }

        game::play_claim_sound(host, actor_uuid);

        // Update owner's grave locations & tracking (and actor's tracked location if OP-claiming).
        game::remove_grave_location(host, grave_data.owner_uuid, grave_data.timestamp_ms, dim, pos);
        if actor_uuid != grave_data.owner_uuid {
            if let Some(tracked) = game::load_tracked(host, actor_uuid) {
                if tracked.matches(dim, pos) {
                    game::save_tracked(host, actor_uuid, None);
                }
            }
        }

        let _ = level.remove_block_entity(host, pos);
        let _ = game::set_block(host, level, pos, "minecraft:air");
        self.invalidate_backup(host, grave_data.owner_uuid, grave_data.timestamp_ms);
        true
    }

    /// Execute any `/epitaphs ...` subcommand.
    fn run_command(
        &self,
        host: &mut dyn ServerHost,
        source: &CommandSource,
        command: &CommandInvocation,
    ) -> Option<()> {
        let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&"epitaphs") {
            return None;
        }

        match words.as_slice() {
            ["epitaphs", "uuid", ..] => {
                if let Some(CommandArgumentValue::Player(target)) = command.argument("player") {
                    let name = target.name(host).unwrap_or_else(|| "Unknown".to_owned());
                    game::reply_text(host, source, game::uuid_result_text(&name, target.uuid()));
                }
            }
            ["epitaphs", "list"] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some(());
                };
                let label = player.name(host).unwrap_or_else(|| "You".into());
                self.cmd_list_uuid(host, source, player.uuid(), &label);
            }
            ["epitaphs", "list", "latest"] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some(());
                };
                let uuid = player.uuid();
                let name = player.name(host).unwrap_or_else(|| "You".into());
                let locs = game::load_locations(host, uuid);
                match locs.latest() {
                    Some(entry) => game::reply_text(
                        host,
                        source,
                        game::list_latest_text(&entry.dimension, entry.pos),
                    ),
                    None => game::reply(host, source, rules::msg_list_empty(&name)),
                }
            }
            ["epitaphs", "list", "player"] => {
                let Some(CommandArgumentValue::String(name)) = command.argument("player") else {
                    return Some(());
                };
                match game::find_online_player_by_name(host, name) {
                    Some(target) => self.cmd_list_uuid(host, source, target.uuid(), name),
                    None => game::reply(host, source, rules::msg_list_empty(name)),
                }
            }
            ["epitaphs", "list", "uuid"] => {
                let Some(CommandArgumentValue::String(raw_uuid)) = command.argument("uuid") else {
                    return Some(());
                };
                match rules::parse_uuid_str(raw_uuid) {
                    Some(uuid) => self.cmd_list_uuid(host, source, uuid, raw_uuid),
                    None => game::reply(host, source, rules::msg_list_empty(raw_uuid)),
                }
            }
            ["epitaphs", "highlight", "clear"] => {
                if let CommandSource::Player { player, .. } = source {
                    game::save_tracked(host, player.uuid(), None);
                }
                game::reply(host, source, rules::msg_highlight_clear());
            }
            ["epitaphs", "highlight", "latest"] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some(());
                };
                let uuid = player.uuid();
                let name = player.name(host).unwrap_or_else(|| "You".into());
                let locs = game::load_locations(host, uuid);
                match locs.latest() {
                    Some(entry) => {
                        let tracked = TrackedLocation {
                            dimension: entry.dimension.clone(),
                            pos: entry.pos,
                        };
                        game::save_tracked(host, uuid, Some(&tracked));
                        game::reply(
                            host,
                            source,
                            rules::msg_highlight_success(entry.pos, &entry.dimension),
                        );
                    }
                    None => game::reply(host, source, rules::msg_list_empty(&name)),
                }
            }
            ["epitaphs", "highlight", "deaths"] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some(());
                };
                let Some(CommandArgumentValue::String(ts_str)) = command.argument("timestamp") else {
                    return Some(());
                };
                self.cmd_highlight(host, source, player.uuid(), player.uuid(), ts_str);
            }
            ["epitaphs", "highlight", "player"] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some(());
                };
                let (Some(CommandArgumentValue::String(name)), Some(CommandArgumentValue::String(ts_str))) =
                    (command.argument("player"), command.argument("timestamp"))
                else {
                    return Some(());
                };
                match game::find_online_player_by_name(host, name) {
                    Some(target) => self.cmd_highlight(host, source, player.uuid(), target.uuid(), ts_str),
                    None => game::reply(host, source, rules::msg_list_empty(name)),
                }
            }
            ["epitaphs", "highlight", "uuid"] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some(());
                };
                let (Some(CommandArgumentValue::String(raw_uuid)), Some(CommandArgumentValue::String(ts_str))) =
                    (command.argument("uuid"), command.argument("timestamp"))
                else {
                    return Some(());
                };
                match rules::parse_uuid_str(raw_uuid) {
                    Some(target_uuid) => self.cmd_highlight(host, source, player.uuid(), target_uuid, ts_str),
                    None => game::reply(host, source, rules::msg_list_empty(raw_uuid)),
                }
            }
            ["epitaphs", "files", "player"] => {
                let Some(CommandArgumentValue::String(name)) = command.argument("player") else {
                    return Some(());
                };
                match game::find_online_player_by_name(host, name) {
                    Some(target) => self.cmd_files(host, source, target.uuid(), name, false),
                    None => game::reply(host, source, rules::msg_files_empty(name)),
                }
            }
            ["epitaphs", "files", "uuid"] => {
                let Some(CommandArgumentValue::String(raw_uuid)) = command.argument("uuid") else {
                    return Some(());
                };
                match rules::parse_uuid_str(raw_uuid) {
                    Some(uuid) => self.cmd_files(host, source, uuid, raw_uuid, true),
                    None => game::reply(host, source, rules::msg_files_empty(raw_uuid)),
                }
            }
            ["epitaphs", verb @ ("recover" | "reset"), kind @ ("player" | "uuid")] => {
                if !game::source_has_permission(source, rules::OP_PERMISSION_LEVEL) {
                    game::reply(host, source, rules::msg_no_permission());
                    return Some(());
                }
                let (Some(CommandArgumentValue::String(target_arg)), Some(CommandArgumentValue::String(ts_str))) =
                    (command.argument(kind), command.argument("timestamp"))
                else {
                    return Some(());
                };
                let target_uuid = if *kind == "uuid" {
                    rules::parse_uuid_str(target_arg)
                } else {
                    game::find_online_player_by_name(host, target_arg).map(|p| p.uuid())
                };
                let clear_existing = *verb == "reset";
                let ok = target_uuid
                    .and_then(|uuid| ts_str.parse::<i64>().ok().map(|ts| (uuid, ts)))
                    .and_then(|(uuid, ts)| {
                        self.load_backup(host, uuid, ts, BackupType::Any)
                            .map(|rec| (uuid, rec))
                    })
                    .map(|(uuid, rec)| game::restore_record_to_player(host, uuid, &rec, clear_existing))
                    .unwrap_or(false);
                let msg = match (clear_existing, ok) {
                    (false, true) => rules::msg_recover_success(ts_str, target_arg),
                    (false, false) => rules::msg_recover_failure(ts_str, target_arg),
                    (true, true) => rules::msg_reset_success(ts_str, target_arg),
                    (true, false) => rules::msg_reset_failure(ts_str, target_arg),
                };
                game::reply(host, source, msg);
            }
            ["epitaphs", "save", ..] => {
                self.cmd_save(host, source, command);
            }
            _ => return None,
        }
        Some(())
    }

    /// Resolve target players for `/epitaphs save [<players>]`.
    ///
    /// Horizon puts only literal tokens in `command.literals`, so both `epitaphs save`
    /// and `epitaphs save <players>` arrive as `["epitaphs", "save"]`. Returns `Some(players)`
    /// when a selector argument was present, or `None` when saving all online players.
    fn resolve_save_targets(
        host: &dyn ServerHost,
        command: &CommandInvocation,
    ) -> Result<Option<Vec<PlayerRef>>, ()> {
        let Some(arg) = command.argument("players") else {
            return Ok(None);
        };
        match arg {
            CommandArgumentValue::Players(players) => Ok(Some(players.clone())),
            CommandArgumentValue::Player(player) => Ok(Some(vec![*player])),
            CommandArgumentValue::Entities(entities) => {
                let ids: std::collections::HashSet<u32> = entities.iter().map(|e| e.id()).collect();
                let matched: Vec<PlayerRef> = game::all_online_players(host)
                    .into_iter()
                    .filter(|p| ids.contains(&p.entity().id()))
                    .collect();
                Ok(Some(matched))
            }
            CommandArgumentValue::Entity(entity) => {
                let id = entity.id();
                let matched: Vec<PlayerRef> = game::all_online_players(host)
                    .into_iter()
                    .filter(|p| p.entity().id() == id)
                    .collect();
                Ok(Some(matched))
            }
            CommandArgumentValue::String(name) => {
                let matched = game::find_online_player_by_name(host, name)
                    .into_iter()
                    .collect();
                Ok(Some(matched))
            }
            _ => Err(()),
        }
    }

    fn cmd_save(&self, host: &mut dyn ServerHost, source: &CommandSource, command: &CommandInvocation) {
        if !game::source_has_permission(source, rules::OP_PERMISSION_LEVEL) {
            game::reply(host, source, rules::msg_no_permission());
            return;
        }
        let ts = game::now_epoch_ms();
        let cfg = self.state.lock().map(|s| s.config).unwrap_or_default();
        let targets = match Self::resolve_save_targets(host, command) {
            Ok(Some(players)) => players,
            Ok(None) => game::all_online_players(host),
            Err(()) => {
                game::reply(host, source, rules::msg_save_failure_full(ts));
                return;
            }
        };
        let has_arg = command.argument("players").is_some();
        if has_arg && targets.len() == 1 {
            let p = targets[0];
            let name = p.name(host).unwrap_or_else(|| "Unknown".into());
            let ok = game::snapshot_player(host, p, ts, BackupType::Save)
                .map(|rec| self.persist_backup(host, rec, cfg))
                .unwrap_or(false);
            let msg = if ok {
                rules::msg_save_success_single(&name, ts)
            } else {
                rules::msg_save_failure_single(&name, ts)
            };
            game::reply(host, source, msg);
            return;
        }
        let mut ok_count = 0usize;
        for p in &targets {
            if let Some(rec) = game::snapshot_player(host, *p, ts, BackupType::Save) {
                if self.persist_backup(host, rec, cfg) {
                    ok_count += 1;
                }
            }
        }
        let msg = if targets.is_empty() || ok_count == 0 {
            rules::msg_save_failure_full(ts)
        } else if ok_count == targets.len() {
            rules::msg_save_success_full(ts)
        } else {
            rules::msg_save_failure_partial(ts)
        };
        game::reply(host, source, msg);
    }

    fn cmd_list_uuid(&self, host: &mut dyn ServerHost, source: &CommandSource, uuid: u128, label: &str) {
        let locs = game::load_locations(host, uuid);
        if locs.is_empty() {
            game::reply(host, source, rules::msg_list_empty(label));
            return;
        }
        game::reply(host, source, rules::msg_list_success(label));
        for entry in locs.all() {
            game::reply_text(
                host,
                source,
                game::list_entry_text(entry.timestamp_ms, &entry.dimension, entry.pos),
            );
        }
    }

    fn cmd_highlight(
        &self,
        host: &mut dyn ServerHost,
        source: &CommandSource,
        viewer_uuid: u128,
        target_uuid: u128,
        ts_str: &str,
    ) {
        let Ok(ts) = ts_str.parse::<i64>() else {
            game::reply(host, source, rules::msg_highlight_invalid(ts_str));
            return;
        };
        let locs = game::load_locations(host, target_uuid);
        match locs.get(ts) {
            Some(entry) => {
                let tracked = TrackedLocation {
                    dimension: entry.dimension.clone(),
                    pos: entry.pos,
                };
                game::save_tracked(host, viewer_uuid, Some(&tracked));
                game::reply(
                    host,
                    source,
                    rules::msg_highlight_success(entry.pos, &entry.dimension),
                );
            }
            None => game::reply(host, source, rules::msg_highlight_invalid(ts_str)),
        }
    }

    fn cmd_files(
        &self,
        host: &mut dyn ServerHost,
        source: &CommandSource,
        uuid: u128,
        label: &str,
        is_uuid: bool,
    ) {
        let entries = self.list_backups(host, uuid, BackupType::Any);
        if entries.is_empty() {
            game::reply(host, source, rules::msg_files_empty(label));
            return;
        }
        game::reply(host, source, rules::msg_files_success(label));
        for (kind, ts, name) in entries {
            game::reply_text(
                host,
                source,
                game::file_entry_text(&name, kind, ts, is_uuid, label),
            );
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Epitaphs {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let key = r
            .block_entity_type("grave")
            .blocks(&[rules::GRAVE_BLOCK_ID])
            .build();
        let _ = r.block_entity_part(&key, GravePart);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match self.run_command(host, event.source, event.command) {
            Some(()) => Flow::Cancel,
            None => Flow::Continue,
        }
    }

    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        if event.cancelled || event.kind != "minecraft:player" {
            return Flow::Continue;
        }
        let Some(player_uuid) = game::all_online_players(host)
            .into_iter()
            .find(|p| p.entity().id() == event.entity)
            .map(|p| p.uuid())
        else {
            return Flow::Continue;
        };
        self.handle_player_death(host, player_uuid, event.entity);
        Flow::Continue
    }

    fn living_experience_drop(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut LivingExperienceDropEvent<'_>,
    ) -> Flow {
        if event.kind != "minecraft:player" {
            return Flow::Continue;
        }
        let suppress = self
            .state
            .lock()
            .ok()
            .and_then(|mut s| s.suppressed_xp_entities.remove(&event.entity))
            .is_some();
        if suppress {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn living_drops(&self, _host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        if event.kind != "minecraft:player" {
            return Flow::Continue;
        }
        let suppress = self
            .state
            .lock()
            .ok()
            .and_then(|mut s| s.suppressed_drop_entities.remove(&event.entity))
            .is_some();
        if suppress {
            event.drops.clear();
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn player_respawned(&self, host: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        let pending = self.state.lock().ok().and_then(|mut s| {
            s.suppressed_xp_entities.retain(|_, u| *u != event.player);
            s.suppressed_drop_entities.retain(|_, u| *u != event.player);
            s.soulbound.remove(&event.player)
        });
        if let Some(sb) = pending {
            if let Some(player) = host.player(event.player) {
                if sb.experience > 0 {
                    let _ = player.give_experience_points(host, sb.experience as u32);
                }
                let rec = BackupRecord {
                    owner_uuid: event.player,
                    owner_name: event.name.to_owned(),
                    timestamp_ms: 0,
                    kind: BackupType::Death,
                    dimension: host.dimension().to_owned(),
                    pos: [0, 0, 0],
                    total_xp: 0,
                    items: sb.items,
                };
                let _ = game::restore_record_to_player(host, event.player, &rec, false);
            }
        }
        game::set_player_bool(host, event.player, rules::KEY_PLAYER_IS_DEAD, false);
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(server) = host else {
            return Flow::Continue;
        };
        let dim = event.click.dimension.key().id().to_owned();
        if self.handle_grave_claim(server, event.click.player, &dim, event.click.pos) {
            *event.cancellation_result = InteractionResult::Success;
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let Some(name) = host.block_state_string(event.state) else {
            return Flow::Continue;
        };
        let base = name.split('[').next().unwrap_or(&name);
        if base != rules::GRAVE_BLOCK_ID {
            return Flow::Continue;
        }
        // Only the actual breaking player in Creative mode may break graves.
        let (acting, is_creative) = game::acting_player_is_creative(host);
        if !is_creative {
            event.cancelled = true;
            return Flow::Cancel;
        }
        let dim = acting
            .and_then(|p| p.dimension(host).map(|d| d.to_string()))
            .unwrap_or_else(|| host.dimension().to_owned());
        let Some(level) = host.level(&dim) else {
            event.cancelled = true;
            return Flow::Cancel;
        };
        if let Some(grave_data) = game::read_grave_data(host, level, event.pos) {
            if let Some(rec) = self.load_backup(
                host,
                grave_data.owner_uuid,
                grave_data.timestamp_ms,
                BackupType::Death,
            ) {
                game::drop_record_at(host, level, event.pos, &rec);
            }
            game::remove_grave_location(
                host,
                grave_data.owner_uuid,
                grave_data.timestamp_ms,
                &dim,
                event.pos,
            );
            self.invalidate_backup(host, grave_data.owner_uuid, grave_data.timestamp_ms);
        }
        Flow::Continue
    }

    fn explosion_detonate(&self, host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
        let Some(level) = host.level(event.dimension) else {
            return;
        };
        rules::filter_non_grave_positions(event.blocks, |pos| {
            game::is_grave_block(host, level, pos)
        });
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let (should_backup, cfg, do_hud_tick) = {
            let Ok(mut s) = self.state.lock() else {
                return;
            };
            s.tick_counter = s.tick_counter.wrapping_add(1);
            let hud = s.tick_counter % 20 == 0;
            let now = game::now_epoch_ms();
            let do_backup =
                rules::should_run_backup(s.last_backup_ms, now, s.config.backup_interval_minutes);
            if do_backup {
                s.last_backup_ms = now;
            }
            (do_backup, s.config, hud)
        };

        if should_backup {
            let ts = game::now_epoch_ms();
            for p in game::all_online_players(host) {
                if let Some(rec) = game::snapshot_player(host, p, ts, BackupType::Save) {
                    let _ = self.persist_backup(host, rec, cfg);
                }
            }
        }

        if do_hud_tick {
            for p in game::all_online_players(host) {
                let uuid = p.uuid();
                let Some(tracked) = game::load_tracked(host, uuid) else {
                    continue;
                };
                let player_dim = p
                    .dimension(host)
                    .map(|d| d.to_string())
                    .unwrap_or_else(|| host.dimension().to_owned());
                if player_dim != tracked.dimension {
                    continue;
                }
                let Some(pos) = p.entity().block_position(host) else {
                    continue;
                };
                let dist = rules::distance_blocks(pos, tracked.pos);
                if dist <= 2.0 {
                    game::save_tracked(host, uuid, None);
                    game::tell_action_bar(host, uuid, rules::msg_highlight_clear());
                } else {
                    game::tell_action_bar(host, uuid, rules::msg_distance_to_grave(dist));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    fn unique_temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "epitaphs_test_{label}_{}_{nanos}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("epitaphs", Box::new(Epitaphs::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(COMMANDS.len(), 18);
        });
    }

    #[test]
    fn register_commands_exposes_all_epitaphs_trees_and_valid_syntax() {
        let epitaphs = Epitaphs::default();
        let mut host = FakeHost::new();
        let mut commands = Vec::new();
        let mut event = RegisterCommandsEvent {
            commands: &mut commands,
        };
        epitaphs.register_commands(&mut host, &mut event);
        assert_eq!(commands.len(), COMMANDS.len());
        for prefix in [
            "epitaphs list",
            "epitaphs highlight",
            "epitaphs recover",
            "epitaphs reset",
            "epitaphs save",
            "epitaphs files",
            "epitaphs uuid",
        ] {
            assert!(
                commands.iter().any(|c| c.usage.starts_with(prefix)),
                "missing command tree {prefix}"
            );
        }
        // Every placeholder must be typed (`<name:type>`), never bare `<name>` or `<name:int>`.
        for cmd in &commands {
            let mut rest = cmd.usage.as_str();
            while let Some(open) = rest.find('<') {
                let close = rest[open..].find('>').expect("unclosed placeholder");
                let token = &rest[open + 1..open + close];
                let (name, kind) = token.split_once(':').expect("untyped placeholder");
                assert!(!name.is_empty());
                assert_ne!(kind, "int", "use <name:integer>, not <name:int>");
                rest = &rest[open + close + 1..];
            }
        }
    }

    #[test]
    fn command_highlight_clear_and_list_empty_work() {
        let epitaphs = Epitaphs::default();
        let mut host = FakeHost::new();
        let console = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };

        let clear = CommandInvocation::new(
            vec!["epitaphs".into(), "highlight".into(), "clear".into()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert_eq!(epitaphs.run_command(&mut host, &console, &clear), Some(()));

        let list_uuid = CommandInvocation::new(
            vec!["epitaphs".into(), "list".into(), "uuid".into()],
            vec![CommandArgument::new(
                "uuid".into(),
                CommandArgumentValue::String("not-a-uuid".into()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert_eq!(epitaphs.run_command(&mut host, &console, &list_uuid), Some(()));

        let files_uuid = CommandInvocation::new(
            vec!["epitaphs".into(), "files".into(), "uuid".into()],
            vec![CommandArgument::new(
                "uuid".into(),
                CommandArgumentValue::String("00000000-0000-0000-0000-000000000001".into()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert_eq!(epitaphs.run_command(&mut host, &console, &files_uuid), Some(()));

        assert!(host
            .commands
            .feedback
            .iter()
            .any(|t| *t == Text::literal("Cleared last tracked location")));
        assert!(host
            .commands
            .feedback
            .iter()
            .any(|t| *t == Text::literal("No position data available for not-a-uuid")));
        assert!(host.commands.feedback.iter().any(|t| {
            *t == Text::literal("No backups available for 00000000-0000-0000-0000-000000000001")
        }));
    }

    #[test]
    fn admin_commands_refuse_non_ops_and_check_permissions() {
        let epitaphs = Epitaphs::default();
        let mut host = FakeHost::new();
        let non_op = CommandSource::Console {
            permission: PermissionLevel::All,
        };
        let save_inv = CommandInvocation::new(
            vec!["epitaphs".into(), "save".into()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert!(!game::source_has_permission(&non_op, rules::OP_PERMISSION_LEVEL));
        assert_eq!(epitaphs.run_command(&mut host, &non_op, &save_inv), Some(()));
        assert!(host
            .commands
            .feedback
            .iter()
            .any(|t| *t == Text::literal(rules::msg_no_permission())));

        let recover_inv = CommandInvocation::new(
            vec!["epitaphs".into(), "recover".into(), "player".into()],
            vec![
                CommandArgument::new("player".into(), CommandArgumentValue::String("Steve".into())),
                CommandArgument::new("timestamp".into(), CommandArgumentValue::String("123".into())),
            ],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert_eq!(epitaphs.run_command(&mut host, &non_op, &recover_inv), Some(()));
        assert_eq!(host.commands.feedback.len(), 2);

        let op_console = CommandSource::Console {
            permission: PermissionLevel::Gamemasters,
        };
        assert!(game::source_has_permission(&op_console, rules::OP_PERMISSION_LEVEL));
        let op_recover = CommandInvocation::new(
            vec!["epitaphs".into(), "recover".into(), "uuid".into()],
            vec![
                CommandArgument::new(
                    "uuid".into(),
                    CommandArgumentValue::String("00000000-0000-0000-0000-000000000001".into()),
                ),
                CommandArgument::new("timestamp".into(), CommandArgumentValue::String("999".into())),
            ],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert_eq!(
            epitaphs.run_command(&mut host, &op_console, &op_recover),
            Some(())
        );
        assert!(host.commands.feedback.iter().any(|t| {
            *t == Text::literal("Failed to recover 999 to 00000000-0000-0000-0000-000000000001")
        }));
    }

    #[test]
    fn backup_file_persistence_pruning_and_invalidation_roundtrip() {
        let dir = unique_temp_dir("backups");
        let epitaphs = Epitaphs::default();
        let mut host = FakeHost::new();
        host.world_dir = Some(dir.clone());
        let uuid = 0x1111_2222_3333_4444_u128;
        let cfg = ServerConfig {
            backup_interval_minutes: 10,
            max_backups: 2,
            max_old_deaths: 1,
        };

        // Save 3 periodic snapshots; only the 2 newest must remain.
        for ts in [1000i64, 2000, 3000] {
            let rec = BackupRecord {
                owner_uuid: uuid,
                owner_name: "Owner".into(),
                timestamp_ms: ts,
                kind: BackupType::Save,
                dimension: "minecraft:overworld".into(),
                pos: [1, 64, 2],
                total_xp: ts as i32,
                items: vec![],
            };
            assert!(epitaphs.persist_backup(&host, rec, cfg));
        }
        let saves = epitaphs.list_backups(&host, uuid, BackupType::Save);
        assert_eq!(saves.len(), 2);
        assert_eq!(saves[0].1, 3000);
        assert_eq!(saves[1].1, 2000);

        // Death backup survives as Death, then invalidation renames it to OldDeath.
        let death_ts = 5000i64;
        let death_rec = BackupRecord {
            owner_uuid: uuid,
            owner_name: "Owner".into(),
            timestamp_ms: death_ts,
            kind: BackupType::Death,
            dimension: "minecraft:overworld".into(),
            pos: [4, 64, 4],
            total_xp: 25,
            items: vec![],
        };
        assert!(epitaphs.persist_backup(&host, death_rec.clone(), cfg));
        assert_eq!(
            epitaphs.load_backup(&host, uuid, death_ts, BackupType::Death),
            Some(death_rec.clone())
        );

        epitaphs.invalidate_backup(&host, uuid, death_ts);
        assert!(epitaphs
            .load_backup(&host, uuid, death_ts, BackupType::Death)
            .is_none());
        let old = epitaphs
            .load_backup(&host, uuid, death_ts, BackupType::OldDeath)
            .expect("invalidated death backup should exist as old_");
        assert_eq!(old.total_xp, 25);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fallback_backup_invalidation_and_claim_access_rules() {
        let epitaphs = Epitaphs::default();
        let host = FakeHost::new(); // no world_dir -> uses fallback_backups
        let owner_uuid = 0x1111_u128;
        let thief_uuid = 0x2222_u128;
        let ts = 1_700_000_000_000_i64;
        let pos = [4, 64, 4];

        epitaphs.state.lock().unwrap().fallback_backups.insert(
            (owner_uuid, ts),
            BackupRecord {
                owner_uuid,
                owner_name: "Owner".into(),
                timestamp_ms: ts,
                kind: BackupType::Death,
                dimension: "minecraft:overworld".into(),
                pos,
                total_xp: 40,
                items: vec![],
            },
        );

        assert_eq!(
            rules::evaluate_grave_access(thief_uuid, 0, owner_uuid, "Owner"),
            AccessDecision::Denied {
                owner_name: "Owner".into()
            }
        );
        assert_eq!(
            rules::evaluate_grave_access(owner_uuid, 0, owner_uuid, "Owner"),
            AccessDecision::Owner
        );
        assert_eq!(
            rules::evaluate_grave_access(thief_uuid, 2, owner_uuid, "Owner"),
            AccessDecision::OpBypass
        );

        assert!(epitaphs
            .load_backup(&host, owner_uuid, ts, BackupType::Death)
            .is_some());
        epitaphs.invalidate_backup(&host, owner_uuid, ts);
        assert!(epitaphs
            .load_backup(&host, owner_uuid, ts, BackupType::Death)
            .is_none());
        assert_eq!(
            epitaphs.state.lock().unwrap().fallback_backups[&(owner_uuid, ts)].kind,
            BackupType::OldDeath
        );
    }

    #[test]
    #[ignore = "ABI 1 FakeHost has no block-entity custom data storage, so the merge_data/data roundtrip cannot run in a native unit test"]
    fn block_entity_grave_data_roundtrip_on_fake_host() {
        let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
        use mod_api::prelude::BlockEntitiesHost;
        let mut host = FakeHost::new();
        let level = host.level.level();
        let pos = [7, 64, -3];
        let _ = host.level.block_entity(pos);
        let data = GraveData {
            owner_uuid: 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210_u128,
            owner_name: "Satherov".into(),
            timestamp_ms: 1_712_345_678_901,
        };
        let be = host.block_entity(level, pos).expect("fake block entity");
        let mut tag = Compound::new();
        let uuid_str = rules::format_uuid_dashed(data.owner_uuid);
        tag.insert("uuid".into(), Tag::String(uuid_str.as_str().into()));
        tag.insert("name".into(), Tag::String(data.owner_name.as_str().into()));
        tag.insert("timestamp".into(), Tag::Long(data.timestamp_ms));
        assert!(be.merge_data(&mut host, tag).unwrap_or(false));
        let loaded = game::read_grave_data(&host, level, pos).expect("grave data should roundtrip");
        assert_eq!(loaded, data);
    }

    #[test]
    fn living_death_ignores_non_player_entities() {
        let epitaphs = Epitaphs::default();
        let mut host = FakeHost::new();
        let source = HurtSource {
            damage_type: "minecraft:generic",
            causing: 0,
            direct: 0,
            position: None,
        };
        let mut event = LivingDeathEvent {
            entity: 123,
            kind: "minecraft:zombie",
            source: &source,
            weapon: None,
            cancelled: false,
        };
        assert_eq!(epitaphs.living_death(&mut host, &mut event), Flow::Continue);
        assert!(!event.cancelled);
    }

    #[test]
    fn living_death_ignores_cancelled_event() {
        let epitaphs = Epitaphs::default();
        let mut host = FakeHost::new();
        let level = host.level.level();
        let uuid = 0xaaaa_u128;
        host.players.join(uuid, 42, level);
        let source = HurtSource {
            damage_type: "minecraft:generic",
            causing: 0,
            direct: 0,
            position: None,
        };
        let mut event = LivingDeathEvent {
            entity: 42,
            kind: "minecraft:player",
            source: &source,
            weapon: None,
            cancelled: true,
        };
        assert_eq!(epitaphs.living_death(&mut host, &mut event), Flow::Continue);
        assert!(epitaphs.state.lock().unwrap().fallback_backups.is_empty());
        assert!(epitaphs.state.lock().unwrap().suppressed_xp_entities.is_empty());
    }

    #[test]
    fn living_experience_drop_and_drops_suppressed_only_when_marked() {
        let epitaphs = Epitaphs::default();
        let mut host = FakeHost::new();
        let player_uuid = 0xbeef_u128;
        {
            let mut s = epitaphs.state.lock().unwrap();
            s.suppressed_xp_entities.insert(10, player_uuid);
            s.suppressed_drop_entities.insert(10, player_uuid);
        }

        // Unmarked player entity continues normally.
        let mut other_xp = LivingExperienceDropEvent {
            entity: 99,
            kind: "minecraft:player",
            attacking_player: None,
            original: 20,
            amount: 20,
            cancelled: false,
        };
        assert_eq!(
            epitaphs.living_experience_drop(&mut host, &mut other_xp),
            Flow::Continue
        );
        assert!(!other_xp.cancelled);

        // Marked player entity cancels XP orb drop once.
        let mut xp_ev = LivingExperienceDropEvent {
            entity: 10,
            kind: "minecraft:player",
            attacking_player: None,
            original: 50,
            amount: 50,
            cancelled: false,
        };
        assert_eq!(
            epitaphs.living_experience_drop(&mut host, &mut xp_ev),
            Flow::Cancel
        );
        assert!(xp_ev.cancelled);

        // Second event for same entity is no longer suppressed.
        let mut xp_ev2 = LivingExperienceDropEvent {
            entity: 10,
            kind: "minecraft:player",
            attacking_player: None,
            original: 50,
            amount: 50,
            cancelled: false,
        };
        assert_eq!(
            epitaphs.living_experience_drop(&mut host, &mut xp_ev2),
            Flow::Continue
        );
        assert!(!xp_ev2.cancelled);

        // Marked player entity cancels living_drops and clears drops list.
        let source = HurtSource {
            damage_type: "minecraft:generic",
            causing: 0,
            direct: 0,
            position: None,
        };
        let mut drops = Vec::new();
        let mut drop_ev = LivingDropsEvent {
            entity: 10,
            kind: "minecraft:player",
            player: Some(player_uuid),
            source: &source,
            recently_hit: false,
            drops: &mut drops,
            cancelled: false,
        };
        assert_eq!(epitaphs.living_drops(&mut host, &mut drop_ev), Flow::Cancel);
        assert!(drop_ev.cancelled);
        assert!(drop_ev.drops.is_empty());

        // Respawn clears any leftover suppression markers.
        epitaphs
            .state
            .lock()
            .unwrap()
            .suppressed_xp_entities
            .insert(77, player_uuid);
        let mut respawn = PlayerRespawnedEvent {
            player: player_uuid,
            name: "Owner",
        };
        epitaphs.player_respawned(&mut host, &mut respawn);
        assert!(epitaphs.state.lock().unwrap().suppressed_xp_entities.is_empty());
    }

    #[test]
    fn acting_player_creative_check_uses_exact_actor_not_other_online_players() {
        use mod_api::prelude::ServicesServerHost;
        let mut host = FakeHost::new();
        let level = host.level.level();

        let survival_uuid = 0x1001_u128;
        let creative_uuid = 0x1002_u128;
        host.players.join(survival_uuid, 1, level);
        host.players.join(creative_uuid, 2, level).creative = true;

        // No acting player -> denied.
        host.players.acting = None;
        let (actor, creative) = game::acting_player_is_creative(&host);
        assert!(actor.is_none());
        assert!(!creative);

        // Exact acting player is returned from host.players().acting_player().
        host.players.acting = Some(survival_uuid);
        assert_eq!(
            host.players().acting_player().map(|p| p.uuid()),
            Some(survival_uuid)
        );
        host.players.acting = Some(creative_uuid);
        assert_eq!(
            host.players().acting_player().map(|p| p.uuid()),
            Some(creative_uuid)
        );
        // Online player enumeration finds both via server_players() without scanning dimensions.
        assert_eq!(game::all_online_players(&host).len(), 2);
    }

    #[test]
    fn rich_text_links_preserve_plain_text_and_attach_click_events() {
        use mod_api::text::TextClick;
        let grave = game::grave_created_text("minecraft:overworld", [10, 100, -5]);
        assert_eq!(
            grave.plain(),
            "Created a grave with your items at [10, 100, -5]"
        );
        assert_eq!(grave.style.color.as_deref(), Some("green"));
        assert_eq!(
            grave.children[0].style.click,
            Some(TextClick::SuggestCommand(
                "/execute in minecraft:overworld run tp @s 10 100 -5".into()
            ))
        );

        let info = game::highlight_info_text();
        assert_eq!(
            info.plain(),
            "Use [/epitaphs highlight latest] to find your way back to your grave"
        );
        assert_eq!(
            info.children[0].style.click,
            Some(TextClick::SuggestCommand("/epitaphs highlight latest".into()))
        );

        let uuid = 0x0000_0000_0000_0000_0000_0000_0000_0001_u128;
        let uuid_txt = game::uuid_result_text("Steve", uuid);
        assert_eq!(
            uuid_txt.plain(),
            "Player Steve has the following uuid 00000000-0000-0000-0000-000000000001"
        );
        assert_eq!(
            uuid_txt.children[0].style.click,
            Some(TextClick::CopyToClipboard(
                "00000000-0000-0000-0000-000000000001".into()
            ))
        );

        let file_txt = game::file_entry_text("death_42.epb", BackupType::Death, 42, false, "Steve");
        assert_eq!(file_txt.plain(), " - death_42.epb (death_42)");
        assert_eq!(
            file_txt.children[0].style.click,
            Some(TextClick::SuggestCommand(
                "/epitaphs recover player Steve 42".into()
            ))
        );
    }

    #[test]
    fn files_command_returns_clickable_recover_link_for_persisted_backup() {
        let epitaphs = Epitaphs::default();
        let mut host = FakeHost::new();
        let level = host.level.level();
        let uuid = 0x5555_u128;
        host.players.join(uuid, 7, level).name = "Alice".into();
        let cfg = ServerConfig::default();
        let rec = BackupRecord {
            owner_uuid: uuid,
            owner_name: "Alice".into(),
            timestamp_ms: 1_700_000_000_000,
            kind: BackupType::Save,
            dimension: "minecraft:overworld".into(),
            pos: [0, 100, 0],
            total_xp: 12,
            items: vec![],
        };
        assert!(epitaphs.persist_backup(&host, rec, cfg));

        let op = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        let files = CommandInvocation::new(
            vec!["epitaphs".into(), "files".into(), "player".into()],
            vec![CommandArgument::new(
                "player".into(),
                CommandArgumentValue::String("Alice".into()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        assert_eq!(epitaphs.run_command(&mut host, &op, &files), Some(()));
        assert!(host
            .commands
            .feedback
            .iter()
            .any(|t| t.plain() == "The following backups are available for Alice:"));
        assert!(host.commands.feedback.iter().any(|t| {
            t.plain() == " - save_1700000000000.epb (save_1700000000000)"
                && t.children.first().and_then(|c| c.style.click.as_ref())
                    == Some(&mod_api::text::TextClick::SuggestCommand(
                        "/epitaphs recover player Alice 1700000000000".into(),
                    ))
        }));
    }

    #[test]
    fn save_targets_distinguish_selector_argument_on_shared_literals() {
        let mut host = FakeHost::new();
        let level = host.level.level();
        let alice_uuid = 0x1234_u128;
        host.players.join(alice_uuid, 7, level).name = "Alice".into();
        let alice = game::all_online_players(&host)[0];

        let no_arg = CommandInvocation::new(
            vec!["epitaphs".into(), "save".into()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        assert_eq!(Epitaphs::resolve_save_targets(&host, &no_arg), Ok(None));

        let players_arg = CommandInvocation::new(
            vec!["epitaphs".into(), "save".into()],
            vec![CommandArgument::new(
                "players".into(),
                CommandArgumentValue::Players(vec![alice]),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        assert_eq!(
            Epitaphs::resolve_save_targets(&host, &players_arg),
            Ok(Some(vec![alice]))
        );

        let player_arg = CommandInvocation::new(
            vec!["epitaphs".into(), "save".into()],
            vec![CommandArgument::new(
                "players".into(),
                CommandArgumentValue::Player(alice),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        assert_eq!(
            Epitaphs::resolve_save_targets(&host, &player_arg),
            Ok(Some(vec![alice]))
        );

        let bad_arg = CommandInvocation::new(
            vec!["epitaphs".into(), "save".into()],
            vec![CommandArgument::new(
                "players".into(),
                CommandArgumentValue::Integer(42),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        assert_eq!(Epitaphs::resolve_save_targets(&host, &bad_arg), Err(()));
    }
}
