//! Configurable Lobby Hub (`horizon_bedwars:lobby`), Player Showcase & Leaderboards (with cached player skins!),
//! NPC drift auto-recovery, and mode switching (`Survival <-> Lobby <-> BedWars`).
use crate::arena::{
    block_matches, clear_old_npcs, cmd_ok, fnv1a_hash, refresh_npc_ids, set_block,
    spawn_frozen_villager, validate_rle_line,
};
use crate::keys;
use crate::model::{
    ARENA_LEVEL, DEFAULT_HUB_ID, FIXED_DAY_TICKS, GamePhase, HUB_ITEM_BEDWARS, HUB_ITEM_MENU,
    HUB_ITEM_SURVIVAL, HubConfig, LOBBY_LEVEL, ModState, PlayerZone,
};
use crate::storage::{
    clear_player_completely, find_level, load_showcase_summaries, restore_survival,
    save_player_record, set_player_slot, snapshot_and_clear_survival,
};
use mod_api::{
    ConfigEntryKind, ConfigPath, ConsoleLevel, GameMode, PlayerRef, ServerHost, Sidebar,
    SidebarLine, SoundSource,
};

const ACTIVE_HUB_FILE: &str = "active_hub.txt";
const HUB_FILLS_PER_TICK: usize = 300;
const MAX_HUB_RLE_LINES: usize = 200_000;
pub const BUILTIN_HUBS: &[&str] = &[DEFAULT_HUB_ID];

fn hub_marker_name(hub_id: &str) -> String {
    format!("hub_{hub_id}_v3.done")
}

fn legacy_hub_marker_names(hub_id: &str) -> [String; 2] {
    [format!("hub_{hub_id}.done"), format!("hub_{hub_id}_v2.done")]
}

fn expected_hub_signature(host: &dyn ServerHost, hub_id: &str, cfg: &HubConfig) -> String {
    let ver = cfg.version.as_deref().unwrap_or("v3");
    let cfg_bytes = ConfigPath::new(&format!("hubs/{hub_id}/config.json"))
        .ok()
        .and_then(|p| host.world_data_files().read(&p).ok())
        .or_else(|| (hub_id == DEFAULT_HUB_ID).then(|| crate::builtin_hub::DEFAULT_HUB_CONFIG.as_bytes().to_vec()))
        .unwrap_or_default();
    let rle_bytes = read_hub_rle(host, hub_id).map(|s| s.into_bytes()).unwrap_or_default();
    let mut h = fnv1a_hash(&cfg_bytes);
    h ^= fnv1a_hash(&rle_bytes).rotate_left(17);
    format!("{hub_id}|{ver}|{h:016x}")
}

fn union_bounds(a: ([i32; 3], [i32; 3]), b: ([i32; 3], [i32; 3])) -> ([i32; 3], [i32; 3]) {
    (
        [a.0[0].min(b.0[0]), a.0[1].min(b.0[1]), a.0[2].min(b.0[2])],
        [a.1[0].max(b.1[0]), a.1[1].max(b.1[1]), a.1[2].max(b.1[2])],
    )
}

pub fn load_active_hub_id(host: &dyn ServerHost) -> String {
    if let Ok(path) = ConfigPath::new(ACTIVE_HUB_FILE) {
        if let Ok(bytes) = host.world_data_files().read(&path) {
            if let Ok(s) = String::from_utf8(bytes) {
                let id = s.trim();
                if keys::is_safe_slug(id) {
                    return id.to_string();
                }
            }
        }
    }
    DEFAULT_HUB_ID.to_string()
}

pub fn save_active_hub_id(host: &dyn ServerHost, hub_id: &str) {
    if !keys::is_safe_slug(hub_id) {
        return;
    }
    if let Ok(path) = ConfigPath::new(ACTIVE_HUB_FILE) {
        let _ = host.world_data_files().write(&path, format!("{hub_id}\n").as_bytes());
    }
}

pub fn list_available_hubs(host: &dyn ServerHost) -> Vec<String> {
    let mut ids: Vec<String> = BUILTIN_HUBS.iter().map(|s| (*s).to_string()).collect();
    if let Ok(folder) = ConfigPath::new("hubs") {
        let mut after: Option<String> = None;
        loop {
            let Ok(entries) = host.world_data_files().list(&folder, after.as_deref(), 128) else {
                break;
            };
            if entries.is_empty() {
                break;
            }
            for entry in &entries {
                if entry.stat.kind == ConfigEntryKind::Folder
                    && keys::is_safe_slug(&entry.name)
                    && !ids.contains(&entry.name)
                    && load_hub_config_by_id(host, &entry.name).is_some()
                {
                    ids.push(entry.name.clone());
                }
            }
            after = entries.last().map(|e| e.name.clone());
            if entries.len() < 128 {
                break;
            }
        }
    }
    ids
}

pub fn validate_hub_config(cfg: &HubConfig) -> Result<(), String> {
    let bmin = [
        cfg.build_bounds.min[0].min(cfg.build_bounds.max[0]),
        cfg.build_bounds.min[1].min(cfg.build_bounds.max[1]),
        cfg.build_bounds.min[2].min(cfg.build_bounds.max[2]),
    ];
    let bmax = [
        cfg.build_bounds.min[0].max(cfg.build_bounds.max[0]),
        cfg.build_bounds.min[1].max(cfg.build_bounds.max[1]),
        cfg.build_bounds.min[2].max(cfg.build_bounds.max[2]),
    ];
    if (bmax[0] as i64 - bmin[0] as i64 + 1) > 1024
        || (bmax[2] as i64 - bmin[2] as i64 + 1) > 1024
        || (bmax[1] as i64 - bmin[1] as i64 + 1) > 512
    {
        return Err("大厅 build_bounds 范围过大".to_string());
    }
    if !cfg.void_y.is_finite()
        || !cfg.spawn.pos.iter().all(|v| v.is_finite())
        || !cfg.spawn.yaw.is_finite()
        || !cfg.spawn.pitch.is_finite()
    {
        return Err("大厅 spawn/void_y 含非法数值".to_string());
    }
    if cfg.void_y >= cfg.spawn.pos[1] {
        return Err("大厅 void_y >= spawn.y".to_string());
    }
    let mut tags = std::collections::HashSet::new();
    for npc in &cfg.npcs {
        if !keys::is_safe_slug(&npc.tag) || !tags.insert(&npc.tag) {
            return Err(format!("大厅 NPC tag 非法或重复: {:?}", npc.tag));
        }
        if !npc.pos.iter().all(|v| v.is_finite()) || !npc.yaw.is_finite() {
            return Err(format!("大厅 NPC '{}' 坐标含非法数值", npc.tag));
        }
    }
    for s in &cfg.showcase_slots {
        if !s.pos.iter().all(|v| v.is_finite())
            || !s.board_pos.iter().all(|v| v.is_finite())
            || !s.yaw.is_finite()
        {
            return Err("大厅 showcase_slots 坐标含非法数值".to_string());
        }
    }
    Ok(())
}

pub fn load_hub_config_by_id(host: &dyn ServerHost, hub_id: &str) -> Option<HubConfig> {
    if !keys::is_safe_slug(hub_id) {
        log::warn!("horizon_bedwars: rejected unsafe hub_id {hub_id:?}");
        return None;
    }
    let custom_cfg = format!("hubs/{hub_id}/config.json");
    if let Ok(path) = ConfigPath::new(&custom_cfg) {
        match host.world_data_files().read(&path) {
            Ok(bytes) => match serde_json::from_slice::<HubConfig>(&bytes) {
                Ok(cfg) => match validate_hub_config(&cfg) {
                    Ok(()) => return Some(cfg),
                    Err(e) => {
                        log::error!("horizon_bedwars: invalid custom hub config '{hub_id}': {e}");
                        return None;
                    }
                },
                Err(e) => {
                    log::error!("horizon_bedwars: failed parsing custom hub config '{hub_id}': {e}");
                    return None;
                }
            },
            Err(mod_api::ConfigFileError::NotFound) => {}
            Err(e) => {
                log::warn!("horizon_bedwars: error reading custom hub config '{hub_id}': {e:?}");
            }
        }
    }
    let cfg = HubConfig::embedded(hub_id)?;
    if let Err(e) = validate_hub_config(&cfg) {
        log::error!("horizon_bedwars: invalid embedded hub config '{hub_id}': {e}");
        return None;
    }
    Some(cfg)
}

fn read_hub_rle(host: &dyn ServerHost, hub_id: &str) -> Option<String> {
    if !keys::is_safe_slug(hub_id) {
        return None;
    }
    let custom_rle = format!("hubs/{hub_id}/hub.rle");
    if let Ok(path) = ConfigPath::new(&custom_rle) {
        if let Ok(bytes) = host.world_data_files().read(&path) {
            match String::from_utf8(bytes) {
                Ok(text) => return Some(text),
                Err(e) => {
                    log::error!("horizon_bedwars: custom hub.rle for '{hub_id}' is not UTF-8: {e}");
                    return None;
                }
            }
        }
    }
    if hub_id == DEFAULT_HUB_ID {
        Some(crate::builtin_hub::DEFAULT_HUB_RLE.to_string())
    } else {
        None
    }
}

pub fn clear_hub_marker(host: &dyn ServerHost, hub_id: &str) {
    if !keys::is_safe_slug(hub_id) {
        return;
    }
    if let Ok(path) = ConfigPath::new(&hub_marker_name(hub_id)) {
        let _ = host.world_data_files().delete(&path);
    }
    for old in legacy_hub_marker_names(hub_id) {
        if let Ok(path) = ConfigPath::new(&old) {
            let _ = host.world_data_files().delete(&path);
        }
    }
}

fn read_hub_marker(host: &dyn ServerHost, hub_id: &str) -> Option<String> {
    if !keys::is_safe_slug(hub_id) {
        return None;
    }
    ConfigPath::new(&hub_marker_name(hub_id))
        .ok()
        .and_then(|p| host.world_data_files().read(&p).ok())
        .and_then(|b| String::from_utf8(b).ok())
        .map(|s| s.trim().to_string())
}

fn write_hub_marker(host: &dyn ServerHost, hub_id: &str, sig: &str) {
    if !keys::is_safe_slug(hub_id) {
        return;
    }
    if let Ok(path) = ConfigPath::new(&hub_marker_name(hub_id)) {
        let _ = host.world_data_files().write(&path, format!("{sig}\n").as_bytes());
    }
}

fn hold_lobby_players_for_rebuild(host: &mut dyn ServerHost, state: &mut ModState) {
    let (sp, rot) = state.hub_config.spawn_pos();
    let lobby_uuids: Vec<u128> = state
        .zones
        .iter()
        .filter_map(|(&u, &z)| (z == PlayerZone::Lobby).then_some(u))
        .collect();
    for u in lobby_uuids {
        crate::shop::close_player_menu(host, state, u);
        if let Some(p) = host.player(u) {
            let _ = p.set_game_mode(host, GameMode::Spectator);
            let _ = p.entity().teleport_to_level(host, LOBBY_LEVEL, [sp[0], sp[1] + 2.0, sp[2]], Some(rot));
        }
    }
}

pub fn switch_hub(host: &mut dyn ServerHost, state: &mut ModState, hub_id: &str) -> Result<String, String> {
    if !keys::is_safe_slug(hub_id) {
        return Err(format!("非法大厅 ID '{hub_id}'（仅允许小写字母、数字、_、-）"));
    }
    let Some(new_cfg) = load_hub_config_by_id(host, hub_id) else {
        let avail = list_available_hubs(host).join(", ");
        return Err(format!("找不到大厅 '{hub_id}'（可用: {avail}）"));
    };
    let old_bounds = state.hub_config.aligned_clear_bounds();
    clear_hub_marker(host, hub_id);
    state.hub_prev_clear_bounds = Some(match state.hub_prev_clear_bounds {
        Some(prev) => union_bounds(prev, old_bounds),
        None => old_bounds,
    });
    state.hub_forceload_union = Some(match state.hub_forceload_union {
        Some(prev) => union_bounds(prev, old_bounds),
        None => old_bounds,
    });
    state.active_hub_id = hub_id.to_string();
    state.hub_config = new_cfg.clone();
    state.hub_config_loaded = true;
    state.cached_hub_sig = None;
    state.lobby_npcs.clear();
    state.showcase_entity_ids.clear();
    state.lobby_built = false;
    state.hub_import_active = false;
    state.hub_import_lines.clear();
    state.hub_import_cursor = 0;
    state.showcase_refresh_needed = true;
    save_active_hub_id(host, hub_id);
    hold_lobby_players_for_rebuild(host, state);
    Ok(format!("正在切换大厅至 {} ({hub_id})...", new_cfg.display_name))
}

pub fn rebuild_lobby(host: &mut dyn ServerHost, state: &mut ModState) {
    let id = state.active_hub_id.clone();
    let _ = switch_hub(host, state, &id);
}

fn finish_lobby_setup(host: &mut dyn ServerHost, state: &mut ModState) {
    let radius = state.hub_config.entity_radius();
    let (sp, rot) = state.hub_config.spawn_pos();
    let _ = host.commands().run_command(&format!(
        "execute in {LOBBY_LEVEL} positioned {:.1} {:.1} {:.1} run kill @e[type=minecraft:item,distance=..{radius}]",
        sp[0], sp[1], sp[2]
    ));

    clear_old_npcs(host, LOBBY_LEVEL, sp, radius, &mut state.lobby_npcs);
    let npcs = state.hub_config.npcs.clone();
    for npc in npcs {
        let _ = spawn_frozen_villager(host, LOBBY_LEVEL, npc.pos, npc.yaw, &npc.tag, &npc.label, &npc.color);
    }
    refresh_npc_ids(host, LOBBY_LEVEL, &mut state.lobby_npcs);
    refresh_showcase(host, state);

    // Do NOT run `time set noon` globally (shares clock with Survival Overworld).
    state.lobby_built = true;

    let lobby_uuids: Vec<u128> = state
        .zones
        .iter()
        .filter_map(|(&u, &z)| (z == PlayerZone::Lobby).then_some(u))
        .collect();
    for u in lobby_uuids {
        if let Some(p) = host.player(u) {
            let _ = p.entity().teleport_to_level(host, LOBBY_LEVEL, sp, Some(rot));
            let _ = p.set_game_mode(host, GameMode::Adventure);
            let _ = p.set_time(host, FIXED_DAY_TICKS, false);
            give_lobby_items(host, p);
        }
    }

    let _ = host.messages().console_log(
        "horizon_bedwars",
        ConsoleLevel::Info,
        &format!(
            "built lobby '{}' ({}) ({} NPCs, {} showcase slots)",
            state.hub_config.display_name,
            state.active_hub_id,
            state.hub_config.npcs.len(),
            state.hub_config.showcase_slots.len(),
        ),
    );
}

pub fn build_lobby(host: &mut dyn ServerHost, state: &mut ModState) -> bool {
    if !state.hub_config_loaded {
        let id = load_active_hub_id(host);
        if let Some(cfg) = load_hub_config_by_id(host, &id) {
            state.active_hub_id = id;
            state.hub_config = cfg;
        } else {
            state.active_hub_id = DEFAULT_HUB_ID.to_string();
            state.hub_config = HubConfig::default_hub();
        }
        state.hub_config_loaded = true;
    }

    let cur_bounds = state.hub_config.aligned_clear_bounds();
    let (mut cmin, mut cmax) = cur_bounds;
    if let Some(prev) = state.hub_prev_clear_bounds {
        let u = union_bounds((cmin, cmax), prev);
        cmin = u.0;
        cmax = u.1;
    }
    let desired_fl = (cmin, cmax);
    if state.hub_forceload_union != Some(desired_fl) {
        cmd_ok(
            host,
            &format!("execute in {LOBBY_LEVEL} run forceload add {} {} {} {}", cmin[0], cmin[2], cmax[0], cmax[2]),
        );
        state.hub_forceload_union = Some(desired_fl);
    }

    let (sp, _) = state.hub_config.spawn_pos();
    let probe = [sp[0].floor() as i32, (sp[1] - 1.0).floor() as i32, sp[2].floor() as i32];
    let _ = set_block(host, LOBBY_LEVEL, probe, "minecraft:sea_lantern");
    if !block_matches(host, LOBBY_LEVEL, probe, "minecraft:sea_lantern") {
        if state.tick <= 5 || state.tick % 20 == 0 {
            let _ = host.messages().console_log(
                "horizon_bedwars",
                ConsoleLevel::Warn,
                &format!("waiting for lobby chunks (tick {})", state.tick),
            );
        }
        return false;
    }

    let expected_sig = if let Some(ref cached) = state.cached_hub_sig {
        cached.clone()
    } else {
        let sig = expected_hub_signature(host, &state.active_hub_id, &state.hub_config);
        state.cached_hub_sig = Some(sig.clone());
        sig
    };
    if state.hub_prev_clear_bounds.is_none()
        && !state.hub_import_active
        && read_hub_marker(host, &state.active_hub_id).as_deref() == Some(expected_sig.as_str())
    {
        if state.tick < 10 {
            return false;
        }
        state.hub_forceload_bounds = Some(cur_bounds);
        finish_lobby_setup(host, state);
        return true;
    }

    if !state.hub_import_active {
        let hub_id = state.active_hub_id.clone();
        let Some(text) = read_hub_rle(host, &hub_id) else {
            let _ = host.messages().console_log(
                "horizon_bedwars",
                ConsoleLevel::Error,
                &format!("missing hub RLE for '{hub_id}'"),
            );
            state.hub_prev_clear_bounds = None;
            state.cached_hub_sig = None;
            finish_lobby_setup(host, state);
            return true;
        };
        let mut lines = Vec::new();
        let mut y0 = cmin[1];
        while y0 <= cmax[1] {
            let y1 = (y0 + 29).min(cmax[1]);
            let mut z = cmin[2];
            while z <= cmax[2] {
                let z1 = (z + 31).min(cmax[2]);
                let mut x = cmin[0];
                while x <= cmax[0] {
                    let x1 = (x + 31).min(cmax[0]);
                    lines.push(format!("{x} {y0} {z} {x1} {y1} {z1} minecraft:air"));
                    x += 32;
                }
                z += 32;
            }
            y0 += 30;
        }
        let mut rejected = 0usize;
        for (idx, l) in text.lines().enumerate() {
            if idx >= MAX_HUB_RLE_LINES {
                log::warn!("horizon_bedwars: hub '{hub_id}' RLE truncated at MAX_HUB_RLE_LINES");
                break;
            }
            let t = l.trim();
            if t.is_empty() {
                continue;
            }
            if validate_rle_line(t).is_some() {
                lines.push(t.to_string());
            } else {
                rejected += 1;
            }
        }
        if rejected > 0 {
            log::warn!("horizon_bedwars: skipped {rejected} invalid/unsafe RLE lines in hub '{hub_id}'");
        }
        state.hub_import_lines = lines;
        state.hub_import_cursor = 0;
        state.hub_import_last_pct = 0;
        state.hub_import_active = true;
    }

    let total = state.hub_import_lines.len().max(1);
    let end = (state.hub_import_cursor + HUB_FILLS_PER_TICK).min(state.hub_import_lines.len());
    state.building_world = true;
    for i in state.hub_import_cursor..end {
        let cmd = format!("execute in {LOBBY_LEVEL} run fill {} replace", state.hub_import_lines[i]);
        let _ = host.commands().run_command(&cmd);
    }
    state.building_world = false;
    state.hub_import_cursor = end;

    let pct = ((end as u64 * 100) / total as u64) as u32;
    if pct / 50 > state.hub_import_last_pct / 50 || end == total {
        state.hub_import_last_pct = pct;
        let _ = host.messages().console_log(
            "horizon_bedwars",
            ConsoleLevel::Info,
            &format!("importing hub '{}': {pct}% ({end}/{total})", state.active_hub_id),
        );
    }

    if end >= state.hub_import_lines.len() {
        state.hub_import_lines.clear();
        state.hub_import_lines.shrink_to_fit();
        state.hub_import_active = false;
        if let Some((omin, omax)) = state.hub_forceload_union.take() {
            if omin != cur_bounds.0 || omax != cur_bounds.1 {
                let _ = host.commands().run_command(&format!(
                    "execute in {LOBBY_LEVEL} run forceload remove {} {} {} {}",
                    omin[0], omin[2], omax[0], omax[2]
                ));
                let _ = host.commands().run_command(&format!(
                    "execute in {LOBBY_LEVEL} run forceload add {} {} {} {}",
                    cur_bounds.0[0], cur_bounds.0[2], cur_bounds.1[0], cur_bounds.1[2]
                ));
            }
        }
        state.hub_forceload_bounds = Some(cur_bounds);
        state.hub_forceload_union = Some(cur_bounds);
        state.hub_prev_clear_bounds = None;
        state.cached_hub_sig = None;
        let id = state.active_hub_id.clone();
        write_hub_marker(host, &id, &expected_sig);
        finish_lobby_setup(host, state);
        true
    } else {
        false
    }
}

fn build_mannequin_profile_snbt(
    name: &str,
    textures_value: Option<&str>,
    textures_sig: Option<&str>,
) -> String {
    let esc_name = keys::snbt_escape(name);
    let safe_name = (!esc_name.is_empty() && esc_name.len() <= 16).then_some(esc_name.as_str());
    if let Some(val) = textures_value.filter(|v| !v.is_empty()) {
        let esc_val = keys::snbt_escape(val);
        let name_part = safe_name.map(|n| format!("name:\"{n}\",")).unwrap_or_default();
        if let Some(sig) = textures_sig.filter(|s| !s.is_empty()) {
            let esc_sig = keys::snbt_escape(sig);
            return format!(
                "profile:{{{name_part}properties:[{{name:\"textures\",value:\"{esc_val}\",signature:\"{esc_sig}\"}}]}},"
            );
        }
        return format!(
            "profile:{{{name_part}properties:[{{name:\"textures\",value:\"{esc_val}\"}}]}},"
        );
    }
    safe_name.map(|n| format!("profile:{{name:\"{n}\"}},")).unwrap_or_default()
}

/// Refreshes the Lobby Player Showcase statues (`minecraft:mannequin` with cached skin `profile`!)
/// and Top 5 floating leaderboards (`minecraft:text_display`).
pub fn refresh_showcase(host: &mut dyn ServerHost, state: &mut ModState) {
    state.showcase_refresh_needed = false;
    state.showcase_entity_ids.clear();
    let radius = state.hub_config.entity_radius();
    let (sp, _) = state.hub_config.spawn_pos();
    let _ = host.commands().run_command(&format!(
        "execute in {LOBBY_LEVEL} positioned {:.1} {:.1} {:.1} run kill @e[tag=bw_showcase,distance=..{radius}]",
        sp[0], sp[1], sp[2]
    ));

    if state.hub_config.showcase_slots.is_empty() {
        return;
    }

    let records = load_showcase_summaries(host, state);
    let slots = state.hub_config.showcase_slots.clone();
    for slot in slots {
        let stat_slug = if keys::is_safe_slug(&slot.stat) {
            slot.stat.as_str()
        } else {
            log::warn!("horizon_bedwars: invalid showcase stat '{}'", slot.stat);
            continue;
        };
        let slot_color = if keys::is_safe_color_name(&slot.color) {
            slot.color.as_str()
        } else {
            "gold"
        };
        if !matches!(stat_slug, "wins" | "kills" | "beds") {
            log::warn!("horizon_bedwars: unknown showcase stat '{stat_slug}'");
            continue;
        }
        let mut ranked: Vec<_> = records
            .iter()
            .filter_map(|r| {
                let val = match stat_slug {
                    "wins" => r.bw_wins,
                    "kills" => r.bw_kills,
                    "beds" => r.bw_beds,
                    _ => 0,
                };
                (val > 0).then_some((r, val))
            })
            .collect();
        ranked.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.0.name.cmp(&b.0.name))
                .then_with(|| a.0.uuid.cmp(&b.0.uuid))
        });

        let unit = match stat_slug {
            "wins" => "胜",
            "kills" => "杀",
            "beds" => "床",
            _ => "",
        };
        let (armor_chest, armor_legs, armor_boots, sword) = match stat_slug {
            "wins" => (
                "minecraft:golden_chestplate",
                "minecraft:golden_leggings",
                "minecraft:golden_boots",
                "minecraft:golden_sword",
            ),
            "kills" => (
                "minecraft:diamond_chestplate",
                "minecraft:diamond_leggings",
                "minecraft:diamond_boots",
                "minecraft:diamond_sword",
            ),
            _ => (
                "minecraft:iron_chestplate",
                "minecraft:iron_leggings",
                "minecraft:iron_boots",
                "minecraft:iron_sword",
            ),
        };

        let (champ_label, profile_snbt) = if let Some((rec, val)) = ranked.first() {
            let lbl = format!("#1 {} ({}{})", keys::snbt_escape(&rec.name), val, unit);
            let prof = build_mannequin_profile_snbt(
                &rec.name,
                rec.textures_value.as_deref(),
                rec.textures_signature.as_deref(),
            );
            (lbl, prof)
        } else {
            ("虚位以待 | Open".to_string(), String::new())
        };
        let statue_cmd = format!(
            "execute in {LOBBY_LEVEL} run summon minecraft:mannequin {:.2} {:.2} {:.2} {{{profile_snbt}Invulnerable:1b,NoGravity:1b,immovable:1b,PersistenceRequired:1b,hide_description:1b,Rotation:[{:.1}f,0.0f],Tags:[\"bw_showcase\",\"bw_showcase_{stat_slug}\"],CustomName:{{\"text\":\"{champ_label}\",\"color\":\"{slot_color}\",\"bold\":true}},CustomNameVisible:1b,drop_chances:{{mainhand:0.0f,chest:0.0f,legs:0.0f,feet:0.0f}},equipment:{{mainhand:{{id:\"{sword}\",count:1}},chest:{{id:\"{armor_chest}\",count:1}},legs:{{id:\"{armor_legs}\",count:1}},feet:{{id:\"{armor_boots}\",count:1}}}}}}",
            slot.pos[0], slot.pos[1], slot.pos[2], slot.yaw
        );
        if !cmd_ok(host, &statue_cmd) && !profile_snbt.is_empty() {
            // Fallback without profile NBT if offline/unsupported skin property format fails parsing.
            let fallback_cmd = format!(
                "execute in {LOBBY_LEVEL} run summon minecraft:mannequin {:.2} {:.2} {:.2} {{Invulnerable:1b,NoGravity:1b,immovable:1b,PersistenceRequired:1b,hide_description:1b,Rotation:[{:.1}f,0.0f],Tags:[\"bw_showcase\",\"bw_showcase_{stat_slug}\"],CustomName:{{\"text\":\"{champ_label}\",\"color\":\"{slot_color}\",\"bold\":true}},CustomNameVisible:1b,drop_chances:{{mainhand:0.0f,chest:0.0f,legs:0.0f,feet:0.0f}},equipment:{{mainhand:{{id:\"{sword}\",count:1}},chest:{{id:\"{armor_chest}\",count:1}},legs:{{id:\"{armor_legs}\",count:1}},feet:{{id:\"{armor_boots}\",count:1}}}}}}",
                slot.pos[0], slot.pos[1], slot.pos[2], slot.yaw
            );
            let _ = cmd_ok(host, &fallback_cmd);
        }

        let mut extra_lines = Vec::new();
        extra_lines.push(format!(
            "{{\"text\":\"{}\\n\",\"color\":\"{slot_color}\",\"bold\":true}}",
            keys::snbt_escape(&slot.title)
        ));
        if ranked.is_empty() {
            extra_lines.push("{\"text\":\"暂无战绩 · Play a match!\",\"color\":\"gray\"}".to_string());
        } else {
            let take_n = ranked.len().min(5);
            for (i, (rec, val)) in ranked.iter().take(take_n).enumerate() {
                let rank_color = match i {
                    0 => "gold",
                    1 => "white",
                    2 => "yellow",
                    _ => "gray",
                };
                let nl = if i + 1 < take_n { "\\n" } else { "" };
                extra_lines.push(format!(
                    "{{\"text\":\"#{}: {} - {}{}{nl}\",\"color\":\"{rank_color}\"}}",
                    i + 1,
                    keys::snbt_escape(&rec.name),
                    val,
                    unit
                ));
            }
        }
        let text_comp = format!("{{\"text\":\"\",\"extra\":[{}]}}", extra_lines.join(","));
        let board_cmd = format!(
            "execute in {LOBBY_LEVEL} run summon minecraft:text_display {:.2} {:.2} {:.2} {{billboard:\"center\",background:1342177280,alignment:\"center\",line_width:200,Tags:[\"bw_showcase\",\"bw_showcase_board\"],text:{text_comp}}}",
            slot.board_pos[0], slot.board_pos[1], slot.board_pos[2]
        );
        let _ = host.commands().run_command(&board_cmd);
    }
    refresh_showcase_ids(host, state);
}

pub fn refresh_showcase_ids(host: &dyn ServerHost, state: &mut ModState) {
    state.showcase_entity_ids.clear();
    let Some(level) = find_level(host, LOBBY_LEVEL) else {
        return;
    };
    let Some(entities) = level.all_entities(host) else {
        return;
    };
    for e in entities {
        if e.tags(host).is_some_and(|ts| ts.iter().any(|t| t == "bw_showcase")) {
            state.showcase_entity_ids.insert(e.id());
        }
    }
}

/// Auto-recovers any Lobby NPC displaced or killed (call inside `level_tick_post` for `LOBBY_LEVEL`).
pub fn snap_drifted_lobby_npcs(host: &mut dyn ServerHost, state: &mut ModState) {
    if !state.lobby_built {
        return;
    }
    let lrad = state.hub_config.entity_radius();
    let mut need_lobby_refresh = false;
    let npcs = state.hub_config.npcs.clone();
    for npc in npcs {
        if !keys::is_safe_slug(&npc.tag) {
            continue;
        }
        let alive = cmd_ok(
            host,
            &format!(
                "execute in {LOBBY_LEVEL} positioned {:.2} {:.2} {:.2} if entity @e[tag={},distance=..{lrad}]",
                npc.pos[0], npc.pos[1], npc.pos[2], npc.tag
            ),
        );
        if !alive {
            let _ = spawn_frozen_villager(host, LOBBY_LEVEL, npc.pos, npc.yaw, &npc.tag, &npc.label, &npc.color);
            need_lobby_refresh = true;
        } else {
            let _ = host.commands().run_command(&format!(
                "execute in {LOBBY_LEVEL} positioned {:.2} {:.2} {:.2} as @e[tag={},distance=1.5..{lrad}] run tp @s {:.2} {:.2} {:.2} {:.1} 0",
                npc.pos[0], npc.pos[1], npc.pos[2], npc.tag, npc.pos[0], npc.pos[1], npc.pos[2], npc.yaw
            ));
        }
    }
    if need_lobby_refresh {
        refresh_npc_ids(host, LOBBY_LEVEL, &mut state.lobby_npcs);
    }
}

/// Auto-recovers any Arena shop NPC displaced or killed (call inside `level_tick_post` for `ARENA_LEVEL`).
pub fn snap_drifted_arena_npcs(host: &mut dyn ServerHost, state: &mut ModState) {
    if !state.arena_built {
        return;
    }
    let arad = state.map_config.entity_radius();
    let mut need_arena_refresh = false;
    for team in state.map_config.enabled_teams() {
            let Some(tc) = state.map_config.team(team) else {
                continue;
            };
            let (ip, iy) = tc.item_shop_pos();
            let (up, uy) = tc.upgrade_shop_pos();
            let t_id = team.id();
            let item_tag = format!("bw_item_shop_{t_id}");
            let upg_tag = format!("bw_upgrade_shop_{t_id}");

            if !cmd_ok(
                host,
                &format!("execute in {ARENA_LEVEL} positioned {:.2} {:.2} {:.2} if entity @e[tag={item_tag},distance=..{arad}]", ip[0], ip[1], ip[2]),
            ) {
                let _ = crate::arena::spawn_frozen_villager_tags(
                    host,
                    ARENA_LEVEL,
                    ip,
                    iy,
                    &format!("\"bw_npc\",\"bw_item_shop\",\"{item_tag}\""),
                    "道具商店 [右键]",
                    "yellow",
                );
                need_arena_refresh = true;
            } else {
                let _ = host.commands().run_command(&format!(
                    "execute in {ARENA_LEVEL} positioned {:.2} {:.2} {:.2} as @e[tag={item_tag},distance=1.5..{arad}] run tp @s {:.2} {:.2} {:.2} {:.1} 0",
                    ip[0], ip[1], ip[2], ip[0], ip[1], ip[2], iy
                ));
            }

            if !cmd_ok(
                host,
                &format!("execute in {ARENA_LEVEL} positioned {:.2} {:.2} {:.2} if entity @e[tag={upg_tag},distance=..{arad}]", up[0], up[1], up[2]),
            ) {
                let _ = crate::arena::spawn_frozen_villager_tags(
                    host,
                    ARENA_LEVEL,
                    up,
                    uy,
                    &format!("\"bw_npc\",\"bw_upgrade_shop\",\"{upg_tag}\""),
                    "队伍升级 [右键]",
                    "aqua",
                );
                need_arena_refresh = true;
            } else {
                let _ = host.commands().run_command(&format!(
                    "execute in {ARENA_LEVEL} positioned {:.2} {:.2} {:.2} as @e[tag={upg_tag},distance=1.5..{arad}] run tp @s {:.2} {:.2} {:.2} {:.1} 0",
                    up[0], up[1], up[2], up[0], up[1], up[2], uy
                ));
            }
        }
        if need_arena_refresh {
            refresh_npc_ids(host, ARENA_LEVEL, &mut state.arena_npcs);
        }
}

pub fn give_lobby_items(host: &mut dyn ServerHost, player: PlayerRef) {
    let menu = keys::make_display_item(
        host,
        "minecraft:compass",
        1,
        keys::bold("大厅菜单 | Hub Menu [右键/RC]", "gold"),
        &[keys::colored("选择游戏模式（生存 / 起床战争） | Select game mode", "gray")],
    );
    let bw = keys::make_display_item(
        host,
        "minecraft:red_bed",
        1,
        keys::bold("起床战争 | BedWars [右键选图]", "red"),
        &[keys::colored("打开地图选择菜单（4队 / 2队 / 自定义）", "gray")],
    );
    let sv = keys::make_display_item(
        host,
        "minecraft:grass_block",
        1,
        keys::bold("进入正常生存 | Survival [右键/RC]", "green"),
        &[keys::colored("进度独立保存 | Separate saved state (/survival)", "gray")],
    );
    set_player_slot(host, player, HUB_ITEM_MENU as u32, menu);
    set_player_slot(host, player, HUB_ITEM_BEDWARS as u32, bw);
    set_player_slot(host, player, HUB_ITEM_SURVIVAL as u32, sv);
}

pub fn send_lobby_sidebar(host: &mut dyn ServerHost, state: &ModState, player: PlayerRef) {
    let total = host.players().server_players().len();
    let in_sv = state.count_in_zone(PlayerZone::Survival);
    let in_bw = state.count_in_zone(PlayerZone::Bedwars);
    let bw_status = match state.phase {
        GamePhase::Waiting => "等待 | Waiting",
        GamePhase::Countdown => "倒计时 | Starting",
        GamePhase::Running => "进行中 | In Game",
        GamePhase::Ending => "结算中 | Ending",
    };
    let sidebar = Sidebar::new(
        keys::bold("  大厅 HUB  ", "gold"),
        vec![
            SidebarLine::new(keys::colored("──────────────", "dark_gray"), None),
            SidebarLine::new(keys::colored(format!("在线 Online: {total}"), "white"), None),
            SidebarLine::new(keys::colored(format!("生存 Survival: {in_sv}"), "green"), None),
            SidebarLine::new(keys::colored(format!("床战 BedWars: {in_bw}"), "red"), None),
            SidebarLine::new(keys::colored(format!("状态 Status: {bw_status}"), "yellow"), None),
            SidebarLine::new(keys::colored("──────────────", "dark_gray"), None),
            SidebarLine::new(keys::colored("/hub help | /bw help", "gray"), None),
            SidebarLine::new(keys::colored("/survival | /bedwars", "gray"), None),
        ],
    );
    let _ = player.set_sidebar(host, Some(sidebar));
}

/// Transfers any player cleanly into `horizon_bedwars:lobby`, saving Survival state if leaving Survival
/// and resolving BedWars win/reset conditions if leaving BedWars.
pub fn send_to_lobby(host: &mut dyn ServerHost, state: &mut ModState, player: PlayerRef) {
    let uuid = player.uuid();
    let prev = state.zones.get(&uuid).copied();
    let dim = player.dimension(host).map(|d| d.to_string()).unwrap_or_default();

    crate::shop::close_player_menu(host, state, uuid);

    if prev == Some(PlayerZone::Survival) {
        if !crate::storage::is_survival_dimension(&dim) {
            log::warn!("horizon_bedwars: {uuid:032x} claimed Survival zone while in dim '{dim}'; skipping snapshot wipe!");
            clear_player_completely(host, state, player);
        } else if !snapshot_and_clear_survival(host, state, player) {
            let _ = player.tell(host, keys::colored("保存生存背包失败，已取消传送以防物品丢失！", "red"));
            return;
        }
    } else {
        if prev == Some(PlayerZone::Bedwars) {
            crate::game::detach_player_from_bedwars(state, uuid);
        }
        clear_player_completely(host, state, player);
    }

    let (sp, rot) = state.hub_config.spawn_pos();
    if !state.lobby_built {
        let _ = player.entity().teleport_to_level(host, LOBBY_LEVEL, [sp[0], sp[1] + 2.0, sp[2]], Some(rot));
        let _ = player.set_game_mode(host, GameMode::Spectator);
        state.zones.insert(uuid, PlayerZone::Lobby);
        let _ = player.tell(host, keys::colored("大厅正在加载/重建中，请稍候 1-2 秒...", "yellow"));
    } else {
        if !player.entity().teleport_to_level(host, LOBBY_LEVEL, sp, Some(rot)) {
            log::error!("horizon_bedwars: failed teleporting {uuid:032x} to lobby");
            return;
        }
        let _ = player.set_game_mode(host, GameMode::Adventure);
        let _ = player.set_time(host, FIXED_DAY_TICKS, false);
        give_lobby_items(host, player);
        state.zones.insert(uuid, PlayerZone::Lobby);
        send_lobby_sidebar(host, state, player);
        let _ = player.play_sound(
            host,
            "minecraft:entity.enderman.teleport",
            SoundSource::Players,
            0.7,
            1.2,
        );
        let _ = player.tell(
            host,
            keys::bold("欢迎回到大厅！右键指南针选游戏，或红床直达选图（/hub help）", "gold"),
        );
    }

    if let Some(rec) = state.player_records.get_mut(&uuid) {
        rec.last_zone = Some(PlayerZone::Lobby);
    }
    save_player_record(host, state, uuid);

    if prev == Some(PlayerZone::Bedwars) {
        crate::game::reconcile_match_after_player_left(host, state);
    }
}

/// Transfers a player into Survival mode, restoring their saved Survival state cleanly.
pub fn send_to_survival(host: &mut dyn ServerHost, state: &mut ModState, player: PlayerRef) {
    let uuid = player.uuid();
    let prev = state.zones.get(&uuid).copied();
    if prev == Some(PlayerZone::Survival) {
        let _ = player.tell(host, keys::colored("你已经在正常生存世界了~", "green"));
        return;
    }
    crate::shop::close_player_menu(host, state, uuid);
    if prev == Some(PlayerZone::Bedwars) {
        crate::game::detach_player_from_bedwars(state, uuid);
    }
    if restore_survival(host, state, player) {
        let _ = player.play_sound(
            host,
            "minecraft:entity.player.levelup",
            SoundSource::Players,
            0.7,
            1.3,
        );
        let _ = player.tell(
            host,
            keys::bold("已进入正常生存！输入 /hub 返回大厅 | Entered Survival (auto-saved). Use /hub to return.", "green"),
        );
    }
    if prev == Some(PlayerZone::Bedwars) {
        crate::game::reconcile_match_after_player_left(host, state);
    }
}
