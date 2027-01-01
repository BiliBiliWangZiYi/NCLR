//! BedWars game loop: joining, teams, countdown, generators, unified kill attribution,
//! fireball tuning, bridge eggs, rescue platforms, bed breaks, respawn, and victory.
use crate::arena::{
    block_matches, build_full_arena, clear_waiting_box, fill, is_protected_build_cell, reset_arena,
    set_block,
};
use crate::hub::send_to_lobby;
use crate::keys;
use crate::model::{
    ARENA_LEVEL, ATTACKER_MEMORY_TICKS, Attacker, BedwarsPlayer, BridgeEgg, COUNTDOWN_TICKS,
    END_TICKS, FIREBALL_COOLDOWN_TICKS, FIXED_DAY_TICKS, GamePhase, ModState, PlayerZone,
    RESCUE_COOLDOWN_TICKS, RESPAWN_TICKS, RETURN_SCROLL_CHANNEL_TICKS,
    RETURN_SCROLL_COOLDOWN_TICKS, TeamColor, TeamState, XP_PER_EMERALD, XP_PER_GOLD, XP_PER_IRON,
};
use crate::storage::{
    clear_player_completely, clear_player_inventory_only, find_level, save_player_record,
    snapshot_and_clear_survival, update_showcase_summary,
};
use mod_api::{GameMode, LevelRef, PlayerRef, ServerHost, Sidebar, SidebarLine, SoundSource};

pub fn broadcast_arena(host: &mut dyn ServerHost, state: &ModState, msg: mod_api::Text) {
    for &uuid in state.players.keys() {
        if let Some(p) = host.player(uuid) {
            let _ = p.tell(host, msg.clone());
        }
    }
}

pub fn title_arena(
    host: &mut dyn ServerHost,
    state: &ModState,
    title: mod_api::Text,
    subtitle: mod_api::Text,
    fade_in: i32,
    stay: i32,
    fade_out: i32,
) {
    for &uuid in state.players.keys() {
        if let Some(p) = host.player(uuid) {
            let _ = p.title_times(host, fade_in, stay, fade_out);
            let _ = p.title(host, title.clone());
            let _ = p.subtitle(host, subtitle.clone());
        }
    }
}

pub fn sound_arena(host: &mut dyn ServerHost, state: &ModState, sound: &str, vol: f32, pitch: f32) {
    for &uuid in state.players.keys() {
        if let Some(p) = host.player(uuid) {
            let _ = p.play_sound(host, sound, SoundSource::Players, vol, pitch);
        }
    }
}

pub fn give_waiting_items(host: &mut dyn ServerHost, player: PlayerRef) {
    let team_item = keys::make_display_item(
        host,
        "minecraft:white_wool",
        1,
        keys::bold("选择队伍 | Select Team [右键/RC]", "yellow"),
        &[keys::colored("点击选择队伍 | Click to pick a team", "gray")],
    );
    let start_item = keys::make_display_item(
        host,
        "minecraft:nether_star",
        1,
        keys::bold("开始游戏 | Start Match [右键/RC]", "gold"),
        &[keys::colored("支持单人 + AI 对战 | Solo + AI supported!", "yellow")],
    );
    let back_item = keys::make_display_item(
        host,
        "minecraft:compass",
        1,
        keys::bold("返回大厅 | Back to Hub [右键/RC]", "white"),
        &[keys::colored("快捷指令 | Command: /hub", "gray")],
    );
    let _ = player.set_inventory_slot(host, 0, team_item);
    let _ = player.set_inventory_slot(host, 4, start_item);
    let _ = player.set_inventory_slot(host, 8, back_item);
}

pub fn give_armor_set(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    team: TeamColor,
    tier: u8,
    prot_level: u8,
) {
    let rgb = keys::team_dyed_rgb(team);
    let ench = if prot_level > 0 {
        vec![("minecraft:protection", prot_level)]
    } else {
        Vec::new()
    };
    let helm = keys::make_equipment(host, "minecraft:leather_helmet", Some(rgb), &ench);
    let chest = keys::make_equipment(host, "minecraft:leather_chestplate", Some(rgb), &ench);
    let _ = player.set_inventory_slot(host, 39, helm);
    let _ = player.set_inventory_slot(host, 38, chest);
    let (legs, boots, legs_dye) = match tier {
        1 => ("minecraft:chainmail_leggings", "minecraft:chainmail_boots", None),
        2 => ("minecraft:iron_leggings", "minecraft:iron_boots", None),
        3 => ("minecraft:diamond_leggings", "minecraft:diamond_boots", None),
        4 => ("minecraft:netherite_leggings", "minecraft:netherite_boots", None),
        _ => ("minecraft:leather_leggings", "minecraft:leather_boots", Some(rgb)),
    };
    let legs_stack = keys::make_equipment(host, legs, legs_dye, &ench);
    let boots_stack = keys::make_equipment(host, boots, legs_dye, &ench);
    let _ = player.set_inventory_slot(host, 37, legs_stack);
    let _ = player.set_inventory_slot(host, 36, boots_stack);
}

pub fn make_sword_for_team(
    host: &dyn ServerHost,
    id: &str,
    sharp_level: u8,
) -> Option<mod_api::ItemStack> {
    let ench = if sharp_level > 0 {
        vec![("minecraft:sharpness", sharp_level)]
    } else {
        Vec::new()
    };
    keys::make_equipment(host, id, None, &ench)
}

/// Immediately re-applies team Sharpness & Protection enchantments to all living teammates'
/// swords (preserving any other existing enchantments!) and armor, and refreshes AI teammates too.
pub fn refresh_team_gear(host: &mut dyn ServerHost, state: &ModState, team: TeamColor) {
    let up = state.team_state(team).upgrades;
    let members: Vec<BedwarsPlayer> = state
        .players
        .values()
        .filter(|p| p.team == team && !p.eliminated && p.respawn_ticks == 0)
        .cloned()
        .collect();
    for bp in members {
        let Some(player) = host.player(bp.uuid) else {
            continue;
        };
        give_armor_set(host, player, team, bp.armor_tier, up.protection);
        if let Some(slots) = player.inventory_slots(host) {
            for (slot, stack) in slots {
                let id = stack.item().id(host);
                if id.ends_with("_sword") {
                    let mut existing = keys::read_enchantments_from_stack(host, &stack);
                    existing.retain(|(k, _)| k != "minecraft:sharpness");
                    if up.sharpness > 0 {
                        existing.push(("minecraft:sharpness".to_string(), up.sharpness));
                    }
                    let borrowed: Vec<(&str, u8)> = existing.iter().map(|(k, v)| (k.as_str(), *v)).collect();
                    if let Some(new_sw) = keys::make_equipment(host, &id, None, &borrowed) {
                        let _ = player.set_inventory_slot(host, slot, Some(new_sw));
                    }
                }
            }
        }
    }
    crate::ai::refresh_team_bot_gear(host, state, team);
}

/// Gives spawn kit **WITHOUT clearing Ender Chest** so in-match Ender Chest storage persists across deaths/respawns!
pub fn give_spawn_kit(host: &mut dyn ServerHost, state: &mut ModState, player: PlayerRef, bp: &BedwarsPlayer) {
    clear_player_inventory_only(host, state, player);
    let up = state.team_state(bp.team).upgrades;
    if let Some(sword) = make_sword_for_team(host, "minecraft:wooden_sword", up.sharpness) {
        let _ = player.set_inventory_slot(host, 0, Some(sword));
    }
    give_armor_set(host, player, bp.team, bp.armor_tier, up.protection);
    if bp.has_shears {
        if let Some(st) = keys::make_equipment(host, "minecraft:shears", None, &[]) {
            let _ = player.give_stack(host, st);
        }
    }
    // Pin food at 20 with 0 saturation (full bar, infinite sprint, slow 4s/0.5-heart vanilla regen).
    let _ = player.set_food_level(host, 20);
    let _ = player.set_saturation(host, 0.0);
    let _ = player.set_exhaustion(host, 0.0);
    let _ = player.set_time(host, FIXED_DAY_TICKS, false);
}

pub fn is_op4(host: &dyn ServerHost, player: PlayerRef) -> bool {
    player.permission_level(host).unwrap_or(0) >= 4
}

pub fn detach_player_from_bedwars(state: &mut ModState, uuid: u128) {
    state.players.remove(&uuid);
    state.open_menus.remove(&uuid);
    state.fireball_cooldown.remove(&uuid);
    state.egg_cooldown.remove(&uuid);
    state.rescue_cooldown.remove(&uuid);
    state.return_scroll_cooldown.remove(&uuid);
    state.active_recalls.remove(&uuid);
    state.clear_attackers_for_player(uuid);
}

pub fn reconcile_match_after_player_left(host: &mut dyn ServerHost, state: &mut ModState) {
    match state.phase {
        GamePhase::Countdown => {
            if state.players.is_empty() {
                state.phase = GamePhase::Waiting;
                state.phase_ticks = 0;
                state.solo_practice_mode = false;
            } else {
                let teams = state.active_teams();
                let has_bots = crate::ai::will_spawn_any_bot(state);
                state.solo_practice_mode = teams.len() <= 1 && !has_bots;
            }
        }
        GamePhase::Running => {
            if state.players.is_empty() {
                reset_to_waiting(host, state);
            } else if let Some(w) = state.check_winner() {
                end_match(host, state, Some(w), None);
            } else if state.alive_teams().is_empty() {
                end_match(host, state, None, None);
            }
        }
        _ => {}
    }
}

pub fn join_bedwars_map(
    host: &mut dyn ServerHost,
    state: &mut ModState,
    player: PlayerRef,
    map_id: &str,
) {
    if state.active_map_id != map_id {
        if !is_op4(host, player) {
            let _ = player.tell(
                host,
                keys::colored(
                    "切换地图需要 OP 4 级权限！ | Requires OP level 4 to switch maps.",
                    "red",
                ),
            );
            return;
        }
        let match_busy = matches!(state.phase, GamePhase::Countdown | GamePhase::Ending)
            || (state.phase == GamePhase::Running
                && (state.players.keys().any(|&u| u != player.uuid()) || !state.bots.is_empty()));
        if match_busy {
            let _ = player.tell(
                host,
                keys::colored(
                    "当前有对局正在准备/进行/结算中，暂不可切换地图！ | Match currently active.",
                    "yellow",
                ),
            );
            return;
        }
        match crate::arena::switch_map(host, state, map_id) {
            Ok(msg) => {
                let _ = player.tell(host, keys::bold(msg, "gold"));
            }
            Err(err) => {
                let _ = player.tell(host, keys::colored(err, "red"));
                return;
            }
        }
    }
    join_bedwars(host, state, player);
}

pub fn join_bedwars(host: &mut dyn ServerHost, state: &mut ModState, player: PlayerRef) {
    let uuid = player.uuid();
    // Guard against duplicate join while already inside BedWars (never wipe active match kit/turn into spectator!).
    if state.zones.get(&uuid) == Some(&PlayerZone::Bedwars) && state.players.contains_key(&uuid) {
        let _ = player.tell(host, keys::colored("你已经在起床战争中了！如需退出请输入 /hub。", "yellow"));
        return;
    }

    if !state.arena_built {
        let _ = build_full_arena(host, state);
    }
    let name = player.name(host).unwrap_or_else(|| format!("{uuid:032x}"));
    let prev = state.zones.get(&uuid).copied();
    let dim = player.dimension(host).map(|d| d.to_string()).unwrap_or_default();

    crate::shop::close_player_menu(host, state, uuid);

    if prev == Some(PlayerZone::Survival) {
        if !crate::storage::is_survival_dimension(&dim) {
            log::warn!("horizon_bedwars: {uuid:032x} claimed Survival zone while in dim '{dim}'; skipping snapshot wipe!");
            clear_player_completely(host, state, player);
        } else if !snapshot_and_clear_survival(host, state, player) {
            let _ = player.tell(host, keys::colored("保存生存背包失败，已取消进入床战以防物品丢失！", "red"));
            return;
        }
    } else {
        clear_player_completely(host, state, player);
    }

    let team = state.smallest_team();
    let is_running = matches!(state.phase, GamePhase::Running | GamePhase::Ending);
    let mut bp = BedwarsPlayer::new(uuid, name, team);
    if is_running {
        bp.eliminated = true;
        bp.participated = false;
    }
    state.players.insert(uuid, bp);
    state.zones.insert(uuid, PlayerZone::Bedwars);
    if let Some(rec) = state.player_records.get_mut(&uuid) {
        rec.last_zone = Some(PlayerZone::Bedwars);
    }
    save_player_record(host, state, uuid);
    let _ = player.set_time(host, FIXED_DAY_TICKS, false);

    if is_running {
        let _ = player.entity().teleport_to_level(host, ARENA_LEVEL, state.map_config.spectator_pos(), Some([0.0, 20.0]));
        let _ = player.set_game_mode(host, GameMode::Spectator);
        let _ = player.tell(
            host,
            keys::colored("当前对局正在进行中，已进入观战模式 | Match in progress, joined as spectator.", "yellow"),
        );
    } else if !state.arena_built {
        let _ = player.entity().teleport_to_level(host, ARENA_LEVEL, state.map_config.wait_pos(), Some([0.0, 0.0]));
        let _ = player.set_game_mode(host, GameMode::Spectator);
        let _ = player.tell(
            host,
            keys::bold(
                format!(
                    "正在加载地图 {}，请稍候 1-2 秒... | Loading map {}...",
                    state.map_config.display_name, state.active_map_id
                ),
                "yellow",
            ),
        );
    } else {
        let _ = player.entity().teleport_to_level(host, ARENA_LEVEL, state.map_config.wait_pos(), Some([0.0, 0.0]));
        let _ = player.set_game_mode(host, GameMode::Adventure);
        give_waiting_items(host, player);
        let _ = player.tell(
            host,
            keys::bold(
                format!(
                    "已加入 {}（默认{}）！右键下界之星或输入 /bw start 开始 | Joined {} ({}), use /bw start!",
                    state.map_config.display_name,
                    team.display_zh(),
                    state.active_map_id,
                    team.display_en()
                ),
                team.text_color(),
            ),
        );
    }
    if state.phase == GamePhase::Countdown {
        let teams = state.active_teams();
        let has_bots = crate::ai::will_spawn_any_bot(state);
        state.solo_practice_mode = teams.len() <= 1 && !has_bots;
    }
    send_bedwars_sidebar(host, state, player);
}

pub fn set_team(host: &mut dyn ServerHost, state: &mut ModState, player: PlayerRef, team: TeamColor) {
    let uuid = player.uuid();
    if state.phase != GamePhase::Waiting {
        let _ = player.tell(host, keys::colored("仅在等待阶段可以切换队伍！", "red"));
        return;
    }
    if state.map_config.team(team).is_none() {
        let _ = player.tell(host, keys::colored(format!("当前地图未启用 {}！", team.display_zh()), "red"));
        return;
    }
    if !state.players.contains_key(&uuid) {
        let _ = player.tell(host, keys::colored("请先输入 /bedwars 加入起床战争！", "yellow"));
        return;
    }
    let already_there = state.players.get(&uuid).is_some_and(|p| p.team == team);
    if !already_there {
        let team_count = state.players.values().filter(|p| p.team == team).count();
        let max_p = state.max_team_size() as usize;
        if team_count >= max_p {
            let _ = player.tell(
                host,
                keys::colored(format!("{} 人数已满 ({team_count}/{max_p})！", team.display_zh()), "red"),
            );
            return;
        }
    }
    if let Some(bp) = state.players.get_mut(&uuid) {
        bp.team = team;
    }
    let _ = player.tell(host, keys::bold(format!("已加入 {}！", team.display_zh()), team.text_color()));
    send_bedwars_sidebar(host, state, player);
}

pub fn try_start_match(host: &mut dyn ServerHost, state: &mut ModState, _starter: Option<u128>) {
    if state.phase != GamePhase::Waiting || !state.arena_built || state.players.is_empty() {
        return;
    }
    state.phase = GamePhase::Countdown;
    state.phase_ticks = COUNTDOWN_TICKS;
    let teams = state.active_teams();
    let has_bots = crate::ai::will_spawn_any_bot(state);
    state.solo_practice_mode = teams.len() <= 1 && !has_bots;
    let note = if state.solo_practice_mode {
        "单人自由练习模式 | Solo Practice（可随时 /bw end 结束，OP4 可开启 AI）"
    } else if !has_bots {
        "纯玩家对战已开启！ | Pure PvP match (no AI bots)!"
    } else if teams.len() <= 1 {
        "AI 敌人已就绪！摧毁敌方床并消灭全部 AI 即可获胜！"
    } else {
        "最后存活的队伍获胜！"
    };
    broadcast_arena(host, state, keys::bold(format!("起床战争即将开始！5 秒后传送。{note}"), "gold"));
    sound_arena(host, state, "minecraft:block.note_block.pling", 0.9, 1.0);
}

pub fn force_start_match(host: &mut dyn ServerHost, state: &mut ModState) {
    if state.players.is_empty() {
        return;
    }
    if !state.arena_built {
        return;
    }
    if matches!(state.phase, GamePhase::Running | GamePhase::Ending) || state.arena_reset_dirty {
        reset_to_waiting(host, state);
    }
    begin_running_match(host, state);
}

pub fn restart_match(host: &mut dyn ServerHost, state: &mut ModState) {
    reset_to_waiting(host, state);
    if !state.players.is_empty() && state.arena_built {
        begin_running_match(host, state);
    }
}

fn begin_running_match(host: &mut dyn ServerHost, state: &mut ModState) {
    if find_level(host, ARENA_LEVEL).is_none() {
        log::error!("horizon_bedwars: ARENA_LEVEL missing at match start; reverting to Waiting");
        state.phase = GamePhase::Waiting;
        state.phase_ticks = 0;
        broadcast_arena(host, state, keys::colored("竞技场维度暂不可用，已取消开局！", "red"));
        return;
    }

    // Recompute solo_practice_mode at actual match launch so Countdown joins/switches never break win logic!
    let active_teams = state.active_teams();
    let has_bots = crate::ai::will_spawn_any_bot(state);
    state.solo_practice_mode = active_teams.len() <= 1 && !has_bots;

    state.teams = [
        TeamState::new(TeamColor::Red),
        TeamState::new(TeamColor::Blue),
        TeamState::new(TeamColor::Green),
        TeamState::new(TeamColor::Yellow),
    ];
    state.elapsed_ticks = 0;
    state.diamond_timer = 0;
    state.emerald_timer = 0;
    state.last_gen_tier = 0;
    state.heal_pool_timer = 0;
    state.xp_timer = 0;
    state.bot_timer = 0;
    state.bot_tick_pending = false;
    state.bot_heal_pending = false;
    state.winner = None;
    state.last_attacker.clear();
    state.last_human_assist.clear();
    state.projectile_owner.clear();
    state.active_fireballs.clear();
    state.recent_fireball_blasts.clear();
    state.active_tnt.clear();
    state.pending_fireball_spawns.clear();
    state.pending_arrow_spawns.clear();
    state.bridge_eggs.clear();
    state.rescue_blocks.clear();
    state.fireball_cooldown.clear();
    state.egg_cooldown.clear();
    state.rescue_cooldown.clear();
    state.return_scroll_cooldown.clear();
    state.active_recalls.clear();
    state.arena_reset_dirty = true;

    clear_waiting_box(host, state);

    let first_team = state.map_config.enabled_teams().first().copied().unwrap_or(TeamColor::Red);
    let player_ids: Vec<u128> = state.players.keys().copied().collect();
    for uuid in player_ids {
        crate::shop::close_player_menu(host, state, uuid);
        let Some(player) = host.player(uuid) else {
            // Avoid offline phantom keeping a team alive forever.
            state.players.remove(&uuid);
            continue;
        };
        let bp = match state.players.get_mut(&uuid) {
            Some(bp) => {
                if state.map_config.team(bp.team).is_none() {
                    bp.team = first_team;
                }
                bp.eliminated = false;
                bp.participated = true;
                bp.respawn_ticks = 0;
                bp.armor_tier = 0;
                bp.has_shears = false;
                bp.kills = 0;
                bp.final_kills = 0;
                bp.beds_broken = 0;
                bp.clone()
            }
            None => continue,
        };
        let Some(tc) = state.map_config.team(bp.team) else {
            if let Some(m) = state.players.get_mut(&uuid) {
                m.eliminated = true;
                m.participated = false;
            }
            let _ = player.set_game_mode(host, GameMode::Spectator);
            let _ = player.entity().teleport_to_level(host, ARENA_LEVEL, state.map_config.spectator_pos(), Some([0.0, 20.0]));
            continue;
        };
        let (pos, rot) = tc.spawn_pos();
        let _ = player.entity().teleport_to_level(host, ARENA_LEVEL, pos, Some(rot));
        let _ = player.set_game_mode(host, GameMode::Survival);
        give_spawn_kit(host, state, player, &bp);
        let _ = player.title_times(host, 5, 45, 10);
        let _ = player.title(host, keys::bold("起床战争开始！", "gold"));
        let _ = player.subtitle(
            host,
            keys::colored(
                if state.solo_practice_mode {
                    format!("你是 {} · 自由练习（右键村民开商店 /bw shop）", bp.team.display_zh())
                } else {
                    format!("你是 {} · 保护自家床，摧毁敌方床！", bp.team.display_zh())
                },
                bp.team.text_color(),
            ),
        );
    }

    // Recompute solo_practice_mode once more in case an offline player was removed.
    let active_after = state.active_teams();
    let has_bots_after = crate::ai::will_spawn_any_bot(state);
    state.solo_practice_mode = active_after.len() <= 1 && !has_bots_after;

    // Clear all Ender Chests ONCE right before match starts (fresh empty EC for the match!).
    let alive_uuids: Vec<u128> = state.players.keys().copied().collect();
    for u in alive_uuids {
        if let Some(p) = host.player(u) {
            for slot in 0..27u32 {
                let _ = p.set_ender_chest_slot(host, slot, None);
            }
        }
    }

    state.phase = GamePhase::Running;
    crate::ai::spawn_match_bots(host, state);
    sound_arena(host, state, "minecraft:entity.ender_dragon.growl", 0.5, 1.2);
}

/// Ends a running match cleanly. Winning AI bots remain on the field during the 7s celebration (TODO §8).
pub fn end_match(
    host: &mut dyn ServerHost,
    state: &mut ModState,
    winner: Option<TeamColor>,
    skip_title_for: Option<u128>,
) {
    if !matches!(state.phase, GamePhase::Running | GamePhase::Countdown) {
        return;
    }
    state.winner = winner;
    state.phase = GamePhase::Ending;
    state.phase_ticks = END_TICKS;
    state.arena_reset_dirty = true;
    state.recent_fireball_blasts.clear();

    let safe_pos = state.map_config.wait_pos();
    let uuids: Vec<u128> = state.players.keys().copied().collect();
    for uuid in uuids {
        crate::shop::close_player_menu(host, state, uuid);
        if let Some(p) = host.player(uuid) {
            let needs_safe_tp = state.players.get(&uuid).is_some_and(|bp| bp.eliminated || bp.respawn_ticks > 0)
                || p.entity().position(host).is_some_and(|pos| pos[1] < state.map_config.void_y + 16.0);
            clear_player_completely(host, state, p);
            if needs_safe_tp {
                let _ = p.entity().teleport_to_level(host, ARENA_LEVEL, safe_pos, Some([0.0, 0.0]));
            }
            let _ = p.set_game_mode(host, GameMode::Adventure);
            let _ = p.set_time(host, FIXED_DAY_TICKS, false);
        }
    }

    if let Some(w) = winner {
        for &uuid in state.players.keys() {
            if skip_title_for == Some(uuid) {
                continue;
            }
            if let Some(p) = host.player(uuid) {
                let _ = p.title_times(host, 10, 80, 20);
                let _ = p.title(host, keys::bold(format!("{} 胜利！", w.display_zh()), w.text_color()));
                let _ = p.subtitle(host, keys::colored("7 秒后自动重置场地并返回等待大厅", "gray"));
            }
        }
        broadcast_arena(host, state, keys::bold(format!("=== {} 赢得本局起床战争！ ===", w.display_zh()), w.text_color()));
        // Award wins ONLY to teammates who actually participated (never late-joining spectators!).
        let winners: Vec<u128> = state
            .players
            .iter()
            .filter_map(|(&u, bp)| (bp.team == w && bp.participated).then_some(u))
            .collect();
        for uuid in winners {
            let updated = if let Some(rec) = state.player_records.get_mut(&uuid) {
                rec.bw_wins += 1;
                Some(rec.clone())
            } else {
                None
            };
            if let Some(rec) = updated {
                update_showcase_summary(state, uuid, &rec);
            }
            save_player_record(host, state, uuid);
        }
        sound_arena(host, state, "minecraft:ui.toast.challenge_complete", 0.9, 1.0);
    } else {
        for &uuid in state.players.keys() {
            if skip_title_for == Some(uuid) {
                continue;
            }
            if let Some(p) = host.player(uuid) {
                let _ = p.title_times(host, 5, 50, 10);
                let _ = p.title(host, keys::bold("对局结束", "yellow"));
                let _ = p.subtitle(host, keys::colored("正在重置起床战争场地...", "gray"));
            }
        }
        broadcast_arena(host, state, keys::colored("对局已结束，7 秒后重置场地。", "yellow"));
    }
    state.showcase_refresh_needed = true;
}

pub fn reset_to_waiting(host: &mut dyn ServerHost, state: &mut ModState) {
    reset_arena(host, state);
    state.phase = GamePhase::Waiting;
    state.phase_ticks = 0;
    state.elapsed_ticks = 0;
    state.diamond_timer = 0;
    state.emerald_timer = 0;
    state.heal_pool_timer = 0;
    state.xp_timer = 0;
    state.bot_timer = 0;
    state.bot_tick_pending = false;
    state.bot_heal_pending = false;
    state.last_gen_tier = 0;
    state.winner = None;
    state.solo_practice_mode = false;
    state.last_attacker.clear();
    state.last_human_assist.clear();
    state.projectile_owner.clear();
    state.active_fireballs.clear();
    state.recent_fireball_blasts.clear();
    state.active_tnt.clear();
    state.pending_fireball_spawns.clear();
    state.pending_arrow_spawns.clear();
    state.fireball_cooldown.clear();
    state.egg_cooldown.clear();
    state.rescue_cooldown.clear();
    state.return_scroll_cooldown.clear();
    state.active_recalls.clear();
    state.bridge_eggs.clear();
    state.rescue_blocks.clear();
    state.teams = [
        TeamState::new(TeamColor::Red),
        TeamState::new(TeamColor::Blue),
        TeamState::new(TeamColor::Green),
        TeamState::new(TeamColor::Yellow),
    ];

    let uuids: Vec<u128> = state.players.keys().copied().collect();
    for uuid in uuids {
        crate::shop::close_player_menu(host, state, uuid);
        if let Some(bp) = state.players.get_mut(&uuid) {
            bp.eliminated = false;
            bp.participated = false;
            bp.respawn_ticks = 0;
            bp.armor_tier = 0;
            bp.has_shears = false;
            bp.kills = 0;
            bp.final_kills = 0;
            bp.beds_broken = 0;
        }
        if let Some(p) = host.player(uuid) {
            clear_player_completely(host, state, p);
            let _ = p.entity().teleport_to_level(host, ARENA_LEVEL, state.map_config.wait_pos(), Some([0.0, 0.0]));
            let _ = p.set_game_mode(host, GameMode::Adventure);
            let _ = p.set_time(host, FIXED_DAY_TICKS, false);
            give_waiting_items(host, p);
            send_bedwars_sidebar(host, state, p);
        }
    }
}

pub fn leave_bedwars_to_hub(host: &mut dyn ServerHost, state: &mut ModState, player: PlayerRef) {
    send_to_lobby(host, state, player);
}

/// Atomically removes a team's bed. Returns `true` if newly broken.
/// `breaker_override` allows AI bots to announce their own name in a single unified broadcast.
pub fn break_team_bed(
    host: &mut dyn ServerHost,
    state: &mut ModState,
    team: TeamColor,
    breaker_uuid: Option<u128>,
    breaker_name_override: Option<&str>,
) -> bool {
    if state.phase != GamePhase::Running || !state.team_state(team).bed_alive {
        return false;
    }
    if let Some(u) = breaker_uuid {
        if let Some(bp) = state.players.get(&u) {
            if bp.team == team || bp.eliminated || bp.respawn_ticks > 0 {
                return false;
            }
        }
    }
    state.team_state_mut(team).bed_alive = false;
    let Some(tc) = state.map_config.team(team) else {
        return false;
    };
    let [foot, head] = tc.bed_blocks();
    let bed_id = team.bed_block();
    state.building_world = true;
    fill(
        host,
        ARENA_LEVEL,
        foot[0].min(head[0]),
        foot[1].min(head[1]),
        foot[2].min(head[2]),
        foot[0].max(head[0]),
        foot[1].max(head[1]),
        foot[2].max(head[2]),
        "minecraft:air",
    );
    state.building_world = false;
    // Remove any stray bed item entity within 12 blocks.
    let _ = host.commands().run_command(&format!(
        "execute in {ARENA_LEVEL} positioned {} {} {} run kill @e[type=minecraft:item,distance=..12,nbt={{Item:{{id:\"{bed_id}\"}}}}]",
        foot[0], foot[1], foot[2]
    ));

    let breaker_name = if let Some(ov) = breaker_name_override {
        ov.to_string()
    } else if let Some(u) = breaker_uuid {
        if let Some(bp) = state.players.get_mut(&u) {
            bp.beds_broken += 1;
            let name = bp.name.clone();
            let updated = if let Some(rec) = state.player_records.get_mut(&u) {
                rec.bw_beds += 1;
                Some(rec.clone())
            } else {
                None
            };
            if let Some(rec) = updated {
                update_showcase_summary(state, u, &rec);
            }
            save_player_record(host, state, u);
            name
        } else {
            "神秘力量".to_string()
        }
    } else {
        "神秘力量".to_string()
    };

    broadcast_arena(
        host,
        state,
        keys::bold(
            format!("【床被摧毁】{} 的床被 {breaker_name} 挖掉了！", team.display_zh()),
            team.text_color(),
        ),
    );
    sound_arena(host, state, "minecraft:entity.ender_dragon.growl", 0.9, 0.9);
    for (uuid, bp) in &state.players {
        if bp.team == team && !bp.eliminated {
            if let Some(p) = host.player(*uuid) {
                let _ = p.title_times(host, 5, 50, 10);
                let _ = p.title(host, keys::bold("床已被摧毁！", "red"));
                let _ = p.subtitle(host, keys::colored("你阵亡后将无法再复活！", "yellow"));
            }
        }
    }
    true
}

/// Validates and resolves an attacker into a live opposing credit recipient.
/// Returns `None` if unattributed, expired, self, teammate, left BedWars, or eliminated.
pub fn resolve_valid_killer(
    state: &ModState,
    victim_team: TeamColor,
    victim_self: Attacker,
    entry: Option<(Attacker, u64)>,
) -> Option<Attacker> {
    let (att, t) = entry?;
    if state.tick.saturating_sub(t) > ATTACKER_MEMORY_TICKS || att == victim_self {
        return None;
    }
    match att {
        Attacker::Player(ku) => {
            if state.zones.get(&ku) != Some(&PlayerZone::Bedwars) {
                return None;
            }
            let kp = state.players.get(&ku)?;
            if kp.team == victim_team || kp.eliminated || kp.respawn_ticks > 0 {
                return None;
            }
            Some(att)
        }
        Attacker::Bot(bi) => {
            let b = state.bots.get(bi)?;
            if b.team == victim_team || b.eliminated {
                return None;
            }
            Some(att)
        }
    }
}

/// Gives transferred diamond stacks to a human killer; drops overflow at killer's feet so diamonds are never silently lost.
pub fn give_or_drop_diamonds(
    host: &mut dyn ServerHost,
    killer: PlayerRef,
    stacks: Vec<mod_api::ItemStack>,
) {
    let mut dropped_count = 0u32;
    let drop_pos = killer.entity().position(host);
    for st in stacks {
        let cnt = st.count();
        if killer.give_stack(host, st).is_err() {
            dropped_count = dropped_count.saturating_add(cnt);
        }
    }
    if dropped_count > 0 {
        if let Some(pos) = drop_pos {
            let mut rem = dropped_count;
            while rem > 0 {
                let chunk = rem.min(64);
                let _ = host.commands().run_command(&format!(
                    "execute in {ARENA_LEVEL} run summon minecraft:item {:.2} {:.2} {:.2} {{Item:{{id:\"minecraft:diamond\",count:{chunk}}}}}",
                    pos[0], pos[1] + 0.3, pos[2]
                ));
                rem -= chunk;
            }
        }
        let _ = killer.tell(
            host,
            keys::colored(format!("背包已满，{dropped_count} 颗钻石已掉落在你脚下！"), "yellow"),
        );
    }
}

pub fn handle_player_death(
    host: &mut dyn ServerHost,
    state: &mut ModState,
    victim_uuid: u128,
    reason: &str,
) {
    if state.phase != GamePhase::Running {
        return;
    }
    if state.zones.get(&victim_uuid) != Some(&PlayerZone::Bedwars) {
        return;
    }
    let Some(victim) = host.player(victim_uuid) else {
        return;
    };
    let Some(v_info) = state.players.get(&victim_uuid).cloned() else {
        return;
    };
    if v_info.eliminated || v_info.respawn_ticks > 0 {
        return;
    }

    let raw_att = state.last_attacker.remove(&victim_uuid);
    let assist_opt = state.last_human_assist.remove(&victim_uuid);
    state.active_recalls.remove(&victim_uuid);
    let killer_opt = resolve_valid_killer(
        state,
        v_info.team,
        Attacker::Player(victim_uuid),
        raw_att,
    );

    // Gather victim diamonds + XP levels + any unconverted raw iron/gold/emerald picked up 0-4 ticks ago.
    let mut dropped_diamonds = Vec::new();
    let mut diamond_count = 0u32;
    let mut raw_xp = 0u32;
    if let Some(slots) = victim.inventory_slots(host) {
        for (_, stack) in slots {
            match stack.item().id(host).as_str() {
                "minecraft:diamond" => {
                    diamond_count = diamond_count.saturating_add(stack.count());
                    dropped_diamonds.push(stack);
                }
                "minecraft:iron_ingot" => raw_xp = raw_xp.saturating_add(stack.count().saturating_mul(XP_PER_IRON)),
                "minecraft:gold_ingot" => raw_xp = raw_xp.saturating_add(stack.count().saturating_mul(XP_PER_GOLD)),
                "minecraft:emerald" => raw_xp = raw_xp.saturating_add(stack.count().saturating_mul(XP_PER_EMERALD)),
                _ => {}
            }
        }
    }
    let victim_xp_total = (victim.experience(host).map(|e| e.level).unwrap_or(0).max(0) as u32)
        .saturating_add(raw_xp);
    // Confirmed rule: NO minimum floor — transfer floor(victim_xp * 0.7), and 100% of diamonds!
    // When `killer_opt` is `None` (self-walk into void, expired, teammate, or left), resources are burned/lost!
    let transfer_xp = ((victim_xp_total as f64) * 0.7).floor() as i32;
    let bed_alive = state.team_state(v_info.team).bed_alive;

    let mut killer_name: Option<String> = None;
    match killer_opt {
        Some(Attacker::Player(k_uuid)) => {
            if let Some(killer) = host.player(k_uuid) {
                if !dropped_diamonds.is_empty() {
                    give_or_drop_diamonds(host, killer, dropped_diamonds);
                }
                if transfer_xp > 0 {
                    let _ = killer.give_levels(host, transfer_xp);
                    let _ = killer.action_bar(
                        host,
                        keys::bold(format!("击杀 {}！+{transfer_xp} 经验", v_info.name), "green"),
                    );
                } else {
                    let _ = killer.action_bar(host, keys::bold(format!("击杀 {}！", v_info.name), "green"));
                }
                let _ = killer.play_sound(host, "minecraft:entity.experience_orb.pickup", SoundSource::Players, 0.7, 1.35);
            }
            if let Some(kp) = state.players.get_mut(&k_uuid) {
                kp.kills += 1;
                if !bed_alive {
                    kp.final_kills += 1;
                }
                killer_name = Some(kp.name.clone());
            }
            let updated = if let Some(rec) = state.player_records.get_mut(&k_uuid) {
                rec.bw_kills += 1;
                Some(rec.clone())
            } else {
                None
            };
            if let Some(rec) = updated {
                update_showcase_summary(state, k_uuid, &rec);
            }
            save_player_record(host, state, k_uuid);
        }
        Some(Attacker::Bot(bi)) => {
            if let Some(b) = state.bots.get_mut(bi) {
                b.xp += transfer_xp as f64;
                b.diamonds = b.diamonds.saturating_add(diamond_count);
                killer_name = Some(b.name.clone());
            }
            // Assist notice for a human who damaged the victim before the AI got the last hit (no kill credit).
            if let Some((au, at)) = assist_opt {
                if state.tick.saturating_sub(at) <= ATTACKER_MEMORY_TICKS
                    && state.zones.get(&au) == Some(&PlayerZone::Bedwars)
                    && state.players.get(&au).is_some_and(|p| p.team != v_info.team && !p.eliminated)
                {
                    if let Some(ap) = host.player(au) {
                        let _ = ap.action_bar(host, keys::colored(format!("助攻: {}", v_info.name), "yellow"));
                    }
                }
            }
        }
        None => {
            // Unattributed void/fall/self/teammate death: all XP and diamonds vanish cleanly.
        }
    }

    let msg = match (killer_name, bed_alive) {
        (Some(kn), true) => format!("{} {} 被 {kn} 击杀", v_info.team.display_zh(), v_info.name),
        (Some(kn), false) => format!("{} {} 被 {kn} 击杀 [终极击杀!]", v_info.team.display_zh(), v_info.name),
        (None, true) => format!("{} {} {reason}", v_info.team.display_zh(), v_info.name),
        (None, false) => format!("{} {} {reason} [终极击杀!]", v_info.team.display_zh(), v_info.name),
    };
    broadcast_arena(host, state, keys::colored(msg, if bed_alive { "gray" } else { "aqua" }));

    // Clear inventory ONLY — Ender Chest contents MUST persist across in-match death & respawn!
    clear_player_inventory_only(host, state, victim);
    let _ = victim.set_game_mode(host, GameMode::Spectator);
    let _ = victim.entity().teleport_to_level(host, ARENA_LEVEL, state.map_config.spectator_pos(), Some([0.0, 20.0]));

    if let Some(vp) = state.players.get_mut(&victim_uuid) {
        if bed_alive {
            vp.respawn_ticks = RESPAWN_TICKS;
        } else {
            vp.eliminated = true;
            vp.respawn_ticks = 0;
        }
    }

    if !bed_alive {
        let _ = victim.title_times(host, 5, 60, 10);
        let _ = victim.title(host, keys::bold("你已被淘汰！", "red"));
        let _ = victim.subtitle(host, keys::colored("你已进入观战模式，可输入 /hub 回大厅", "gray"));
        if let Some(w) = state.check_winner() {
            end_match(host, state, Some(w), Some(victim_uuid));
        } else if state.alive_teams().is_empty() {
            end_match(host, state, None, Some(victim_uuid));
        }
    }
}

/// Counts TOTAL item quantity matching `item_id` (not raw entity count!) so stacks of 64
/// never overflow generators and trash items can never jam diamond/emerald spawners.
fn spawn_resource_item(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [f64; 3],
    item_id: &str,
    cap: usize,
) {
    if let Some(items) = level.item_entities(host) {
        let mut total_count = 0usize;
        for (e, it) in items {
            if it.item().id(host) != item_id {
                continue;
            }
            if let Some(ep) = e.position(host) {
                if (ep[0] - pos[0]).abs() <= 2.5
                    && (ep[1] - pos[1]).abs() <= 2.0
                    && (ep[2] - pos[2]).abs() <= 2.5
                {
                    total_count = total_count.saturating_add(it.count() as usize);
                }
            }
        }
        if total_count >= cap {
            return;
        }
    }
    let cmd = format!(
        "execute in {ARENA_LEVEL} run summon minecraft:item {:.2} {:.2} {:.2} {{Item:{{id:\"{item_id}\",count:1}}}}",
        pos[0], pos[1], pos[2]
    );
    let _ = host.commands().run_command(&cmd);
}

pub fn team_base_xp_per_tick(state: &ModState, team: TeamColor) -> f64 {
    let base_mult = state.gen_base_multiplier();
    let forge = state.team_state(team).upgrades.forge;
    let base_iron = match forge {
        0 => 40.0,
        1 => 28.0,
        2 => 20.0,
        3 => 14.0,
        _ => 10.0,
    };
    let base_gold = match forge {
        0 => 140.0,
        1 => 100.0,
        2 => 75.0,
        3 => 55.0,
        _ => 40.0,
    };
    let iron_interval = (base_iron / base_mult).round().max(4.0);
    let gold_interval = (base_gold / base_mult).round().max(12.0);
    let mut per_tick = (XP_PER_IRON as f64) / iron_interval + (XP_PER_GOLD as f64) / gold_interval;
    if forge >= 3 {
        let forge_em_interval = (600.0 / base_mult).round().max(60.0);
        per_tick += (XP_PER_EMERALD as f64) / forge_em_interval;
    }
    per_tick
}

/// Runs resource generator spawning + stacked item cap checks.
/// MUST be called inside `level_tick_post` for `ARENA_LEVEL` so `level.item_entities(host)` returns `Some(...)`!
pub fn tick_arena_generators(host: &mut dyn ServerHost, state: &mut ModState) {
    if state.phase != GamePhase::Running {
        return;
    }
    let Some(level) = find_level(host, ARENA_LEVEL) else {
        return;
    };
    let enabled_teams = state.map_config.enabled_teams();
    for team in enabled_teams {
        let Some(tc) = state.map_config.team(team) else {
            continue;
        };
        let gp = tc.iron_gen;
        let gpos = tc.gold_gen;
        let base_mult = state.gen_base_multiplier();
        let forge = state.team_state(team).upgrades.forge;
        let base_iron = match forge {
            0 => 40.0,
            1 => 28.0,
            2 => 20.0,
            3 => 14.0,
            _ => 10.0,
        };
        let base_gold = match forge {
            0 => 140.0,
            1 => 100.0,
            2 => 75.0,
            3 => 55.0,
            _ => 40.0,
        };
        let iron_interval = ((base_iron / base_mult).round() as u32).max(4);
        let gold_interval = ((base_gold / base_mult).round() as u32).max(12);
        let forge_em_interval = ((600.0 / base_mult).round() as u32).max(60);
        let iron_pos = [gp[0] as f64 + 0.5, gp[1] as f64 + 0.6, gp[2] as f64 + 0.5];
        let gold_pos = [gpos[0] as f64 + 0.5, gpos[1] as f64 + 0.6, gpos[2] as f64 + 0.5];

        let (spawn_iron, spawn_gold, spawn_em) = {
            let ts = state.team_state_mut(team);
            ts.iron_timer += 1;
            ts.gold_timer += 1;
            let si = if ts.iron_timer >= iron_interval {
                ts.iron_timer = 0;
                true
            } else {
                false
            };
            let sg = if ts.gold_timer >= gold_interval {
                ts.gold_timer = 0;
                true
            } else {
                false
            };
            let se = if forge >= 3 {
                ts.emerald_timer += 1;
                if ts.emerald_timer >= forge_em_interval {
                    ts.emerald_timer = 0;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            (si, sg, se)
        };
        if spawn_iron {
            spawn_resource_item(host, level, iron_pos, "minecraft:iron_ingot", 24);
        }
        if spawn_gold {
            spawn_resource_item(host, level, gold_pos, "minecraft:gold_ingot", 8);
        }
        if spawn_em {
            spawn_resource_item(host, level, gold_pos, "minecraft:emerald", 3);
        }
    }

    // Diamond islands
    state.diamond_timer += 1;
    if state.diamond_timer >= state.diamond_interval_ticks() {
        state.diamond_timer = 0;
        let islands = state.map_config.diamond_islands.clone();
        for [dx, dy, dz] in islands {
            spawn_resource_item(
                host,
                level,
                [dx as f64 + 0.5, dy as f64 + 0.6, dz as f64 + 0.5],
                "minecraft:diamond",
                4,
            );
        }
    }

    // Center emerald generators (4x faster in v0.3.0: base=200 ticks = 10s at 1.0x!)
    state.emerald_timer += 1;
    if state.emerald_timer >= state.emerald_interval_ticks() {
        state.emerald_timer = 0;
        let ems = state.map_config.emerald_gens.clone();
        for [ex, ey, ez] in ems {
            spawn_resource_item(
                host,
                level,
                [ex as f64 + 0.5, ey as f64 + 0.6, ez as f64 + 0.5],
                "minecraft:emerald",
                4,
            );
        }
    }
}

pub fn tick_bedwars(host: &mut dyn ServerHost, state: &mut ModState) {
    // Note: entity-dependent arena work (`resolve_pending_projectiles`, generators, `tick_bots`,
    // `apply_team_heal_pool_to_bots`) runs in `level_tick_post` for `ARENA_LEVEL` because Horizon
    // `0ee5716` only returns `Some(...)` from `all_entities`/`item_entities` when `self.dim == level`!

    match state.phase {
        GamePhase::Waiting => {
            let wait_pos = state.map_config.wait_pos();
            let uuids: Vec<u128> = state.players.keys().copied().collect();
            for u in uuids {
                if let Some(p) = host.player(u) {
                    if p.dimension(host).map(|d| d.to_string()).as_deref() == Some(ARENA_LEVEL) {
                        if let Some(pos) = p.entity().position(host) {
                            if pos[1] < wait_pos[1] - 14.0 {
                                let _ = p.entity().teleport_to_level(host, ARENA_LEVEL, wait_pos, Some([0.0, 0.0]));
                            }
                        }
                    }
                }
            }
        }
        GamePhase::Countdown => {
            if state.players.is_empty() {
                state.phase = GamePhase::Waiting;
                state.phase_ticks = 0;
                return;
            }
            let wait_pos = state.map_config.wait_pos();
            let uuids: Vec<u128> = state.players.keys().copied().collect();
            for u in uuids {
                if let Some(p) = host.player(u) {
                    if p.dimension(host).map(|d| d.to_string()).as_deref() == Some(ARENA_LEVEL) {
                        if let Some(pos) = p.entity().position(host) {
                            if pos[1] < wait_pos[1] - 14.0 {
                                let _ = p.entity().teleport_to_level(host, ARENA_LEVEL, wait_pos, Some([0.0, 0.0]));
                            }
                        }
                    }
                }
            }
            if state.phase_ticks == 0 {
                begin_running_match(host, state);
                return;
            }
            if state.phase_ticks % 20 == 0 {
                let secs = state.phase_ticks / 20;
                title_arena(
                    host,
                    state,
                    keys::bold(format!("{secs}"), if secs <= 2 { "red" } else { "yellow" }),
                    keys::colored("起床战争即将开始", "white"),
                    0,
                    22,
                    3,
                );
                let pitch = 1.0 + (5u32.saturating_sub(secs)) as f32 * 0.1;
                sound_arena(host, state, "minecraft:block.note_block.pling", 0.8, pitch);
            }
            state.phase_ticks -= 1;
        }
        GamePhase::Running => {
            state.elapsed_ticks += 1;

            // Prune stale fireball/TNT tracking entries (active fireballs refresh every tick while alive).
            let now = state.tick;
            state.active_fireballs.retain(|_, (_, _, t)| now.saturating_sub(*t) <= 40);
            state.recent_fireball_blasts.retain(|(_, t)| now.saturating_sub(*t) <= 8);
            state.active_tnt.retain(|(_, _, t)| now.saturating_sub(*t) <= 160);
            state.projectile_owner.retain(|_, (_, t)| now.saturating_sub(*t) <= 400);

            // Announce time-based base generator escalation milestones.
            let gen_tier = state.gen_base_tier();
            if gen_tier > state.last_gen_tier {
                state.last_gen_tier = gen_tier;
                let mult = state.gen_base_multiplier();
                let max_t = state.active_gen_scaling().max_tier();
                let cap_note = if gen_tier >= max_t { "（已达上限）" } else { "" };
                broadcast_arena(
                    host,
                    state,
                    keys::bold(
                        format!("【资源产量升级 {gen_tier}/{max_t}】全图基础产量提升至 {mult:.2}x{cap_note}（与钻石熔炉升级相乘！）"),
                        "gold",
                    ),
                );
                title_arena(
                    host,
                    state,
                    keys::bold(format!("基础产量 {mult:.2}x"), "gold"),
                    keys::colored(format!("时间增产阶梯 {gen_tier}/{max_t}{cap_note}"), "yellow"),
                    5,
                    50,
                    10,
                );
                sound_arena(host, state, "minecraft:block.note_block.chime", 0.9, 1.2);
            }

            // Tick bot respawn timers every single tick for exact 5.00s respawns!
            crate::ai::tick_bot_respawn_timers(host, state);

            // Tick player respawn timers & void check (only while physically inside ARENA_LEVEL!)
            let mut to_kill_void = Vec::new();
            let mut to_respawn = Vec::new();
            let mut to_eliminate_missing = Vec::new();
            for (&uuid, bp) in state.players.iter_mut() {
                if bp.eliminated {
                    continue;
                }
                if bp.respawn_ticks > 0 {
                    bp.respawn_ticks -= 1;
                    if bp.respawn_ticks == 0 {
                        to_respawn.push((uuid, bp.clone()));
                    } else if bp.respawn_ticks % 20 == 0 {
                        let secs = bp.respawn_ticks / 20;
                        if let Some(p) = host.player(uuid) {
                            let _ = p.title_times(host, 0, 22, 2);
                            let _ = p.title(host, keys::bold("你已阵亡", "red"));
                            let _ = p.subtitle(host, keys::colored(format!("{secs} 秒后复活..."), "yellow"));
                        }
                    }
                    continue;
                }
                if let Some(p) = host.player(uuid) {
                    if p.dimension(host).map(|d| d.to_string()).as_deref() == Some(ARENA_LEVEL) {
                        if let Some(pos) = p.entity().position(host) {
                            if pos[1] < state.map_config.void_y {
                                to_kill_void.push(uuid);
                            }
                        }
                    }
                } else {
                    to_eliminate_missing.push(uuid);
                }
            }
            let removed_any = !to_eliminate_missing.is_empty();
            for u in to_eliminate_missing {
                state.players.remove(&u);
            }
            if removed_any {
                if let Some(w) = state.check_winner() {
                    end_match(host, state, Some(w), None);
                    return;
                } else if state.alive_teams().is_empty() {
                    end_match(host, state, None, None);
                    return;
                }
            }
            for uuid in to_kill_void {
                handle_player_death(host, state, uuid, "掉入了虚空");
                if state.phase != GamePhase::Running {
                    return;
                }
            }
            for (uuid, bp) in to_respawn {
                if state.phase != GamePhase::Running {
                    return;
                }
                let Some(p) = host.player(uuid) else {
                    state.players.remove(&uuid);
                    continue;
                };
                let Some(tc) = state.map_config.team(bp.team) else {
                    if let Some(m) = state.players.get_mut(&uuid) {
                        m.eliminated = true;
                    }
                    continue;
                };
                let (pos, rot) = tc.spawn_pos();
                let _ = p.entity().teleport_to_level(host, ARENA_LEVEL, pos, Some(rot));
                let _ = p.set_game_mode(host, GameMode::Survival);
                give_spawn_kit(host, state, p, &bp);
                let _ = p.title_times(host, 0, 25, 10);
                let _ = p.title(host, keys::bold("已复活！", "green"));
                let _ = p.subtitle(host, keys::colored("继续战斗！", "gray"));
            }

            if state.phase != GamePhase::Running {
                return;
            }

            // Resource generators now run inside `level_tick_post` for `ARENA_LEVEL` (`tick_arena_generators`)
            // so `level.item_entities(host)` accurately counts stacked drops instead of returning `None`!

            // Auto-convert picked-up iron/gold/emerald into XP levels (keep Diamonds!)
            state.xp_timer += 1;
            if state.xp_timer >= 5 {
                state.xp_timer = 0;
                convert_currencies_to_xp(host, state);
                for (&uuid, bp) in &state.players {
                    if bp.eliminated || bp.respawn_ticks > 0 {
                        continue;
                    }
                    if let Some(p) = host.player(uuid) {
                        if p.dimension(host).map(|d| d.to_string()).as_deref() == Some(ARENA_LEVEL) {
                            let _ = p.set_food_level(host, 20);
                            let _ = p.set_saturation(host, 0.0);
                            let _ = p.set_exhaustion(host, 0.0);
                        }
                    }
                }
            }

            tick_bridge_eggs(host, state);
            tick_rescue_blocks(host, state);
            tick_active_recalls(host, state);

            // Schedule AI bots every 6 ticks (0.3s) — executed inside `level_tick_post` for `ARENA_LEVEL`!
            state.bot_timer += 1;
            if state.bot_timer >= 6 {
                state.bot_timer = 0;
                state.bot_tick_pending = true;
            }

            // Heal pool & Haste upgrades (players here; bots run inside `level_tick_post` for `ARENA_LEVEL`!)
            state.heal_pool_timer += 1;
            if state.heal_pool_timer >= 40 {
                state.heal_pool_timer = 0;
                let players: Vec<BedwarsPlayer> = state.players.values().cloned().collect();
                for bp in players {
                    if bp.eliminated || bp.respawn_ticks > 0 {
                        continue;
                    }
                    let Some(p) = host.player(bp.uuid) else {
                        continue;
                    };
                    let up = state.team_state(bp.team).upgrades;
                    if let Some(lv) = host.living(p.entity()) {
                        if up.haste > 0 {
                            if let Some(eff) = keys::make_effect("minecraft:haste", 80, (up.haste - 1) as i32, false) {
                                let _ = lv.add_effect(host, &eff);
                            }
                        }
                        if up.heal_pool {
                            if let Some(pos) = p.entity().position(host) {
                                let near = state
                                    .map_config
                                    .team(bp.team)
                                    .is_some_and(|tc| tc.is_near_base(pos, state.map_config.island_heal_radius));
                                if near {
                                    if let Some(eff) = keys::make_effect("minecraft:regeneration", 80, 0, false) {
                                        let _ = lv.add_effect(host, &eff);
                                    }
                                }
                            }
                        }
                    }
                }
                state.bot_heal_pending = true;
            }
        }
        GamePhase::Ending => {
            let safe_pos = state.map_config.wait_pos();
            let uuids: Vec<u128> = state.players.keys().copied().collect();
            for u in uuids {
                if let Some(p) = host.player(u) {
                    if p.dimension(host).map(|d| d.to_string()).as_deref() == Some(ARENA_LEVEL) {
                        if let Some(pos) = p.entity().position(host) {
                            if pos[1] < state.map_config.void_y + 16.0 {
                                let _ = p.entity().teleport_to_level(host, ARENA_LEVEL, safe_pos, Some([0.0, 0.0]));
                            }
                        }
                    }
                }
            }
            if state.phase_ticks == 0 {
                reset_to_waiting(host, state);
            } else {
                state.phase_ticks -= 1;
            }
        }
    }
}

pub fn send_bedwars_sidebar(host: &mut dyn ServerHost, state: &ModState, player: PlayerRef) {
    let bp = state.players.get(&player.uuid());
    let secs = state.elapsed_ticks / 20;
    let clock = format!("{:02}:{:02}", secs / 60, secs % 60);
    let mut lines = vec![
        SidebarLine::new(
            keys::colored(
                match state.phase {
                    GamePhase::Waiting => "状态: 等待开局".into(),
                    GamePhase::Countdown => format!("倒计时: {}s", (state.phase_ticks + 19) / 20),
                    GamePhase::Running => format!("时间: {clock}"),
                    GamePhase::Ending => "状态: 结算中".into(),
                },
                "gray",
            ),
            None,
        ),
        SidebarLine::new(keys::colored("──────────────", "dark_gray"), None),
    ];

    for team in state.map_config.enabled_teams() {
        let human_alive = state.players.values().filter(|p| p.team == team && !p.eliminated).count();
        let bot_alive = state.bots.iter().filter(|b| b.team == team && !b.eliminated).count();
        let alive_count = human_alive + bot_alive;
        let bed_alive = state.team_state(team).bed_alive;
        let mark = if bed_alive {
            "✓"
        } else if alive_count > 0 {
            "!"
        } else {
            "×"
        };
        let tag = if bp.is_some_and(|b| b.team == team) {
            " (你)"
        } else if bot_alive > 0 && human_alive == 0 {
            " (AI)"
        } else if bot_alive > 0 {
            " (混编)"
        } else {
            ""
        };
        lines.push(SidebarLine::new(
            keys::colored(format!("{mark} {} ({alive_count}){tag}", team.display_zh()), team.text_color()),
            None,
        ));
    }

    lines.push(SidebarLine::new(keys::colored("──────────────", "dark_gray"), None));
    if state.phase == GamePhase::Running && state.gen_base_tier() > 0 {
        let mult = state.gen_base_multiplier();
        lines.push(SidebarLine::new(
            keys::colored(format!("产量速率: {mult:.2}x (T{})", state.gen_base_tier()), "gold"),
            None,
        ));
    }
    if let Some(b) = bp {
        let xp = host.player(player.uuid()).and_then(|p| p.experience(host)).map(|e| e.level).unwrap_or(0);
        lines.push(SidebarLine::new(
            keys::colored(format!("经验:{xp} 杀:{} 终:{} 床:{}", b.kills, b.final_kills, b.beds_broken), "green"),
            None,
        ));
    }
    if state.solo_practice_mode && state.phase == GamePhase::Running {
        lines.push(SidebarLine::new(keys::colored("[自由练习 | Practice]", "gold"), None));
    }
    lines.push(SidebarLine::new(keys::colored("/bw shop  /hub", "gray"), None));

    let sidebar = Sidebar::new(keys::bold("  起床战争 BEDWARS  ", "red"), lines);
    let _ = player.set_sidebar(host, Some(sidebar));
}

pub fn resolve_pending_projectiles(host: &dyn ServerHost, state: &mut ModState) {
    let now = state.tick;
    state.recent_fireball_blasts.retain(|(_, t)| now.saturating_sub(*t) <= 8);
    if state.pending_fireball_spawns.is_empty()
        && state.pending_arrow_spawns.is_empty()
        && state.active_fireballs.is_empty()
    {
        return;
    }
    let Some(level) = find_level(host, ARENA_LEVEL) else {
        return;
    };
    let Some(ents) = level.all_entities(host) else {
        return;
    };
    let mut fb_found = Vec::new();
    let mut ar_found = Vec::new();
    let mut seen_active_fb = std::collections::HashSet::new();
    for e in ents {
        let id = e.id();
        let pos = e.position(host).unwrap_or([0.0, 0.0, 0.0]);
        if let Some(entry) = state.active_fireballs.get_mut(&id) {
            entry.1 = pos;
            entry.2 = now;
            seen_active_fb.insert(id);
        }
        if state.pending_fireball_spawns.is_empty() && state.pending_arrow_spawns.is_empty() {
            continue;
        }
        let Some(tags) = e.tags(host) else {
            continue;
        };
        if !state.pending_fireball_spawns.is_empty() {
            if let Some((ptag, owner, _)) = state
                .pending_fireball_spawns
                .iter()
                .find(|(t, _, _)| tags.iter().any(|x| x == t))
            {
                fb_found.push((ptag.clone(), id, *owner, pos));
                seen_active_fb.insert(id);
            }
        }
        if !state.pending_arrow_spawns.is_empty() {
            if let Some((ptag, owner, _)) = state
                .pending_arrow_spawns
                .iter()
                .find(|(t, _, _)| tags.iter().any(|x| x == t))
            {
                ar_found.push((ptag.clone(), id, *owner));
            }
        }
    }
    // Move disappeared active fireballs into `recent_fireball_blasts` (8 ticks) so post-impact HurtSource still matches!
    let vanished: Vec<u32> = state
        .active_fireballs
        .keys()
        .copied()
        .filter(|id| !seen_active_fb.contains(id))
        .collect();
    for vid in vanished {
        if let Some((_, last_pos, _)) = state.active_fireballs.remove(&vid) {
            state.recent_fireball_blasts.push((last_pos, now));
        }
    }
    for (ptag, id, owner, pos) in fb_found {
        state.projectile_owner.insert(id, (owner, now));
        state.active_fireballs.insert(id, (owner, pos, now));
        state.pending_fireball_spawns.retain(|(t, _, _)| t != &ptag);
    }
    for (ptag, id, owner) in ar_found {
        state.projectile_owner.insert(id, (owner, now));
        state.pending_arrow_spawns.retain(|(t, _, _)| t != &ptag);
    }
    state.pending_fireball_spawns.retain(|(_, _, t)| now.saturating_sub(*t) <= 40);
    state.pending_arrow_spawns.retain(|(_, _, t)| now.saturating_sub(*t) <= 40);
}

pub fn fire_fireball(host: &mut dyn ServerHost, state: &mut ModState, uuid: u128) {
    if state.phase != GamePhase::Running || state.zones.get(&uuid) != Some(&PlayerZone::Bedwars) {
        return;
    }
    if !state.players.get(&uuid).is_some_and(|bp| !bp.eliminated && bp.respawn_ticks == 0) {
        return;
    }
    let last = state.fireball_cooldown.get(&uuid).copied().unwrap_or(0);
    if state.tick.saturating_sub(last) < FIREBALL_COOLDOWN_TICKS {
        return;
    }
    let Some(player) = host.player(uuid) else {
        return;
    };
    let Some(eye) = player.entity().eye_position(host) else {
        return;
    };
    let Some(dir) = player.entity().view_vector(host) else {
        return;
    };
    if !eye.iter().all(|v| v.is_finite()) || !dir.iter().all(|v| v.is_finite()) {
        return;
    }
    let dlen = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if dlen < 1e-4 {
        return;
    }
    let nd = [dir[0] / dlen, dir[1] / dlen, dir[2] / dlen];

    // Check player actually owns a fire charge before spawning.
    let charge_slot = player.inventory_slots(host).and_then(|slots| {
        slots
            .into_iter()
            .find(|(_, st)| st.item().id(host) == "minecraft:fire_charge")
    });
    let Some((slot, mut stack)) = charge_slot else {
        return;
    };

    // Short raymarch from eye (0.25..=1.2) so standing flush against a 1-block wall never spawns inside/behind it!
    let mut spawn_dist = 0.25;
    for step in 1..=5 {
        let d = step as f64 * 0.24;
        let test = [
            (eye[0] + nd[0] * d).floor() as i32,
            (eye[1] + nd[1] * d).floor() as i32,
            (eye[2] + nd[2] * d).floor() as i32,
        ];
        if state.is_solid(test) {
            break;
        }
        spawn_dist = d;
    }
    let pos = [
        eye[0] + nd[0] * spawn_dist,
        eye[1] + nd[1] * spawn_dist,
        eye[2] + nd[2] * spawn_dist,
    ];
    let vel = [nd[0] * 1.15, nd[1] * 1.15, nd[2] * 1.15];
    let seq = state.next_proj_seq;
    state.next_proj_seq = state.next_proj_seq.wrapping_add(1);
    let proj_tag = format!("bw_fb_{seq}");
    let owner_arr = keys::uuid_to_nbt_int_array(uuid);
    // Horizon 26.4.1 uses `acceleration_power` (double) instead of legacy `power:[...]`.
    let cmd = format!(
        "execute in {ARENA_LEVEL} run summon minecraft:fireball {:.3} {:.3} {:.3} {{Owner:{owner_arr},Tags:[\"bw_fb\",\"{proj_tag}\"],Motion:[{:.3},{:.3},{:.3}],acceleration_power:0.1d,ExplosionPower:2b}}",
        pos[0], pos[1], pos[2], vel[0], vel[1], vel[2]
    );
    crate::clear_arena_join_buffer();
    if !host.commands().run_command(&cmd) {
        let _ = player.tell(host, keys::colored("烈焰弹发射失败，未消耗物品。", "red"));
        return;
    }

    // Consume 1 fire charge ONLY after summon succeeded!
    let c = stack.count();
    if c <= 1 {
        let _ = player.set_inventory_slot(host, slot, None);
    } else {
        let _ = stack.set_count(c - 1);
        let _ = player.set_inventory_slot(host, slot, Some(stack));
    }

    state.fireball_cooldown.insert(uuid, state.tick);
    // Capture exact entity_id synchronously via `entity_join_level` buffer (works across runtime levels!).
    if let Some(eid) = crate::take_last_arena_join_id("minecraft:fireball") {
        state.projectile_owner.insert(eid, (Attacker::Player(uuid), state.tick));
        state.active_fireballs.insert(eid, (Attacker::Player(uuid), pos, state.tick));
    } else {
        state.pending_fireball_spawns.push((proj_tag, Attacker::Player(uuid), state.tick));
        resolve_pending_projectiles(host, state);
    }
    let _ = player.play_sound(host, "minecraft:item.firecharge.use", SoundSource::Players, 0.9, 1.0);
}

pub fn convert_currencies_to_xp(host: &mut dyn ServerHost, state: &ModState) {
    for (&uuid, bp) in &state.players {
        if bp.eliminated || bp.respawn_ticks > 0 {
            continue;
        }
        let Some(player) = host.player(uuid) else {
            continue;
        };
        if player.dimension(host).map(|d| d.to_string()).as_deref() != Some(ARENA_LEVEL) {
            continue;
        }
        let Some(slots) = player.inventory_slots(host) else {
            continue;
        };
        let mut gained = 0u32;
        let mut iron_n = 0u32;
        let mut gold_n = 0u32;
        let mut em_n = 0u32;
        let mut to_clear = Vec::new();
        for (slot, stack) in slots {
            match stack.item().id(host).as_str() {
                "minecraft:iron_ingot" => {
                    let c = stack.count();
                    iron_n = iron_n.saturating_add(c);
                    gained = gained.saturating_add(c.saturating_mul(XP_PER_IRON));
                    to_clear.push(slot);
                }
                "minecraft:gold_ingot" => {
                    let c = stack.count();
                    gold_n = gold_n.saturating_add(c);
                    gained = gained.saturating_add(c.saturating_mul(XP_PER_GOLD));
                    to_clear.push(slot);
                }
                "minecraft:emerald" => {
                    let c = stack.count();
                    em_n = em_n.saturating_add(c);
                    gained = gained.saturating_add(c.saturating_mul(XP_PER_EMERALD));
                    to_clear.push(slot);
                }
                _ => {}
            }
        }
        if gained > 0 {
            for slot in to_clear {
                let _ = player.set_inventory_slot(host, slot, None);
            }
            let _ = player.give_levels(host, gained.min(i32::MAX as u32) as i32);
            let _ = player.play_sound(
                host,
                "minecraft:entity.experience_orb.pickup",
                SoundSource::Players,
                0.5,
                1.25,
            );
            let mut parts = Vec::new();
            if iron_n > 0 {
                parts.push(format!("{iron_n}铁"));
            }
            if gold_n > 0 {
                parts.push(format!("{gold_n}金"));
            }
            if em_n > 0 {
                parts.push(format!("{em_n}绿宝石"));
            }
            let _ = player.action_bar(
                host,
                keys::bold(format!("+{gained} 经验 ({})", parts.join("+")), "green"),
            );
        }
    }
}

/// Shared Bridge Egg launcher used by BOTH players and AI bots!
pub fn spawn_bridge_egg_at(
    host: &mut dyn ServerHost,
    state: &mut ModState,
    team: TeamColor,
    feet: [f64; 3],
    dir: [f64; 3],
) -> bool {
    if !feet.iter().all(|v| v.is_finite()) || !dir.iter().all(|v| v.is_finite()) {
        return false;
    }
    let dlen = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if dlen < 1e-4 {
        return false;
    }
    let nd = [dir[0] / dlen, dir[1] / dlen, dir[2] / dlen];
    let base_y = feet[1].floor();
    let player_cell = [feet[0].floor() as i32, base_y as i32, feet[2].floor() as i32];
    let head_cell = [player_cell[0], player_cell[1] + 1, player_cell[2]];
    let min_x = state.map_config.build_bounds.min[0] - 8;
    let max_x = state.map_config.build_bounds.max[0] + 8;
    let min_z = state.map_config.build_bounds.min[2] - 8;
    let max_z = state.map_config.build_bounds.max[2] + 8;
    let min_y = state.map_config.void_y as i32 + 1;
    let max_y = state.map_config.build_bounds.max[1].max(state.map_config.waiting_box.pos[1] - 2);
    if player_cell[0] < min_x || player_cell[0] > max_x || player_cell[2] < min_z || player_cell[2] > max_z || player_cell[1] < min_y || player_cell[1] > max_y {
        return false;
    }

    let pos = [feet[0] + nd[0] * 0.5, base_y + 0.5, feet[2] + nd[2] * 0.5];
    let vel = [nd[0] * 1.15, (nd[1] * 0.75).clamp(-0.25, 0.35), nd[2] * 1.15];
    let start_bx = pos[0].floor() as i32;
    let start_by = base_y as i32;
    let start_bz = pos[2].floor() as i32;
    let start_side = if vel[0].abs() >= vel[2].abs() {
        [start_bx, start_by, start_bz + 1]
    } else {
        [start_bx + 1, start_by, start_bz]
    };
    let mut left_launch = false;
    if start_by >= min_y && start_by <= max_y && [start_bx, start_by, start_bz] != player_cell {
        state.building_world = true;
        for p in [[start_bx, start_by, start_bz], start_side] {
            if p != player_cell
                && p != head_cell
                && !is_protected_build_cell(state, p)
                && !state.solid_blocks.contains(&p)
                && !state.placed_blocks.contains(&p)
                && block_matches(host, ARENA_LEVEL, p, "minecraft:air")
            {
                set_block(host, ARENA_LEVEL, p, team.wool_block());
                state.placed_blocks.insert(p);
                left_launch = true;
            }
        }
        state.building_world = false;
    }
    state.bridge_eggs.push(BridgeEgg {
        team,
        pos,
        vel,
        age: 0,
        max_age: 28,
        left_launch,
        launcher_cell: player_cell,
    });
    if let Some(level) = find_level(host, ARENA_LEVEL) {
        let _ = level.play_sound(host, "minecraft:entity.egg.throw", pos, SoundSource::Players, 0.9, 1.0);
    }
    true
}

pub fn fire_bridge_egg(host: &mut dyn ServerHost, state: &mut ModState, uuid: u128) {
    if state.phase != GamePhase::Running || state.zones.get(&uuid) != Some(&PlayerZone::Bedwars) {
        return;
    }
    let last = state.egg_cooldown.get(&uuid).copied().unwrap_or(0);
    if state.tick.saturating_sub(last) < 10 {
        return;
    }
    let Some(bp) = state.players.get(&uuid).cloned() else {
        return;
    };
    if bp.eliminated || bp.respawn_ticks > 0 {
        return;
    }
    let Some(player) = host.player(uuid) else {
        return;
    };
    let Some(feet) = player.entity().position(host) else {
        return;
    };
    let Some(dir) = player.entity().view_vector(host) else {
        return;
    };
    let egg_slot = player.inventory_slots(host).and_then(|slots| {
        slots.into_iter().find(|(_, st)| {
            st.item().id(host) == "minecraft:egg"
                && keys::has_custom_tag(host, st, keys::TAG_BRIDGE_EGG)
        })
    });
    let Some((slot, mut stack)) = egg_slot else {
        return;
    };
    if !spawn_bridge_egg_at(host, state, bp.team, feet, dir) {
        let _ = player.action_bar(host, keys::colored("当前位置无法发射搭桥蛋！", "red"));
        return;
    }
    let c = stack.count();
    if c <= 1 {
        let _ = player.set_inventory_slot(host, slot, None);
    } else {
        let _ = stack.set_count(c - 1);
        let _ = player.set_inventory_slot(host, slot, Some(stack));
    }
    state.egg_cooldown.insert(uuid, state.tick);
    let _ = player.action_bar(host, keys::bold("搭桥蛋发射！", "aqua"));
}

pub fn tick_bridge_eggs(host: &mut dyn ServerHost, state: &mut ModState) {
    if state.bridge_eggs.is_empty() {
        return;
    }
    let mut eggs = std::mem::take(&mut state.bridge_eggs);
    let mut keep = Vec::new();
    let mut placed_sound: Option<[f64; 3]> = None;

    let min_x = state.map_config.build_bounds.min[0] - 8;
    let max_x = state.map_config.build_bounds.max[0] + 8;
    let min_z = state.map_config.build_bounds.min[2] - 8;
    let max_z = state.map_config.build_bounds.max[2] + 8;
    let min_y = state.map_config.void_y as i32 + 1;
    let max_y = state.map_config.build_bounds.max[1].max(state.map_config.waiting_box.pos[1] - 2);
    for mut egg in eggs.drain(..) {
        egg.age += 1;
        if egg.age > egg.max_age || !egg.vel.iter().all(|v| v.is_finite()) {
            continue;
        }
        let start = egg.pos;
        let end = [
            start[0] + egg.vel[0],
            start[1] + egg.vel[1],
            start[2] + egg.vel[2],
        ];
        egg.vel[1] -= 0.008;

        let dx = end[0] - start[0];
        let dy = end[1] - start[1];
        let dz = end[2] - start[2];
        let seg_len = (dx * dx + dy * dy + dz * dz).sqrt();
        let steps = ((seg_len / 0.25).ceil() as usize).max(1);
        let mut hit_solid = false;
        let mut last_cell: Option<[i32; 3]> = None;
        let launcher_head = [egg.launcher_cell[0], egg.launcher_cell[1] + 1, egg.launcher_cell[2]];

        for s in 1..=steps {
            let t = s as f64 / steps as f64;
            let px = start[0] + dx * t;
            let py = start[1] + dy * t;
            let pz = start[2] + dz * t;
            let bx = px.floor() as i32;
            let by = py.floor() as i32;
            let bz = pz.floor() as i32;
            if by < min_y || by > max_y || bx < min_x || bx > max_x || bz < min_z || bz > max_z {
                hit_solid = true;
                break;
            }
            let center = [bx, by, bz];
            if last_cell == Some(center) {
                continue;
            }
            // Only ignore the launcher's exact launch voxel (no longer phasing through solid walls for 3 ticks!).
            if center == egg.launcher_cell || center == launcher_head {
                last_cell = Some(center);
                continue;
            }
            if state.solid_blocks.contains(&center) && !state.placed_blocks.contains(&center) {
                hit_solid = true;
                break;
            }
            egg.left_launch = true;

            let side = if egg.vel[0].abs() >= egg.vel[2].abs() {
                [bx, by, bz + 1]
            } else {
                [bx + 1, by, bz]
            };
            let corner = last_cell.and_then(|prev| {
                if prev[0] != bx && prev[2] != bz {
                    Some([prev[0], prev[1].min(by), bz])
                } else {
                    None
                }
            });
            let vlink = last_cell.and_then(|prev| {
                if (prev[1] - by).abs() >= 1 {
                    Some([bx, prev[1], bz])
                } else {
                    None
                }
            });

            state.building_world = true;
            for p in [Some(center), Some(side), corner, vlink].into_iter().flatten() {
                if p != egg.launcher_cell
                    && p != launcher_head
                    && !is_protected_build_cell(state, p)
                    && !state.solid_blocks.contains(&p)
                    && !state.placed_blocks.contains(&p)
                    && block_matches(host, ARENA_LEVEL, p, "minecraft:air")
                {
                    set_block(host, ARENA_LEVEL, p, egg.team.wool_block());
                    state.placed_blocks.insert(p);
                    placed_sound = Some([bx as f64 + 0.5, by as f64 + 0.5, bz as f64 + 0.5]);
                }
            }
            state.building_world = false;
            last_cell = Some(center);
        }

        egg.pos = end;
        if !hit_solid {
            keep.push(egg);
        }
    }

    if let Some(sp) = placed_sound {
        if let Some(level) = find_level(host, ARENA_LEVEL) {
            let _ = level.play_sound(host, "minecraft:block.wool.place", sp, SoundSource::Blocks, 0.5, 1.2);
        }
    }
    state.bridge_eggs = keep;
}

/// Shared Rescue Platform deployer used by BOTH players and AI bots!
/// Returns `(blocks_placed, platform_y)`.
pub fn spawn_rescue_platform_at(
    host: &mut dyn ServerHost,
    state: &mut ModState,
    team: TeamColor,
    pos: [f64; 3],
) -> (usize, i32) {
    let cx = pos[0].floor() as i32;
    let min_ry = state.map_config.void_y as i32 + 1;
    let max_ry = state
        .map_config
        .build_bounds
        .max[1]
        .max(state.map_config.waiting_box.pos[1] - 2)
        .max(min_ry);
    let cy = ((pos[1] - 1.0).floor() as i32).clamp(min_ry, max_ry);
    let cz = pos[2].floor() as i32;
    let expire = state.tick + 160; // 8 seconds
    let glass: &'static str = team.glass_block();
    let mut placed = 0usize;

    state.building_world = true;
    for dz in -2i32..=2 {
        for dx in -2i32..=2 {
            if dx.abs() == 2 && dz.abs() == 2 {
                continue;
            }
            let p = [cx + dx, cy, cz + dz];
            if is_protected_build_cell(state, p) {
                continue;
            }
            let blk: &'static str = if dx == 0 && dz == 0 {
                "minecraft:slime_block"
            } else {
                glass
            };
            if block_matches(host, ARENA_LEVEL, p, "minecraft:air") {
                set_block(host, ARENA_LEVEL, p, blk);
                state.placed_blocks.insert(p);
                // Deduplicate existing entry at `p` so re-deploying refreshes expiry cleanly.
                if let Some(existing) = state.rescue_blocks.iter_mut().find(|(ep, _, _)| *ep == p) {
                    existing.1 = blk;
                    existing.2 = expire;
                } else {
                    state.rescue_blocks.push((p, blk, expire));
                }
                placed += 1;
            } else if let Some(existing) = state.rescue_blocks.iter_mut().find(|(ep, eb, _)| *ep == p && *eb == blk) {
                existing.2 = expire;
                placed += 1;
            }
        }
    }
    state.building_world = false;
    if placed > 0 {
        if let Some(level) = find_level(host, ARENA_LEVEL) {
            let _ = level.play_sound(
                host,
                "minecraft:block.slime_block.place",
                [cx as f64 + 0.5, cy as f64 + 0.5, cz as f64 + 0.5],
                SoundSource::Players,
                0.9,
                1.0,
            );
        }
    }
    (placed, cy)
}

pub fn use_rescue_platform(host: &mut dyn ServerHost, state: &mut ModState, uuid: u128) {
    if state.phase != GamePhase::Running || state.zones.get(&uuid) != Some(&PlayerZone::Bedwars) {
        return;
    }
    if let Some(&last) = state.rescue_cooldown.get(&uuid) {
        let elapsed = state.tick.saturating_sub(last);
        if elapsed < RESCUE_COOLDOWN_TICKS {
            let rem_s = (RESCUE_COOLDOWN_TICKS - elapsed + 19) / 20;
            if let Some(p) = host.player(uuid) {
                let _ = p.action_bar(host, keys::colored(format!("自救平台冷却中，还需 {rem_s} 秒！"), "red"));
            }
            return;
        }
    }
    let Some(bp) = state.players.get(&uuid).cloned() else {
        return;
    };
    if bp.eliminated || bp.respawn_ticks > 0 {
        return;
    }
    let Some(player) = host.player(uuid) else {
        return;
    };
    let Some(pos) = player.entity().position(host) else {
        return;
    };
    let rod_slot = player.inventory_slots(host).and_then(|slots| {
        slots.into_iter().find(|(_, st)| {
            st.item().id(host) == "minecraft:blaze_rod"
                && keys::has_custom_tag(host, st, keys::TAG_RESCUE_PLATFORM)
        })
    });
    let Some((slot, mut stack)) = rod_slot else {
        return;
    };
    let vel_y = player.entity().velocity(host).map(|v| v[1]).unwrap_or(0.0);
    let (placed, cy) = spawn_rescue_platform_at(host, state, bp.team, pos);
    if placed == 0 {
        let _ = player.action_bar(host, keys::colored("此处没有空间展开自救平台！", "red"));
        return;
    }

    let c = stack.count();
    if c <= 1 {
        let _ = player.set_inventory_slot(host, slot, None);
    } else {
        let _ = stack.set_count(c - 1);
        let _ = player.set_inventory_slot(host, slot, Some(stack));
    }
    state.rescue_cooldown.insert(uuid, state.tick);

    // If deployed near void_y clamping `cy` above player feet, lift player cleanly onto the slime block!
    let falling = vel_y < -0.15 || pos[1] < cy as f64 + 0.6;
    if pos[1] < cy as f64 + 0.6 {
        let _ = player.entity().teleport_to_level(
            host,
            ARENA_LEVEL,
            [pos[0], cy as f64 + 1.1, pos[2]],
            None,
        );
    }
    let _ = player.entity().reset_fall_distance(host);
    let _ = player.set_velocity(host, [0.0, 0.08, 0.0]);
    if falling {
        if let Some(lv) = host.living(player.entity()) {
            if let Some(eff) = keys::make_effect("minecraft:resistance", 20, 1, false) {
                let _ = lv.add_effect(host, &eff);
            }
        }
    }
    let _ = player.action_bar(host, keys::bold("自救平台已展开！（8 秒后消失）", "gold"));
}

/// Only clears expired rescue blocks whose voxel STILL matches the expected rescue block
/// (stained glass or `slime_block`), never wiping newly placed wool after mining!
pub fn tick_rescue_blocks(host: &mut dyn ServerHost, state: &mut ModState) {
    if state.rescue_blocks.is_empty() {
        return;
    }
    let now = state.tick;
    let mut keep = Vec::new();
    let mut expired = Vec::new();
    for (pos, expected_blk, exp) in state.rescue_blocks.drain(..) {
        if now >= exp {
            expired.push((pos, expected_blk));
        } else {
            keep.push((pos, expected_blk, exp));
        }
    }
    if !expired.is_empty() {
        let level = find_level(host, ARENA_LEVEL);
        state.building_world = true;
        for (pos, expected_blk) in expired {
            let expected_key = keys::block_key(expected_blk);
            let still_same = level
                .and_then(|lvl| lvl.block(host, pos))
                .is_some_and(|bk| Some(bk) == expected_key);
            if still_same {
                state.placed_blocks.remove(&pos);
                set_block(host, ARENA_LEVEL, pos, "minecraft:air");
            }
        }
        state.building_world = false;
    }
    state.rescue_blocks = keep;
}

pub fn start_return_scroll(host: &mut dyn ServerHost, state: &mut ModState, uuid: u128) {
    if state.phase != GamePhase::Running || state.zones.get(&uuid) != Some(&PlayerZone::Bedwars) {
        return;
    }
    if !state.players.get(&uuid).is_some_and(|bp| !bp.eliminated && bp.respawn_ticks == 0) {
        return;
    }
    let Some(player) = host.player(uuid) else {
        return;
    };
    if state.active_recalls.contains_key(&uuid) {
        let _ = player.action_bar(host, keys::colored("正在回城读条中，请勿移动！", "yellow"));
        return;
    }
    if let Some(&last) = state.return_scroll_cooldown.get(&uuid) {
        let elapsed = state.tick.saturating_sub(last);
        if elapsed < RETURN_SCROLL_COOLDOWN_TICKS {
            let rem_s = (RETURN_SCROLL_COOLDOWN_TICKS - elapsed + 19) / 20;
            let _ = player.action_bar(host, keys::colored(format!("回城卷轴冷却中，还需 {rem_s} 秒！"), "red"));
            return;
        }
    }
    let has_scroll = player.inventory_slots(host).is_some_and(|slots| {
        slots.into_iter().any(|(_, st)| {
            st.item().id(host) == "minecraft:paper"
                && keys::has_custom_tag(host, &st, keys::TAG_RETURN_SCROLL)
        })
    });
    if !has_scroll {
        return;
    }
    let Some(pos) = player.entity().position(host) else {
        return;
    };
    state
        .active_recalls
        .insert(uuid, (pos, RETURN_SCROLL_CHANNEL_TICKS, false));
    let _ = player.play_sound(host, "minecraft:block.note_block.harp", SoundSource::Players, 0.8, 1.0);
    let _ = player.action_bar(
        host,
        keys::bold("回城读条中... 5 秒（原地勿动，爆炸/炸飞/受伤会打断）", "aqua"),
    );
}

pub fn tick_active_recalls(host: &mut dyn ServerHost, state: &mut ModState) {
    if state.active_recalls.is_empty() {
        return;
    }
    let entries: Vec<(u128, [f64; 3], u32, bool)> = state
        .active_recalls
        .iter()
        .map(|(&u, &(anchor, rem, intr))| (u, anchor, rem, intr))
        .collect();
    for (uuid, anchor, rem, interrupted) in entries {
        let Some(player) = host.player(uuid) else {
            state.active_recalls.remove(&uuid);
            continue;
        };
        let Some(bp) = state.players.get(&uuid).cloned() else {
            state.active_recalls.remove(&uuid);
            continue;
        };
        if state.phase != GamePhase::Running
            || state.zones.get(&uuid) != Some(&PlayerZone::Bedwars)
            || bp.eliminated
            || bp.respawn_ticks > 0
            || player.dimension(host).map(|d| d.to_string()).as_deref() != Some(ARENA_LEVEL)
        {
            state.active_recalls.remove(&uuid);
            continue;
        }
        if interrupted {
            state.active_recalls.remove(&uuid);
            let _ = player.play_sound(host, "minecraft:block.note_block.bass", SoundSource::Players, 0.85, 0.65);
            let _ = player.action_bar(host, keys::bold("回城被爆炸/伤害打断！（卷轴未消耗）", "red"));
            continue;
        }
        let Some(pos) = player.entity().position(host) else {
            state.active_recalls.remove(&uuid);
            continue;
        };
        let dx = pos[0] - anchor[0];
        let dy = pos[1] - anchor[1];
        let dz = pos[2] - anchor[2];
        if dx * dx + dy * dy + dz * dz > 0.12 * 0.12 {
            state.active_recalls.remove(&uuid);
            let _ = player.play_sound(host, "minecraft:block.note_block.bass", SoundSource::Players, 0.85, 0.65);
            let _ = player.action_bar(host, keys::bold("回城已因移动/炸飞打断！（卷轴未消耗）", "red"));
            continue;
        }
        if rem == 0 {
            state.active_recalls.remove(&uuid);
            let scroll_slot = player.inventory_slots(host).and_then(|slots| {
                slots.into_iter().find(|(_, st)| {
                    st.item().id(host) == "minecraft:paper"
                        && keys::has_custom_tag(host, st, keys::TAG_RETURN_SCROLL)
                })
            });
            let Some((slot, mut stack)) = scroll_slot else {
                let _ = player.action_bar(host, keys::colored("背包中已无回城卷轴，回城取消。", "red"));
                continue;
            };
            let Some(tc) = state.map_config.team(bp.team) else {
                continue;
            };
            let c = stack.count();
            if c <= 1 {
                let _ = player.set_inventory_slot(host, slot, None);
            } else {
                let _ = stack.set_count(c - 1);
                let _ = player.set_inventory_slot(host, slot, Some(stack));
            }
            let (spawn, rot) = tc.spawn_pos();
            let _ = player.entity().teleport_to_level(host, ARENA_LEVEL, spawn, Some(rot));
            let _ = player.entity().reset_fall_distance(host);
            let _ = player.set_velocity(host, [0.0, 0.0, 0.0]);
            let _ = player.play_sound(host, "minecraft:entity.enderman.teleport", SoundSource::Players, 0.9, 1.0);
            state.return_scroll_cooldown.insert(uuid, state.tick);
            let _ = player.action_bar(host, keys::bold("已传送回基地！（冷却 60 秒）", "green"));
        } else {
            let next_rem = rem - 1;
            state.active_recalls.insert(uuid, (anchor, next_rem, false));
            if next_rem > 0 && next_rem % 20 == 0 {
                let secs = next_rem / 20;
                let pitch = 1.0 + (5u32.saturating_sub(secs)) as f32 * 0.08;
                let _ = player.play_sound(host, "minecraft:block.note_block.harp", SoundSource::Players, 0.5, pitch);
                let _ = player.action_bar(host, keys::bold(format!("回城读条中... {secs} 秒（请勿移动）"), "aqua"));
            }
        }
    }
}

pub fn spawn_lit_tnt(host: &mut dyn ServerHost, state: &mut ModState, pos: [i32; 3], attacker: Attacker) {
    state.placed_blocks.remove(&pos);
    state.building_world = true;
    set_block(host, ARENA_LEVEL, pos, "minecraft:air");
    state.building_world = false;
    let center = [pos[0] as f64 + 0.5, pos[1] as f64 + 0.2, pos[2] as f64 + 0.5];
    let owner_nbt = match attacker {
        Attacker::Player(uuid) => format!("owner:{},", keys::uuid_to_nbt_int_array(uuid)),
        Attacker::Bot(_) => String::new(),
    };
    let cmd = format!(
        "execute in {ARENA_LEVEL} run summon minecraft:tnt {:.2} {:.2} {:.2} {{{owner_nbt}fuse:45s}}",
        center[0], center[1], center[2]
    );
    let _ = host.commands().run_command(&cmd);
    state.active_tnt.push((center, attacker, state.tick));
    if let Some(level) = find_level(host, ARENA_LEVEL) {
        let _ = level.play_sound(
            host,
            "minecraft:entity.tnt.primed",
            [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5],
            SoundSource::Blocks,
            0.9,
            1.0,
        );
    }
}
