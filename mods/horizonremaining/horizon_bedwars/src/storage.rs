//! Per-player Survival state snapshot/restore, safe corrupt-file backup,
//! cached skin profile persistence, and BedWars stats/leaderboard summaries.
use crate::keys;
use crate::model::{
    END, ModState, NETHER, OVERWORLD, PlayerRecord, PlayerZone, SavedSurvivalState, ShowcaseSummary,
};
use mod_api::{
    BlockPos, ConfigEntryKind, ConfigFileError, ConfigPath, GameMode, GlobalPos, Identifier,
    ItemStack, LevelRef, PlayerRef, PlayerRespawnConfig, ServerHost,
};
use std::collections::HashMap;

fn player_file_path(uuid: u128) -> Option<ConfigPath> {
    ConfigPath::new(&format!("player_{uuid:032x}.json")).ok()
}

fn parse_uuid_from_filename(name: &str) -> Option<u128> {
    let hex = name.strip_prefix("player_")?.strip_suffix(".json")?;
    if hex.len() != 32 {
        return None;
    }
    u128::from_str_radix(hex, 16).ok()
}

fn backup_corrupt_record(host: &dyn ServerHost, state: &mut ModState, uuid: u128, bytes: &[u8]) {
    if !state.corrupt_backed_up.insert(uuid) {
        return;
    }
    let bak_name = format!("player_{uuid:032x}.corrupt.{}.bak", state.tick);
    if let Ok(bak_path) = ConfigPath::new(&bak_name) {
        if let Err(e) = host.world_data_files().write(&bak_path, bytes) {
            log::error!("horizon_bedwars: failed writing corrupt backup {bak_name}: {e:?}");
        } else {
            log::warn!("horizon_bedwars: backed up corrupt record to {bak_name}");
        }
    }
}

pub fn load_player_record(
    host: &dyn ServerHost,
    state: &mut ModState,
    uuid: u128,
    name: &str,
    cached_textures: Option<(String, Option<String>)>,
) {
    let mut read_failed = false;
    let record = if let Some(path) = player_file_path(uuid) {
        match host.world_data_files().read(&path) {
            Ok(bytes) => match serde_json::from_slice::<PlayerRecord>(&bytes) {
                Ok(rec) => rec,
                Err(e) => {
                    log::error!(
                        "horizon_bedwars: corrupt player record {uuid:032x} ({e}); backing up and marking read-only!"
                    );
                    backup_corrupt_record(host, state, uuid, &bytes);
                    read_failed = true;
                    PlayerRecord::default()
                }
            },
            Err(ConfigFileError::NotFound) => PlayerRecord::default(),
            Err(e) => {
                log::error!(
                    "horizon_bedwars: failed reading player record {uuid:032x}: {e:?}; marking read-only!"
                );
                read_failed = true;
                PlayerRecord::default()
            }
        }
    } else {
        PlayerRecord::default()
    };

    if read_failed {
        state.corrupt_records.insert(uuid);
    } else {
        state.corrupt_records.remove(&uuid);
    }

    let mut record = record;
    if let Some(prev) = record.last_zone {
        log::debug!("horizon_bedwars: loaded {name} ({uuid:032x}), last_zone={prev:?}");
    }
    record.name = name.to_string();
    if let Some((val, sig)) = cached_textures {
        record.profile_textures_value = Some(val);
        record.profile_textures_signature = sig;
    }
    update_showcase_summary(state, uuid, &record);
    state.player_records.insert(uuid, record);
}

pub fn save_player_record(host: &dyn ServerHost, state: &ModState, uuid: u128) -> bool {
    if state.corrupt_records.contains(&uuid) {
        log::warn!(
            "horizon_bedwars: refusing to overwrite corrupt/unreadable player record {uuid:032x}"
        );
        return false;
    }
    let Some(record) = state.player_records.get(&uuid) else {
        return false;
    };
    let Some(path) = player_file_path(uuid) else {
        return false;
    };
    match serde_json::to_vec_pretty(record) {
        Ok(bytes) => match host.world_data_files().write(&path, &bytes) {
            Ok(()) => true,
            Err(e) => {
                log::warn!("horizon_bedwars: failed writing player record {uuid:032x}: {e:?}");
                false
            }
        },
        Err(e) => {
            log::warn!("horizon_bedwars: failed serializing player record {uuid:032x}: {e}");
            false
        }
    }
}

pub fn update_showcase_summary(state: &mut ModState, uuid: u128, rec: &PlayerRecord) {
    let summary = ShowcaseSummary {
        uuid,
        name: rec.name.clone(),
        bw_wins: rec.bw_wins,
        bw_kills: rec.bw_kills,
        bw_beds: rec.bw_beds,
        textures_value: rec.profile_textures_value.clone(),
        textures_signature: rec.profile_textures_signature.clone(),
    };
    if let Some(existing) = state.cached_showcase_summaries.iter_mut().find(|s| s.uuid == uuid) {
        *existing = summary;
    } else {
        state.cached_showcase_summaries.push(summary);
    }
}

pub fn game_mode_to_str(mode: GameMode) -> &'static str {
    match mode {
        GameMode::Survival => "survival",
        GameMode::Creative => "creative",
        GameMode::Adventure => "adventure",
        GameMode::Spectator => "spectator",
    }
}

pub fn str_to_game_mode(s: &str) -> GameMode {
    match s {
        "creative" => GameMode::Creative,
        "adventure" => GameMode::Adventure,
        "spectator" => GameMode::Spectator,
        _ => GameMode::Survival,
    }
}

pub fn is_survival_dimension(dim: &str) -> bool {
    matches!(dim, OVERWORLD | NETHER | END)
}

pub fn find_level(host: &dyn ServerHost, id: &str) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|lvl| lvl.dimension().id(host).as_deref() == Some(id))
}

fn reset_player_vitals_and_status(host: &mut dyn ServerHost, player: PlayerRef) {
    let ent = player.entity();
    let _ = ent.clear_fire(host);
    let _ = ent.reset_fall_distance(host);
    let _ = player.set_velocity(host, [0.0, 0.0, 0.0]);
    if let Some(max_air) = ent.max_air_supply(host) {
        let _ = ent.set_air_supply(host, max_air);
    }
    let _ = player.set_experience_levels(host, 0);
    let _ = player.set_experience_points(host, 0);
    if let Some(lv) = host.living(ent) {
        let _ = lv.set_absorption(host, 0.0);
        let _ = lv.set_health(host, 20.0);
        let _ = lv.remove_all_effects(host);
    }
    let _ = player.set_food_level(host, 20);
    let _ = player.set_saturation(host, 5.0);
    let _ = player.set_exhaustion(host, 0.0);
    let _ = player.set_selected_slot(host, 0);
}

/// Clears inventory, armor, offhand, vitals, effects, and XP **WITHOUT touching the Ender Chest**.
/// Used for in-match BedWars death & respawn so Ender Chest items persist during a match!
pub fn clear_player_inventory_only(host: &mut dyn ServerHost, state: &mut ModState, player: PlayerRef) {
    let uuid = player.uuid();
    host.close_menu(uuid);
    state.open_menus.remove(&uuid);
    let _ = player.take_inventory(host);
    reset_player_vitals_and_status(host, player);
}

/// Full player reset including Ender Chest (used ONLY on mode switch, match start, match end, and arena reset).
pub fn clear_player_completely(host: &mut dyn ServerHost, state: &mut ModState, player: PlayerRef) {
    let uuid = player.uuid();
    host.close_menu(uuid);
    state.open_menus.remove(&uuid);
    let _ = player.take_inventory(host);
    for slot in 0..27u32 {
        let _ = player.set_ender_chest_slot(host, slot, None);
    }
    reset_player_vitals_and_status(host, player);
}

/// Captures the player's entire Survival state (inventory, armor, offhand, ender chest, stats,
/// effects, fire/fall/velocity, position, respawn config) and clears their runtime inventory
/// so Lobby/BedWars items never mix with Survival.
pub fn snapshot_and_clear_survival(
    host: &mut dyn ServerHost,
    state: &mut ModState,
    player: PlayerRef,
) -> bool {
    let uuid = player.uuid();
    let name = player.name(host).unwrap_or_else(|| format!("{uuid:032x}"));
    let dim = player
        .dimension(host)
        .map(|d| d.to_string())
        .unwrap_or_default();

    // Safety guard: never overwrite Survival snapshot from a non-survival dimension.
    if !is_survival_dimension(&dim) {
        log::warn!(
            "horizon_bedwars: snapshot_and_clear_survival called for {name} from non-survival dim {dim:?}; refusing overwrite"
        );
        return false;
    }

    // Refuse overwriting Survival snapshot if player's record could not be loaded cleanly.
    if state.corrupt_records.contains(&uuid) {
        log::warn!("horizon_bedwars: refusing Survival snapshot overwrite for corrupt record {uuid:032x}");
        return false;
    }

    // Close open menus/crafting windows first so carried cursor items return to inventory where possible.
    host.close_menu(uuid);
    state.open_menus.remove(&uuid);

    let pos = match player.entity().position(host) {
        Some(p) if p.iter().all(|v| v.is_finite()) => p,
        other => {
            log::warn!("horizon_bedwars: invalid/missing survival pos for {name}: {other:?}, aborting snapshot");
            return false;
        }
    };
    let rot = match player.entity().rotation(host) {
        Some(r) if r.iter().all(|v| v.is_finite()) => r,
        other => {
            log::warn!("horizon_bedwars: missing survival rot for {name}: {other:?}, defaulting [0,0]");
            [0.0, 0.0]
        }
    };
    let gm = match player.game_mode(host) {
        Some(m) => m,
        None => {
            log::warn!("horizon_bedwars: missing game_mode for {name}, defaulting Survival");
            GameMode::Survival
        }
    };
    let health = match host.living(player.entity()).and_then(|lv| lv.health(host)) {
        Some(h) if h.is_finite() => h,
        other => {
            log::warn!("horizon_bedwars: missing/invalid health for {name}: {other:?}, defaulting 20.0");
            20.0
        }
    };
    let food = player.food(host);
    if food.is_none() {
        log::warn!("horizon_bedwars: missing food for {name}, defaulting 20/5.0/0.0");
    }
    let exp = player.experience(host);
    if exp.is_none() {
        log::warn!("horizon_bedwars: missing experience for {name}, defaulting 0");
    }
    let selected = player.selected_slot(host).unwrap_or_else(|| {
        log::warn!("horizon_bedwars: missing selected_slot for {name}, defaulting 0");
        0
    });

    // Read ender chest first — keep a backup clone in case record write fails later!
    let Some(ender_slots) = player.ender_chest(host) else {
        log::error!("horizon_bedwars: failed reading ender chest for {name}; aborting snapshot to prevent data loss");
        return false;
    };
    let mut ender_chest_snbt = Vec::with_capacity(ender_slots.len());
    for (slot, stack) in &ender_slots {
        if let Some(snbt) = host.item_to_snbt(stack) {
            ender_chest_snbt.push((*slot, snbt));
        } else {
            log::error!(
                "horizon_bedwars: failed serializing ender chest slot {slot} for {name} (item={}); aborting snapshot to prevent loss",
                stack.item().id(host)
            );
            return false;
        }
    }

    // Read & serialize active status effects, fire ticks, fall distance, velocity (sanitize floats!).
    let effects: Vec<(String, i32, i32)> = host
        .living(player.entity())
        .and_then(|lv| lv.effects(host))
        .unwrap_or_default()
        .into_iter()
        .map(|eff| (eff.id.id(host), eff.duration, eff.amplifier))
        .collect();
    let fire_ticks = player.entity().fire_ticks(host);
    let fall_distance = Some(0.0f64);
    let velocity = player.entity().velocity(host).filter(|v| v.iter().all(|x| x.is_finite()));

    // Atomically take all 43 inventory slots (0..35 main, 36..39 armor, 40 offhand, 41 body, 42 saddle).
    let inv_slots = match player.take_inventory(host) {
        Ok(slots) => slots,
        Err(e) => {
            log::error!("horizon_bedwars: take_inventory failed for {name}: {e:?}; aborting snapshot");
            return false;
        }
    };
    let mut inventory_snbt = Vec::with_capacity(inv_slots.len());
    let mut restore_on_fail = false;
    for (slot, stack) in &inv_slots {
        if let Some(snbt) = host.item_to_snbt(stack) {
            inventory_snbt.push((*slot, snbt));
        } else {
            log::error!(
                "horizon_bedwars: could not serialize survival slot {slot} for {name} (item={}); rolling back!",
                stack.item().id(host)
            );
            restore_on_fail = true;
            break;
        }
    }
    if restore_on_fail {
        for (slot, stack) in inv_slots {
            let _ = player.set_inventory_slot(host, slot, Some(stack));
        }
        return false;
    }

    // Validate respawn_dimension belongs to Survival dimensions only!
    let (respawn_dimension, respawn_pos, respawn_yaw, respawn_forced) =
        match player.respawn_config(host).flatten() {
            Some(cfg) => {
                let rdim = cfg.position.dimension().to_string();
                if is_survival_dimension(&rdim) {
                    let bp = cfg.position.pos();
                    let ry = if cfg.yaw.is_finite() { cfg.yaw } else { 0.0 };
                    (Some(rdim), Some([bp.x, bp.y, bp.z]), ry, cfg.forced)
                } else {
                    log::warn!(
                        "horizon_bedwars: skipping non-survival respawn_dimension '{rdim}' for {name}"
                    );
                    (None, None, 0.0, false)
                }
            }
            None => (None, None, 0.0, false),
        };

    let sat = food
        .as_ref()
        .map(|f| if f.saturation.is_finite() { f.saturation.clamp(0.0, 20.0) } else { 5.0 })
        .unwrap_or(5.0);
    let exh = food
        .as_ref()
        .map(|f| if f.exhaustion.is_finite() { f.exhaustion.max(0.0) } else { 0.0 })
        .unwrap_or(0.0);
    let prog = exp.as_ref().map(|e| {
        if e.progress.is_finite() { e.progress.clamp(0.0, 0.9999) } else { 0.0 }
    });

    let saved = SavedSurvivalState {
        dimension: dim,
        position: pos,
        rotation: rot,
        game_mode: game_mode_to_str(gm).to_string(),
        health,
        food_level: food.as_ref().map(|f| f.level).unwrap_or(20),
        saturation: sat,
        exhaustion: exh,
        exp_level: exp.as_ref().map(|e| e.level).unwrap_or(0),
        exp_points: 0,
        exp_progress: prog,
        selected_slot: selected.min(8),
        inventory_snbt,
        ender_chest_snbt,
        respawn_dimension,
        respawn_pos,
        respawn_yaw,
        respawn_forced,
        effects,
        fire_ticks,
        fall_distance,
        velocity,
    };

    let prev_survival = state.player_records.get(&uuid).and_then(|r| r.survival.clone());
    let rec_snapshot = {
        let rec = state.player_records.entry(uuid).or_insert_with(|| PlayerRecord {
            name: name.clone(),
            ..Default::default()
        });
        rec.name = name;
        rec.survival = Some(saved);
        rec.clone()
    };
    if !save_player_record(host, state, uuid) {
        // Roll back memory & live inventory if disk persist failed!
        if let Some(rec) = state.player_records.get_mut(&uuid) {
            rec.survival = prev_survival;
        }
        for (slot, stack) in inv_slots {
            let _ = player.set_inventory_slot(host, slot, Some(stack));
        }
        return false;
    }

    // Clear ender chest ONLY after disk persist succeeded!
    for slot in 0..27u32 {
        let _ = player.set_ender_chest_slot(host, slot, None);
    }
    update_showcase_summary(state, uuid, &rec_snapshot);
    reset_player_vitals_and_status(host, player);
    true
}

fn xp_needed_for_level(level: i32) -> i32 {
    if level >= 30 {
        112 + (level - 30) * 9
    } else if level >= 15 {
        37 + (level - 15) * 5
    } else {
        7 + level.max(0) * 2
    }
}

/// Restores a player back into Survival mode and their saved Survival state (or Overworld spawn if first time).
pub fn restore_survival(host: &mut dyn ServerHost, state: &mut ModState, player: PlayerRef) -> bool {
    let uuid = player.uuid();
    let saved_opt = state
        .player_records
        .get(&uuid)
        .and_then(|r| r.survival.clone());

    match saved_opt {
        Some(saved) => {
            let target_dim = if is_survival_dimension(&saved.dimension) {
                saved.dimension.as_str()
            } else {
                log::warn!("horizon_bedwars: invalid saved dimension '{}' for {uuid:032x}, using overworld", saved.dimension);
                OVERWORLD
            };
            let pos = if saved.position.iter().all(|v| v.is_finite()) {
                saved.position
            } else {
                [0.5, 80.0, 0.5]
            };
            let rot = if saved.rotation.iter().all(|v| v.is_finite()) {
                saved.rotation
            } else {
                [0.0, 0.0]
            };
            // Teleport FIRST before wiping Lobby/BedWars items, sidebar, or time!
            if !player.entity().teleport_to_level(host, target_dim, pos, Some(rot)) {
                log::error!("horizon_bedwars: failed teleporting {uuid:032x} to survival dim {target_dim}");
                let _ = player.tell(host, keys::colored("返回生存世界失败，请稍后重试！", "red"));
                return false;
            }
            clear_player_completely(host, state, player);
            let _ = player.set_sidebar(host, None);
            let _ = player.reset_time(host);
            let _ = player.set_game_mode(host, str_to_game_mode(&saved.game_mode));

            for (slot, snbt) in &saved.inventory_snbt {
                if let Some(stack) = host.item_from_snbt(snbt) {
                    let _ = player.set_inventory_slot(host, *slot, Some(stack));
                } else {
                    log::warn!("horizon_bedwars: failed restoring survival slot {slot} for {uuid:032x}");
                }
            }
            for (slot, snbt) in &saved.ender_chest_snbt {
                if let Some(stack) = host.item_from_snbt(snbt) {
                    let _ = player.set_ender_chest_slot(host, *slot, Some(stack));
                } else {
                    log::warn!("horizon_bedwars: failed restoring ender chest slot {slot} for {uuid:032x}");
                }
            }
            let _ = player.set_selected_slot(host, saved.selected_slot.min(8));
            // Restore effects BEFORE set_health so health_boost max HP applies properly!
            if let Some(lv) = host.living(player.entity()) {
                for (eid, dur, amp) in &saved.effects {
                    if let Some(eff) = keys::make_effect(eid, *dur, *amp, true) {
                        let _ = lv.add_effect(host, &eff);
                    }
                }
                let hp = if saved.health.is_finite() { saved.health.max(1.0) } else { 20.0 };
                let _ = lv.set_health(host, hp.min(40.0));
            }
            if let Some(ft) = saved.fire_ticks {
                if ft > 0 {
                    let _ = player.entity().set_remaining_fire_ticks(host, ft);
                }
            }
            if let Some(fd) = saved.fall_distance {
                if fd.is_finite() && fd > 0.0 {
                    let _ = player.entity().set_fall_distance(host, fd);
                }
            }
            if let Some(vel) = saved.velocity {
                if vel.iter().all(|v| v.is_finite()) {
                    let _ = player.set_velocity(host, vel);
                }
            }
            let _ = player.set_food_level(host, saved.food_level.clamp(0, 20));
            let _ = player.set_saturation(
                host,
                if saved.saturation.is_finite() { saved.saturation.clamp(0.0, 20.0) } else { 5.0 },
            );
            let _ = player.set_exhaustion(
                host,
                if saved.exhaustion.is_finite() { saved.exhaustion.max(0.0) } else { 0.0 },
            );
            let lvl = saved.exp_level.max(0);
            let _ = player.set_experience_levels(host, lvl);
            let need = xp_needed_for_level(lvl).max(1);
            let pts = if let Some(prog) = saved.exp_progress {
                if prog.is_finite() {
                    (prog.clamp(0.0, 0.9999) * need as f32).round().clamp(0.0, (need - 1) as f32) as i32
                } else {
                    0
                }
            } else {
                saved.exp_points.max(0).min(need - 1)
            };
            let _ = player.set_experience_points(host, pts);

            let mut set_respawn = false;
            if let (Some(rdim), Some(rpos)) = (&saved.respawn_dimension, saved.respawn_pos) {
                if is_survival_dimension(rdim) {
                    if let Ok(ident) = Identifier::parse(rdim) {
                        let ry = if saved.respawn_yaw.is_finite() { saved.respawn_yaw } else { 0.0 };
                        let cfg = PlayerRespawnConfig {
                            position: GlobalPos::new(
                                ident,
                                BlockPos {
                                    x: rpos[0],
                                    y: rpos[1],
                                    z: rpos[2],
                                },
                            ),
                            yaw: ry,
                            forced: saved.respawn_forced,
                        };
                        let _ = player.set_respawn_config(host, Some(cfg));
                        set_respawn = true;
                    }
                } else {
                    log::warn!(
                        "horizon_bedwars: stripped corrupted respawn_dimension '{rdim}' on restore for {uuid:032x}"
                    );
                }
            }
            if !set_respawn {
                let _ = player.set_respawn_config(host, None);
            }
        }
        None => {
            let spawn = find_level(host, OVERWORLD)
                .and_then(|l| l.respawn_data(host))
                .map(|r| {
                    (
                        [r.pos[0] as f64 + 0.5, r.pos[1] as f64 + 1.0, r.pos[2] as f64 + 0.5],
                        [r.yaw, r.pitch],
                    )
                })
                .unwrap_or(([0.5, 80.0, 0.5], [0.0, 0.0]));
            if !player
                .entity()
                .teleport_to_level(host, OVERWORLD, spawn.0, Some(spawn.1))
            {
                log::error!("horizon_bedwars: failed teleporting new survival player {uuid:032x} to overworld");
                return false;
            }
            clear_player_completely(host, state, player);
            let _ = player.set_sidebar(host, None);
            let _ = player.reset_time(host);
            let _ = player.set_game_mode(host, GameMode::Survival);
            if let Some(lv) = host.living(player.entity()) {
                let _ = lv.set_health(host, 20.0);
            }
            let _ = player.set_food_level(host, 20);
            let _ = player.set_respawn_config(host, None);
        }
    }

    state.zones.insert(uuid, PlayerZone::Survival);
    if let Some(rec) = state.player_records.get_mut(&uuid) {
        rec.last_zone = Some(PlayerZone::Survival);
    }
    save_player_record(host, state, uuid);
    true
}

/// Loads lightweight Showcase leaderboard summaries keyed by **UUID** (immune to name changes / collisions).
/// Scans disk once per server start (or when `cached_showcase_loaded` is false) and overlays live memory updates.
pub fn load_showcase_summaries(host: &dyn ServerHost, state: &mut ModState) -> Vec<ShowcaseSummary> {
    if !state.cached_showcase_loaded {
        let mut by_uuid: HashMap<u128, ShowcaseSummary> = HashMap::new();
        let root = ConfigPath::root();
        let mut after: Option<String> = None;
        loop {
            let Ok(entries) = host.world_data_files().list(&root, after.as_deref(), 256) else {
                break;
            };
            if entries.is_empty() {
                break;
            }
            for entry in &entries {
                if entry.stat.kind != ConfigEntryKind::File {
                    continue;
                }
                let Some(uuid) = parse_uuid_from_filename(&entry.name) else {
                    continue;
                };
                if let Ok(path) = ConfigPath::new(&entry.name) {
                    match host.world_data_files().read(&path) {
                        Ok(bytes) => match serde_json::from_slice::<PlayerRecord>(&bytes) {
                            Ok(rec) if !rec.name.is_empty() => {
                                by_uuid.insert(
                                    uuid,
                                    ShowcaseSummary {
                                        uuid,
                                        name: rec.name,
                                        bw_wins: rec.bw_wins,
                                        bw_kills: rec.bw_kills,
                                        bw_beds: rec.bw_beds,
                                        textures_value: rec.profile_textures_value,
                                        textures_signature: rec.profile_textures_signature,
                                    },
                                );
                            }
                            Ok(_) => {}
                            Err(e) => {
                                log::warn!("horizon_bedwars: skipping corrupt record {}: {e}", entry.name);
                            }
                        },
                        Err(e) => {
                            log::warn!("horizon_bedwars: failed reading {} for showcase: {e:?}", entry.name);
                        }
                    }
                }
            }
            after = entries.last().map(|e| e.name.clone());
            if entries.len() < 256 {
                break;
            }
        }
        state.cached_showcase_summaries = by_uuid.into_values().collect();
        state.cached_showcase_loaded = true;
    }

    // Overlay fresh in-memory summary fields without cloning `SavedSurvivalState`!
    let updates: Vec<ShowcaseSummary> = state
        .player_records
        .iter()
        .filter(|(_, r)| !r.name.is_empty())
        .map(|(&u, r)| ShowcaseSummary {
            uuid: u,
            name: r.name.clone(),
            bw_wins: r.bw_wins,
            bw_kills: r.bw_kills,
            bw_beds: r.bw_beds,
            textures_value: r.profile_textures_value.clone(),
            textures_signature: r.profile_textures_signature.clone(),
        })
        .collect();
    for summary in updates {
        if let Some(existing) = state
            .cached_showcase_summaries
            .iter_mut()
            .find(|s| s.uuid == summary.uuid)
        {
            *existing = summary;
        } else {
            state.cached_showcase_summaries.push(summary);
        }
    }
    state.cached_showcase_summaries.clone()
}

pub fn set_player_slot(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    slot: u32,
    stack: Option<ItemStack>,
) {
    let _ = player.set_inventory_slot(host, slot, stack);
}
