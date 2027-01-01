//! Horizon BedWars & Hub: pure server-side native mod (`horizon_bedwars` v0.3.0).
//!
//! Three isolated zones inside one Horizon server:
//! - `minecraft:overworld` / `the_nether` / `the_end`: persistent Survival (never reset!)
//! - `horizon_bedwars:lobby`: floating Hub island with mode selector menu, showcase skins & NPCs
//! - `horizon_bedwars:arena`: multi-map void BedWars arena with instant in-place reset & AI economy

mod ai;
mod arena;
mod builtin_hub;
mod builtin_maps;
mod game;
mod hub;
mod keys;
mod model;
mod shop;
mod storage;

use model::{
    ARENA_LEVEL, Attacker, DeferredHostAction, FIXED_DAY_TICKS, GamePhase, GenScaleConfig,
    LOBBY_LEVEL, MenuKind, ModState, NpcKind, PendingAction, PlayerZone, ShopTab, TeamColor,
};
use mod_api::{
    AttackEntityEvent, BreakBlockEvent, Command, CommandArgumentValue, CommandSource, EntityRef,
    EntityInteractEvent, EntityJoinLevelEvent, EntityPlaceEvent, ExplosionDetonateEvent, Flow,
    Hand, HostSide, Hooks, InteractionResult, ItemTossEvent, LevelTickPostEvent, LivingDeathEvent,
    LivingIncomingDamageEvent, MenuClickedEvent, MenuClosedEvent, PlayerLoggedInEvent,
    PlayerLoggedOutEvent, PlayerLoginProfileEvent, PlayerRespawnPositionEvent,
    PlayerRespawnedEvent, RegisterCommandsEvent, Registrar, RegistrationContext,
    RightClickBlockEvent, RightClickItemEvent, RunModCommandEvent, RuntimeGenerator, RuntimeLevel,
    RuntimeLevelError, ServerAboutToStartEvent, ServerHost, ServerTickEvent, ServerTickPhase,
    SoundSource,
};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

static STATE: OnceLock<Mutex<ModState>> = OnceLock::new();
static PROFILE_CACHE: OnceLock<Mutex<HashMap<u128, (String, Option<String>)>>> = OnceLock::new();
static ARENA_JOIN_BUFFER: OnceLock<Mutex<Vec<(u32, String)>>> = OnceLock::new();

fn lock_state() -> std::sync::MutexGuard<'static, ModState> {
    STATE
        .get_or_init(|| Mutex::new(ModState::default()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn try_lock_state() -> Option<std::sync::MutexGuard<'static, ModState>> {
    STATE.get()?.try_lock().ok()
}

fn lock_profile_cache() -> std::sync::MutexGuard<'static, HashMap<u128, (String, Option<String>)>> {
    PROFILE_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn lock_arena_join_buffer() -> std::sync::MutexGuard<'static, Vec<(u32, String)>> {
    ARENA_JOIN_BUFFER
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Clears captured `entity_join_level` IDs before a synchronous `summon` in `ARENA_LEVEL`.
/// Uses its own mutex (never `STATE`) so synchronous callbacks cannot deadlock.
pub(crate) fn clear_arena_join_buffer() {
    lock_arena_join_buffer().clear();
}

/// Returns and removes the most recent entity ID matching `expected_kind` captured during `summon`.
pub(crate) fn take_last_arena_join_id(expected_kind: &str) -> Option<u32> {
    let mut buf = lock_arena_join_buffer();
    let idx = buf.iter().rposition(|(_, k)| k == expected_kind)?;
    Some(buf.remove(idx).0)
}

#[derive(Default)]
pub struct BedwarsMod;

fn ensure_runtime_levels(host: &mut dyn ServerHost, state: &mut ModState) {
    if !state.lobby_open {
        let lvl = RuntimeLevel::new("minecraft:overworld", RuntimeGenerator::Void, 0);
        match host.runtime_levels().open(LOBBY_LEVEL, lvl) {
            Ok(_) | Err(RuntimeLevelError::AlreadyOpen) => {
                state.lobby_open = true;
                let _ = host.messages().console_log(
                    "horizon_bedwars",
                    mod_api::ConsoleLevel::Info,
                    &format!("opened runtime level '{LOBBY_LEVEL}'"),
                );
            }
            Err(RuntimeLevelError::Unavailable) => return,
            Err(e) => {
                let _ = host.messages().console_log(
                    "horizon_bedwars",
                    mod_api::ConsoleLevel::Error,
                    &format!("failed to open lobby level: {e:?}"),
                );
                state.lobby_open = true;
            }
        }
    }
    if state.lobby_open && !state.lobby_built {
        hub::build_lobby(host, state);
    }

    if !state.arena_open {
        let lvl = RuntimeLevel::new("minecraft:overworld", RuntimeGenerator::Void, 0);
        match host.runtime_levels().open(ARENA_LEVEL, lvl) {
            Ok(_) | Err(RuntimeLevelError::AlreadyOpen) => {
                state.arena_open = true;
                let _ = host.messages().console_log(
                    "horizon_bedwars",
                    mod_api::ConsoleLevel::Info,
                    &format!("opened runtime level '{ARENA_LEVEL}'"),
                );
            }
            Err(RuntimeLevelError::Unavailable) => return,
            Err(e) => {
                let _ = host.messages().console_log(
                    "horizon_bedwars",
                    mod_api::ConsoleLevel::Error,
                    &format!("failed to open arena level: {e:?}"),
                );
                state.arena_open = true;
            }
        }
    }
    if state.arena_open && !state.arena_built {
        arena::build_full_arena(host, state);
    }
}

fn is_player_alive_in_match(state: &ModState, uuid: u128) -> bool {
    state.zones.get(&uuid) == Some(&PlayerZone::Bedwars)
        && state.phase == GamePhase::Running
        && state
            .players
            .get(&uuid)
            .is_some_and(|bp| !bp.eliminated && bp.respawn_ticks == 0)
}

fn process_pending_actions(host: &mut dyn ServerHost, state: &mut ModState) {
    let actions = std::mem::take(&mut state.pending_actions);
    for action in actions {
        match action {
            PendingAction::OpenMenu(uuid, kind) => shop::open_menu(host, state, uuid, kind),
            PendingAction::GoToHub(uuid) => {
                if let Some(p) = host.player(uuid) {
                    hub::send_to_lobby(host, state, p);
                }
            }
            PendingAction::GoToSurvival(uuid) => {
                if let Some(p) = host.player(uuid) {
                    hub::send_to_survival(host, state, p);
                }
            }
            PendingAction::StartMatch(uuid) => {
                if state.zones.get(&uuid) == Some(&PlayerZone::Bedwars) && state.phase == GamePhase::Waiting {
                    game::try_start_match(host, state, Some(uuid));
                }
            }
            PendingAction::UseFireball(uuid) => {
                if is_player_alive_in_match(state, uuid) {
                    game::fire_fireball(host, state, uuid);
                }
            }
            PendingAction::UseBridgeEgg(uuid) => {
                if is_player_alive_in_match(state, uuid) {
                    game::fire_bridge_egg(host, state, uuid);
                }
            }
            PendingAction::UseRescuePlatform(uuid) => {
                if is_player_alive_in_match(state, uuid) {
                    game::use_rescue_platform(host, state, uuid);
                }
            }
            PendingAction::UseReturnScroll(uuid) => {
                if is_player_alive_in_match(state, uuid) {
                    game::start_return_scroll(host, state, uuid);
                }
            }
            PendingAction::SpawnTnt(pos, attacker) => {
                if state.phase == GamePhase::Running {
                    game::spawn_lit_tnt(host, state, pos, attacker);
                }
            }
        }
    }
}

/// Runs deferred combat/damage/command actions **OUTSIDE** the `STATE` mutex
/// so `living_incoming_damage` and `living_death` acquire `try_lock_state()` reliably!
fn execute_deferred_host_actions(host: &mut dyn ServerHost, actions: Vec<DeferredHostAction>) {
    for act in actions {
        match act {
            DeferredHostAction::HurtPlayer {
                victim,
                attacker_tag,
                attacker_entity_id,
                attacker_pos,
                dmg,
                is_crit,
                kb_strength,
                kb_y,
            } => {
                // Brief lock to record AI attacker attribution & preserve human assist before hurt().
                let proceed = {
                    let mut state = lock_state();
                    if state.phase != GamePhase::Running || !is_player_alive_in_match(&state, victim) {
                        false
                    } else if let Some(att_idx) = state
                        .bots
                        .iter()
                        .position(|b| b.tag == attacker_tag && !b.eliminated && b.respawn_ticks == 0)
                    {
                        let att_team = state.bots[att_idx].team;
                        let vic_team = state.players.get(&victim).map(|p| p.team);
                        if vic_team == Some(att_team) {
                            false
                        } else {
                            let tick = state.tick;
                            if let Some((Attacker::Player(prev_u), pt)) = state.last_attacker.get(&victim).copied() {
                                state.last_human_assist.insert(victim, (prev_u, pt));
                            }
                            state.last_attacker.insert(victim, (Attacker::Bot(att_idx), tick));
                            true
                        }
                    } else {
                        false
                    }
                };
                if !proceed {
                    continue;
                }
                if let Some(p) = host.player(victim) {
                    let _ = p.entity().hurt(host, "minecraft:mob_attack", dmg, None, None);
                    if let Some(hpos) = p.entity().position(host) {
                        let kx = hpos[0] - attacker_pos[0];
                        let kz = hpos[2] - attacker_pos[2];
                        let kl = (kx * kx + kz * kz).sqrt().max(0.01);
                        let _ = p.set_velocity(host, [kx / kl * kb_strength, kb_y, kz / kl * kb_strength]);
                    }
                    let snd = if is_crit {
                        "minecraft:entity.player.attack.crit"
                    } else {
                        "minecraft:entity.player.hurt"
                    };
                    let _ = p.play_sound(host, snd, SoundSource::Players, 0.85, 1.0);
                }
                if let Some(lvl) = storage::find_level(host, ARENA_LEVEL) {
                    if let Some(ents) = lvl.all_entities(host) {
                        let matched = if let Some(aeid) = attacker_entity_id {
                            ents.into_iter().find(|e| e.id() == aeid)
                        } else {
                            ents.into_iter()
                                .find(|e| e.tags(host).is_some_and(|ts| ts.iter().any(|t| t == &attacker_tag)))
                        };
                        if let Some(e) = matched {
                            if let Some(lv) = host.living(e) {
                                let _ = lv.swing(host, Hand::Main, true);
                            }
                        }
                    }
                }
            }
            DeferredHostAction::DamageBot {
                attacker_tag,
                target_tag,
                target_entity_id,
                attacker_idx,
                target_idx,
                attacker_pos,
                target_pos,
                dmg,
                kb_strength,
                kb_y,
            } => {
                let (origin, radius, proceed, prev_att, prev_human) = {
                    let mut state = lock_state();
                    let ok = state.phase == GamePhase::Running
                        && state
                            .bots
                            .get(attacker_idx)
                            .is_some_and(|b| b.tag == attacker_tag && !b.eliminated)
                        && state
                            .bots
                            .get(target_idx)
                            .is_some_and(|b| b.tag == target_tag && !b.eliminated && b.respawn_ticks == 0)
                        && state.bots[attacker_idx].team != state.bots[target_idx].team;
                    let mut pa = None;
                    let mut ph = None;
                    if ok {
                        let tick = state.tick;
                        if let Some(tbot) = state.bots.get_mut(target_idx) {
                            pa = tbot.last_attacker;
                            ph = tbot.prev_human_attacker;
                            if let Some((Attacker::Player(prev_u), pt)) = pa {
                                tbot.prev_human_attacker = Some((prev_u, pt));
                            }
                            tbot.last_attacker = Some((Attacker::Bot(attacker_idx), tick));
                        }
                    }
                    (state.map_config.center_f64(), state.map_config.entity_radius(), ok, pa, ph)
                };
                if !proceed {
                    continue;
                }
                let dmg_cmd = format!(
                    "execute in {ARENA_LEVEL} positioned {:.1} {:.1} {:.1} run damage @e[tag={target_tag},limit=1,distance=..{radius}] {dmg:.1} minecraft:mob_attack by @e[tag={attacker_tag},limit=1,distance=..{radius}]",
                    origin[0], origin[1], origin[2]
                );
                if !host.commands().run_command(&dmg_cmd) {
                    // Roll back attribution if `/damage` failed and target is still alive!
                    let mut state = lock_state();
                    if let Some(tbot) = state.bots.get_mut(target_idx) {
                        if !tbot.eliminated && tbot.respawn_ticks == 0 && tbot.tag == target_tag {
                            tbot.last_attacker = prev_att;
                            tbot.prev_human_attacker = prev_human;
                        }
                    }
                    continue;
                }
                if let Some(lvl) = storage::find_level(host, ARENA_LEVEL) {
                    if let Some(ents) = lvl.all_entities(host) {
                        let matched = if let Some(teid) = target_entity_id {
                            ents.into_iter().find(|e| e.id() == teid)
                        } else {
                            ents.into_iter()
                                .find(|e| e.tags(host).is_some_and(|ts| ts.iter().any(|t| t == &target_tag)))
                        };
                        if let Some(ent) = matched {
                            let kx = target_pos[0] - attacker_pos[0];
                            let kz = target_pos[2] - attacker_pos[2];
                            let kl = (kx * kx + kz * kz).sqrt().max(0.01);
                            let _ = ent.set_velocity(host, [kx / kl * kb_strength, kb_y, kz / kl * kb_strength]);
                        }
                    }
                }
                let snd_cmd = format!(
                    "execute in {ARENA_LEVEL} positioned {:.2} {:.2} {:.2} run playsound minecraft:entity.player.hurt player @a ~ ~ ~ 0.7 1.0",
                    target_pos[0], target_pos[1], target_pos[2]
                );
                let _ = host.commands().run_command(&snd_cmd);
            }
            DeferredHostAction::RunCommand(cmd) => {
                let _ = host.commands().run_command(&cmd);
            }
        }
    }
}

fn is_protected_container_block(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:chest"
            | "minecraft:trapped_chest"
            | "minecraft:barrel"
            | "minecraft:hopper"
            | "minecraft:furnace"
            | "minecraft:blast_furnace"
            | "minecraft:smoker"
            | "minecraft:dispenser"
            | "minecraft:dropper"
    ) || block_id.ends_with("_shulker_box")
}

fn is_lobby_interactive_block(block_id: &str) -> bool {
    is_protected_container_block(block_id)
        || block_id.ends_with("_bed")
        || block_id.ends_with("_door")
        || block_id.ends_with("_trapdoor")
        || block_id.ends_with("_fence_gate")
        || block_id.ends_with("_button")
        || block_id == "minecraft:lever"
        || block_id == "minecraft:crafting_table"
        || block_id == "minecraft:anvil"
        || block_id == "minecraft:chipped_anvil"
        || block_id == "minecraft:damaged_anvil"
}

/// Disambiguates fireball vs TNT blasts using live `active_fireballs`, `recent_fireball_blasts` (8 ticks),
/// and `active_tnt` so a TNT exploding near a recent fireball is NOT mistakenly nerfed!
fn is_fireball_blast_near(state: &ModState, center: [f64; 3]) -> bool {
    let now = state.tick;
    let dist_sq = |p: &[f64; 3]| -> f64 {
        let dx = p[0] - center[0];
        let dy = p[1] - center[1];
        let dz = p[2] - center[2];
        dx * dx + dy * dy + dz * dz
    };
    let mut best_fb_d2 = f64::INFINITY;
    for (_, pos, t) in state.active_fireballs.values() {
        if now.saturating_sub(*t) <= 40 {
            best_fb_d2 = best_fb_d2.min(dist_sq(pos));
        }
    }
    for (pos, t) in &state.recent_fireball_blasts {
        if now.saturating_sub(*t) <= 8 {
            best_fb_d2 = best_fb_d2.min(dist_sq(pos));
        }
    }
    if best_fb_d2 > 7.0 * 7.0 {
        return false;
    }
    let mut best_tnt_d2 = f64::INFINITY;
    for (pos, _, t) in &state.active_tnt {
        if now.saturating_sub(*t) <= 160 {
            best_tnt_d2 = best_tnt_d2.min(dist_sq(pos));
        }
    }
    best_fb_d2 <= best_tnt_d2
}

fn resolve_attacker_team(state: &ModState, att: Attacker) -> Option<TeamColor> {
    match att {
        Attacker::Player(u) => state.players.get(&u).map(|p| p.team),
        Attacker::Bot(i) => state.bots.get(i).map(|b| b.team),
    }
}

fn is_explosive_damage(damage_type: &str) -> bool {
    matches!(
        damage_type,
        "minecraft:explosion"
            | "minecraft:player_explosion"
            | "minecraft:fireball"
            | "minecraft:unattributed_fireball"
    )
}

#[mod_api::horizon_mod]
impl Hooks for BedwarsMod {
    fn register(&self, registrar: &mut dyn Registrar, _ctx: &RegistrationContext) {
        keys::register_all(registrar);
    }

    fn player_login_profile(&self, event: &mut PlayerLoginProfileEvent<'_>) {
        // Runs on connection thread (no `host`); cache signed `textures` property safely in `PROFILE_CACHE`.
        let tex = event.properties.iter().find(|p| p.name == "textures").map(|p| {
            (p.value.clone(), p.signature.clone())
        });
        if let Some(pair) = tex {
            lock_profile_cache().insert(event.player, pair);
        }
    }

    fn entity_join_level(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if event.dimension == ARENA_LEVEL
            && matches!(event.kind, "minecraft:mannequin" | "minecraft:fireball" | "minecraft:arrow")
        {
            let mut buf = lock_arena_join_buffer();
            if buf.len() >= 64 {
                buf.drain(0..32);
            }
            buf.push((event.entity, event.kind.to_string()));
        }
        Flow::Continue
    }

    fn level_tick_post(&self, host: HostSide<'_>, event: &mut LevelTickPostEvent) {
        let HostSide::Server(sh) = host else {
            return;
        };
        let dim_id = event.level.dimension_id();
        if dim_id != ARENA_LEVEL && dim_id != LOBBY_LEVEL {
            return;
        }
        let deferred = {
            let mut state = lock_state();
            if dim_id == LOBBY_LEVEL {
                if state.lobby_built {
                    if state.showcase_refresh_needed {
                        hub::refresh_showcase(sh, &mut state);
                    }
                    if state.lobby_npcs.len() < state.hub_config.npcs.len() {
                        arena::refresh_npc_ids(sh, LOBBY_LEVEL, &mut state.lobby_npcs);
                    }
                    if state.npc_snap_pending_lobby {
                        state.npc_snap_pending_lobby = false;
                        hub::snap_drifted_lobby_npcs(sh, &mut state);
                    }
                }
                Vec::new()
            } else {
                // ARENA_LEVEL: `self.dim == horizon_bedwars:arena`, so `all_entities` / `item_entities` /
                // `set_velocity` / `reset_fall_distance` / `discard` all work natively here!
                if state.arena_built {
                    game::resolve_pending_projectiles(sh, &mut state);
                    let expected_arena_npcs = state.map_config.enabled_teams().len() * 2;
                    if state.arena_npcs.len() < expected_arena_npcs {
                        arena::refresh_npc_ids(sh, ARENA_LEVEL, &mut state.arena_npcs);
                    }
                    if state.npc_snap_pending_arena {
                        state.npc_snap_pending_arena = false;
                        hub::snap_drifted_arena_npcs(sh, &mut state);
                    }
                    if state.phase == GamePhase::Running {
                        game::tick_arena_generators(sh, &mut state);
                        if state.bot_tick_pending {
                            state.bot_tick_pending = false;
                            ai::tick_bots(sh, &mut state);
                        }
                        if state.bot_heal_pending && state.phase == GamePhase::Running {
                            state.bot_heal_pending = false;
                            ai::apply_team_heal_pool_to_bots(sh, &state);
                        }
                    } else {
                        state.bot_tick_pending = false;
                        state.bot_heal_pending = false;
                    }
                }
                std::mem::take(&mut state.deferred_host_actions)
            }
        };
        if !deferred.is_empty() {
            execute_deferred_host_actions(sh, deferred);
        }
    }

    fn server_about_to_start(&self, _host: &mut dyn ServerHost, _event: &mut ServerAboutToStartEvent) {
        lock_state().reset_for_server_start();
        lock_profile_cache().clear();
        lock_arena_join_buffer().clear();
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let deferred = {
            let mut state = lock_state();
            state.tick += 1;
            ensure_runtime_levels(host, &mut state);

            // Keep entity_id -> uuid map fresh for damage hooks.
            state.entity_id_to_uuid.clear();
            for p in host.players().server_players() {
                state.entity_id_to_uuid.insert(p.entity().id(), p.uuid());
            }

            process_pending_actions(host, &mut state);

            // Lobby void rescue (showcase/NPC entity scans run inside `level_tick_post` for `LOBBY_LEVEL`!).
            if state.lobby_built {
                let lobby_void_y = state.hub_config.void_y;
                let (lobby_spawn, lobby_rot) = state.hub_config.spawn_pos();
                let lobby_players: Vec<u128> = state
                    .zones
                    .iter()
                    .filter_map(|(&u, &z)| (z == PlayerZone::Lobby).then_some(u))
                    .collect();
                for u in lobby_players {
                    if let Some(p) = host.player(u) {
                        if p.dimension(host).map(|d| d.to_string()).as_deref() == Some(LOBBY_LEVEL) {
                            if let Some(pos) = p.entity().position(host) {
                                if pos[1] < lobby_void_y {
                                    let _ = p.entity().teleport_to_level(host, LOBBY_LEVEL, lobby_spawn, Some(lobby_rot));
                                }
                            }
                        }
                    }
                }
            }

            // Arena tick runs independently from Lobby build state (rebuilding Lobby never freezes BedWars!).
            if state.arena_built {
                game::tick_bedwars(host, &mut state);
                let has_placed = !state.placed_blocks.is_empty() || !state.placed_water_blocks.is_empty();
                if state.tick % 60 == 0 && (has_placed || state.last_saved_placed_nonzero) {
                    arena::save_placed_blocks(host, &state);
                    state.last_saved_placed_nonzero = has_placed;
                }
            }

            // Schedule NPC drift recovery every 5s (executed inside `level_tick_post` per dimension!).
            state.npc_drift_timer += 1;
            if state.npc_drift_timer >= 100 {
                state.npc_drift_timer = 0;
                state.npc_snap_pending_lobby = true;
                state.npc_snap_pending_arena = true;
            }

            // Refresh sidebars, verify dim<->zone consistency, and keep Lobby/BedWars players at fixed noon (20 ticks).
            state.sidebar_timer += 1;
            if state.sidebar_timer >= 20 {
                state.sidebar_timer = 0;

                let zones: Vec<(u128, PlayerZone)> = state.zones.iter().map(|(&u, &z)| (u, z)).collect();
                for (u, z) in zones {
                    let Some(p) = host.player(u) else {
                        continue;
                    };
                    let dim = p.dimension(host).map(|d| d.to_string()).unwrap_or_default();
                    match z {
                        PlayerZone::Lobby => {
                            if state.lobby_built {
                                if dim != LOBBY_LEVEL {
                                    // Safety: do NOT overwrite hotbar or clock if an OP teleported a Lobby player into Survival!
                                    log::warn!("horizon_bedwars: lobby player {u:032x} drifted into dim '{dim}'");
                                } else {
                                    let _ = p.set_time(host, FIXED_DAY_TICKS, false);
                                    let has_compass = p.inventory_slots(host).is_some_and(|s| s.iter().any(|(_, st)| st.item().id(host) == "minecraft:compass"));
                                    let has_bed = p.inventory_slots(host).is_some_and(|s| s.iter().any(|(_, st)| st.item().id(host) == "minecraft:red_bed"));
                                    let has_grass = p.inventory_slots(host).is_some_and(|s| s.iter().any(|(_, st)| st.item().id(host) == "minecraft:grass_block"));
                                    if !has_compass || !has_bed || !has_grass {
                                        hub::give_lobby_items(host, p);
                                    }
                                    hub::send_lobby_sidebar(host, &state, p);
                                }
                            }
                        }
                        PlayerZone::Bedwars => {
                            if state.arena_built {
                                // Block Nether/End portal escapes out of BedWars Arena immediately!
                                if dim != ARENA_LEVEL {
                                    log::warn!("horizon_bedwars: arena player {u:032x} escaped to dim '{dim}'; pulling back!");
                                    let safe = if state.phase == GamePhase::Running {
                                        state
                                            .players
                                            .get(&u)
                                            .filter(|bp| !bp.eliminated)
                                            .and_then(|bp| state.map_config.team(bp.team))
                                            .map(|tc| tc.spawn_pos().0)
                                            .unwrap_or_else(|| state.map_config.spectator_pos())
                                    } else {
                                        state.map_config.wait_pos()
                                    };
                                    let _ = p.entity().teleport_to_level(host, ARENA_LEVEL, safe, Some([0.0, 0.0]));
                                }
                                let _ = p.set_time(host, FIXED_DAY_TICKS, false);
                                if state.phase == GamePhase::Waiting {
                                    let has_wool = p.inventory_slots(host).is_some_and(|s| s.iter().any(|(_, st)| st.item().id(host) == "minecraft:white_wool"));
                                    let has_star = p.inventory_slots(host).is_some_and(|s| s.iter().any(|(_, st)| st.item().id(host) == "minecraft:nether_star"));
                                    let has_compass = p.inventory_slots(host).is_some_and(|s| s.iter().any(|(_, st)| st.item().id(host) == "minecraft:compass"));
                                    if !has_wool || !has_star || !has_compass {
                                        game::give_waiting_items(host, p);
                                    }
                                }
                                game::send_bedwars_sidebar(host, &state, p);
                            }
                        }
                        PlayerZone::Survival => {}
                    }
                }
            }

            std::mem::take(&mut state.deferred_host_actions)
        };

        // Execute all combat damage & commands AFTER dropping `STATE` mutex!
        if !deferred.is_empty() {
            execute_deferred_host_actions(host, deferred);
        }
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        let cached_tex = lock_profile_cache().remove(&event.player);
        let mut state = lock_state();
        ensure_runtime_levels(host, &mut state);
        storage::load_player_record(host, &mut state, event.player, event.name, cached_tex);
        if let Some(player) = host.player(event.player) {
            state.entity_id_to_uuid.insert(player.entity().id(), event.player);
            let dim = player
                .dimension(host)
                .map(|d| d.to_string())
                .unwrap_or_default();
            // Always assign an explicit zone immediately (even before `lobby_built` completes!)
            if storage::is_survival_dimension(&dim) {
                state.zones.insert(event.player, PlayerZone::Survival);
            } else if dim == ARENA_LEVEL {
                state.zones.insert(event.player, PlayerZone::Bedwars);
            } else {
                state.zones.insert(event.player, PlayerZone::Lobby);
            }
            if state.corrupt_records.contains(&event.player) {
                log::warn!("horizon_bedwars: player {:032x} logged in with corrupt record (backed up once)", event.player);
                let _ = player.tell(
                    host,
                    keys::colored("警告：检测到你的本地存档损坏并已自动备份，请联系管理员检查！", "red"),
                );
            }
            if state.lobby_built {
                hub::send_to_lobby(host, &mut state, player);
            } else {
                let (sp, rot) = state.hub_config.spawn_pos();
                if storage::is_survival_dimension(&dim) {
                    let _ = player.tell(
                        host,
                        keys::bold("大厅正在初始化，你当前留在生存世界；完成后可输入 /hub 前往大厅。", "yellow"),
                    );
                } else {
                    if dim != LOBBY_LEVEL {
                        let _ = player.set_game_mode(host, mod_api::GameMode::Spectator);
                        let _ = player.entity().teleport_to_level(host, LOBBY_LEVEL, [sp[0], sp[1] + 2.0, sp[2]], Some(rot));
                        state.zones.insert(event.player, PlayerZone::Lobby);
                    }
                    let _ = player.tell(
                        host,
                        keys::bold("大厅正在初始化，请稍候 1-2 秒自动传送（或输入 /hub）！", "yellow"),
                    );
                }
            }
        }
    }

    fn player_logged_out(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        let uuid = event.player;
        lock_profile_cache().remove(&uuid);
        let mut state = lock_state();
        let was_bw = state.zones.get(&uuid) == Some(&PlayerZone::Bedwars) || state.players.contains_key(&uuid);
        game::detach_player_from_bedwars(&mut state, uuid);
        state.zones.remove(&uuid);
        storage::save_player_record(host, &state, uuid);
        if state.arena_built {
            let has_placed = !state.placed_blocks.is_empty() || !state.placed_water_blocks.is_empty();
            if has_placed || state.last_saved_placed_nonzero {
                arena::save_placed_blocks(host, &state);
                state.last_saved_placed_nonzero = has_placed;
            }
        }
        if was_bw {
            game::reconcile_match_after_player_left(host, &mut state);
        }
    }

    fn player_respawn_position(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut PlayerRespawnPositionEvent<'_>,
    ) {
        let state = lock_state();
        let uuid = event.player.uuid();
        match state.zones.get(&uuid).copied() {
            Some(PlayerZone::Lobby) => {
                if let Ok(key) = mod_api::LevelKey::parse(LOBBY_LEVEL) {
                    *event.level = mod_api::LevelDimension::of_level(key);
                    *event.position = state.hub_config.spawn_pos().0;
                }
            }
            Some(PlayerZone::Bedwars) => {
                if let Ok(key) = mod_api::LevelKey::parse(ARENA_LEVEL) {
                    *event.level = mod_api::LevelDimension::of_level(key);
                    *event.position = if let Some(bp) = state.players.get(&uuid) {
                        if state.phase == GamePhase::Running && !bp.eliminated {
                            state
                                .map_config
                                .team(bp.team)
                                .map(|tc| tc.spawn_pos().0)
                                .unwrap_or_else(|| state.map_config.spectator_pos())
                        } else if state.phase == GamePhase::Waiting || state.phase == GamePhase::Countdown {
                            state.map_config.wait_pos()
                        } else {
                            state.map_config.spectator_pos()
                        }
                    } else {
                        state.map_config.wait_pos()
                    };
                }
            }
            _ => {}
        }
    }

    fn player_respawned(&self, host: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        let mut state = lock_state();
        let uuid = event.player;
        let Some(p) = host.player(uuid) else {
            return;
        };
        match state.zones.get(&uuid).copied() {
            Some(PlayerZone::Lobby) => {
                let (sp, rot) = state.hub_config.spawn_pos();
                let _ = p.entity().teleport_to_level(host, LOBBY_LEVEL, sp, Some(rot));
                let _ = p.set_game_mode(host, mod_api::GameMode::Adventure);
                if let Some(lv) = host.living(p.entity()) {
                    let _ = lv.set_health(host, 20.0);
                }
                let _ = p.set_time(host, FIXED_DAY_TICKS, false);
                hub::give_lobby_items(host, p);
            }
            Some(PlayerZone::Bedwars) => {
                let _ = p.set_time(host, FIXED_DAY_TICKS, false);
                if let Some(bp) = state.players.get(&uuid).cloned() {
                    if state.phase == GamePhase::Running && !bp.eliminated && bp.respawn_ticks == 0 {
                        if let Some(tc) = state.map_config.team(bp.team) {
                            let (pos, rot) = tc.spawn_pos();
                            let _ = p.entity().teleport_to_level(host, ARENA_LEVEL, pos, Some(rot));
                            let _ = p.set_game_mode(host, mod_api::GameMode::Survival);
                            game::give_spawn_kit(host, &mut state, p, &bp);
                        }
                    } else if state.phase == GamePhase::Waiting || state.phase == GamePhase::Countdown {
                        let _ = p.entity().teleport_to_level(host, ARENA_LEVEL, state.map_config.wait_pos(), Some([0.0, 0.0]));
                        let _ = p.set_game_mode(host, mod_api::GameMode::Adventure);
                        game::give_waiting_items(host, p);
                    } else {
                        let _ = p.entity().teleport_to_level(host, ARENA_LEVEL, state.map_config.spectator_pos(), Some([0.0, 20.0]));
                        let _ = p.set_game_mode(host, mod_api::GameMode::Spectator);
                    }
                }
            }
            _ => {}
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in [
            "hub",
            "hub help",
            "hub maps",
            "hub switch <id:word>",
            "hub rebuild",
            "hub showcase",
            "lobby",
            "lobby help",
            "survival",
            "bedwars",
            "bw",
            "bw help",
            "bw join <team:word>",
            "bw start",
            "bw forcestart",
            "bw restart",
            "bw end",
            "bw forceend",
            "bw forceend <winner:word>",
            "bw reset",
            "bw shop",
            "bw upgrade",
            "bw leave",
            "bw status",
            "bw teamsize <count:integer>",
            "bw bots <count:integer>",
            "bw ai <mode:word>",
            "bw fillteam <mode:word>",
            "bw aiteammates <mode:word>",
            "bw maps",
            "bw map <id:word>",
            "bw rebuildmap",
            "bw rebuildmap <id:word>",
            "bw voidy <y:integer>",
            "bw genrate",
            "bw genrate <start_min:integer> <step_min:integer> <max_min:integer>",
            "bw tpall <target:word>",
            "bw killbots",
            "bw breakbed <team:word>",
        ] {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let first = event.command.literals.first().map(String::as_str).unwrap_or("");
        let sub = event.command.literals.get(1).map(String::as_str).unwrap_or("");

        let CommandSource::Player { player, .. } = &event.source else {
            if first == "hub" || first == "lobby" {
                let mut state = lock_state();
                match sub {
                    "rebuild" => {
                        hub::rebuild_lobby(host, &mut state);
                        let _ = host.commands().feedback(keys::colored("re-importing lobby hub...", "yellow"));
                        return Flow::Cancel;
                    }
                    "showcase" => {
                        hub::refresh_showcase(host, &mut state);
                        let _ = host.commands().feedback(keys::colored("hub showcase refreshed", "green"));
                        return Flow::Cancel;
                    }
                    "maps" => {
                        let avail = hub::list_available_hubs(host).join(", ");
                        let _ = host.commands().feedback(keys::colored(
                            format!("active_hub={} available={avail}", state.active_hub_id),
                            "aqua",
                        ));
                        return Flow::Cancel;
                    }
                    "switch" => {
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        if let Some(id) = arg {
                            match hub::switch_hub(host, &mut state, id) {
                                Ok(msg) => { let _ = host.commands().feedback(keys::colored(msg, "green")); }
                                Err(err) => { let _ = host.commands().feedback(keys::colored(err, "red")); }
                            }
                        }
                        return Flow::Cancel;
                    }
                    _ => {}
                }
            }
            if first == "bw" {
                let mut state = lock_state();
                match sub {
                    "status" => {
                        let _ = host.commands().feedback(keys::colored(
                            format!(
                                "hub={} lobby_built={} arena_built={} map={} void_y={} team_size={} ai={} fill_team={} gen_mult={:.2}x sv={} lb={} bw={} phase={:?} placed={} water={}",
                                state.active_hub_id,
                                state.lobby_built,
                                state.arena_built,
                                state.active_map_id,
                                state.map_config.void_y,
                                state.effective_team_size(),
                                state.ai_enabled,
                                state.fill_player_team,
                                state.gen_base_multiplier(),
                                state.count_in_zone(PlayerZone::Survival),
                                state.count_in_zone(PlayerZone::Lobby),
                                state.count_in_zone(PlayerZone::Bedwars),
                                state.phase,
                                state.placed_blocks.len(),
                                state.placed_water_blocks.len(),
                            ),
                            "aqua",
                        ));
                        return Flow::Cancel;
                    }
                    "reset" => {
                        game::reset_to_waiting(host, &mut state);
                        let _ = host.commands().feedback(keys::colored("arena reset done", "green"));
                        return Flow::Cancel;
                    }
                    "restart" => {
                        game::restart_match(host, &mut state);
                        let _ = host.commands().feedback(keys::colored("match restarted", "green"));
                        return Flow::Cancel;
                    }
                    "forcestart" => {
                        if state.players.is_empty() || !state.arena_built {
                            let _ = host.commands().feedback(keys::colored("cannot force-start (empty players or arena not built)", "red"));
                        } else {
                            game::force_start_match(host, &mut state);
                            let _ = host.commands().feedback(keys::colored("match force-started", "green"));
                        }
                        return Flow::Cancel;
                    }
                    "forceend" | "end" => {
                        if !matches!(state.phase, GamePhase::Running | GamePhase::Countdown) {
                            let _ = host.commands().feedback(keys::colored("no active match to end", "yellow"));
                            return Flow::Cancel;
                        }
                        let w = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => TeamColor::from_name(s),
                            _ => None,
                        });
                        game::end_match(host, &mut state, w, None);
                        let _ = host.commands().feedback(keys::colored("match ended", "yellow"));
                        return Flow::Cancel;
                    }
                    "killbots" => {
                        ai::clear_all_bots(host, &mut state);
                        let _ = host.commands().feedback(keys::colored("cleared all bots", "yellow"));
                        return Flow::Cancel;
                    }
                    "teamsize" | "bots" => {
                        let n = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::Integer(v) => Some(*v),
                            _ => None,
                        });
                        let max_sz = state.max_team_size() as i32;
                        if let Some(v) = n.filter(|v| (1..=max_sz).contains(v)) {
                            state.team_size = v as u8;
                            let _ = host.commands().feedback(keys::colored(format!("team_size={v} ai_enabled={}", state.ai_enabled), "green"));
                        } else if n == Some(0) {
                            state.ai_enabled = false;
                            let _ = host.commands().feedback(keys::colored("ai_enabled=false", "yellow"));
                        } else {
                            let _ = host.commands().feedback(keys::colored(format!("usage: bw teamsize <0-{max_sz}> (0 disables AI)"), "red"));
                        }
                        return Flow::Cancel;
                    }
                    "ai" => {
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        match arg.map(|s| s.to_ascii_lowercase()).as_deref() {
                            Some("on" | "true" | "1") => {
                                state.ai_enabled = true;
                                let _ = host.commands().feedback(keys::colored(format!("ai_enabled=true team_size={}", state.effective_team_size()), "green"));
                            }
                            Some("off" | "false" | "0") => {
                                state.ai_enabled = false;
                                let _ = host.commands().feedback(keys::colored("ai_enabled=false", "yellow"));
                            }
                            _ => {
                                let _ = host.commands().feedback(keys::colored("usage: bw ai <on|off>", "red"));
                            }
                        }
                        return Flow::Cancel;
                    }
                    "fillteam" | "aiteammates" => {
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        match arg.map(|s| s.to_ascii_lowercase()).as_deref() {
                            Some("on" | "true" | "1") => {
                                state.fill_player_team = true;
                                let _ = host.commands().feedback(keys::colored("fill_player_team=true", "green"));
                            }
                            Some("off" | "false" | "0") => {
                                state.fill_player_team = false;
                                let _ = host.commands().feedback(keys::colored("fill_player_team=false", "yellow"));
                            }
                            _ => {
                                let _ = host.commands().feedback(keys::colored("usage: bw fillteam <on|off>", "red"));
                            }
                        }
                        return Flow::Cancel;
                    }
                    "voidy" => {
                        let y = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::Integer(v) => Some(*v),
                            _ => None,
                        });
                        if let Some(v) = y.filter(|v| (-64..=120).contains(v)) {
                            state.map_config.void_y = v as f64;
                            let _ = host.commands().feedback(keys::colored(format!("void_y={v}"), "green"));
                        }
                        return Flow::Cancel;
                    }
                    "genrate" => {
                        if event.command.arguments.len() < 3 {
                            let cfg = state.active_gen_scaling();
                            let _ = host.commands().feedback(keys::colored(
                                format!(
                                    "genrate: start={}m step={}m max={}m bonus=+{}x current={:.2}x",
                                    cfg.start_ticks / 1200,
                                    cfg.step_ticks / 1200,
                                    cfg.max_ticks / 1200,
                                    cfg.step_bonus,
                                    state.gen_base_multiplier(),
                                ),
                                "aqua",
                            ));
                            return Flow::Cancel;
                        }
                        let get_i = |idx: usize| -> Option<u64> {
                            event.command.arguments.get(idx).and_then(|a| match &a.value {
                                CommandArgumentValue::Integer(v) if *v >= 1 => Some(*v as u64),
                                _ => None,
                            })
                        };
                        if let (Some(sm), Some(stm), Some(mm)) = (get_i(0), get_i(1), get_i(2)) {
                            let bonus = state.active_gen_scaling().step_bonus;
                            if let Some(cfg) = GenScaleConfig::safe_from_minutes(sm, stm, mm, bonus) {
                                let eff_max = mm.max(sm);
                                state.gen_scaling_override = Some(cfg);
                                let _ = host.commands().feedback(keys::colored(
                                    format!("genrate updated: {sm}m start, every {stm}m, {eff_max}m cap"),
                                    "green",
                                ));
                            } else {
                                let _ = host.commands().feedback(keys::colored("minutes must be in 1..=600", "red"));
                            }
                        }
                        return Flow::Cancel;
                    }
                    "tpall" => {
                        let dest = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.to_ascii_lowercase()),
                            _ => None,
                        });
                        let online: Vec<u128> = host.players().server_players().into_iter().map(|p| p.uuid()).collect();
                        let mut skipped_sv = 0usize;
                        match dest.as_deref() {
                            Some("hub" | "lobby") => {
                                for u in online {
                                    if state.zones.get(&u) == Some(&PlayerZone::Survival) {
                                        skipped_sv += 1;
                                        continue;
                                    }
                                    if let Some(p) = host.player(u) {
                                        hub::send_to_lobby(host, &mut state, p);
                                    }
                                }
                                let _ = host.commands().feedback(keys::colored(format!("tpall hub done (skipped {skipped_sv} survival)"), "green"));
                            }
                            Some("wait" | "arena") => {
                                if matches!(state.phase, GamePhase::Running | GamePhase::Ending) {
                                    let _ = host.commands().feedback(keys::colored("cannot tpall wait while match is running/ending", "red"));
                                    return Flow::Cancel;
                                }
                                for u in online {
                                    if state.zones.get(&u) == Some(&PlayerZone::Survival) {
                                        skipped_sv += 1;
                                        continue;
                                    }
                                    if let Some(p) = host.player(u) {
                                        game::join_bedwars(host, &mut state, p);
                                    }
                                }
                                let _ = host.commands().feedback(keys::colored(format!("tpall wait done (skipped {skipped_sv} survival)"), "green"));
                            }
                            _ => {
                                let _ = host.commands().feedback(keys::colored("usage: bw tpall <hub|wait|arena>", "red"));
                            }
                        }
                        return Flow::Cancel;
                    }
                    "breakbed" => {
                        if state.phase != GamePhase::Running {
                            let _ = host.commands().feedback(keys::colored("breakbed requires Running phase", "red"));
                            return Flow::Cancel;
                        }
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        if let Some(team) = arg.and_then(TeamColor::from_name) {
                            let ok = game::break_team_bed(host, &mut state, team, None, None);
                            let _ = host.commands().feedback(keys::colored(format!("breakbed {}: {ok}", team.id()), "yellow"));
                        } else {
                            let _ = host.commands().feedback(keys::colored("usage: bw breakbed <red|blue|green|yellow>", "red"));
                        }
                        return Flow::Cancel;
                    }
                    "maps" => {
                        let avail = arena::list_available_maps(host).join(", ");
                        let _ = host.commands().feedback(keys::colored(
                            format!("active={} available={avail}", state.active_map_id),
                            "aqua",
                        ));
                        return Flow::Cancel;
                    }
                    "map" => {
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        if let Some(id) = arg {
                            match arena::switch_map(host, &mut state, id) {
                                Ok(msg) => {
                                    let _ = host.commands().feedback(keys::colored(msg, "green"));
                                }
                                Err(err) => {
                                    let _ = host.commands().feedback(keys::colored(err, "red"));
                                }
                            }
                        } else {
                            let _ = host.commands().feedback(keys::colored("usage: bw map <id>", "red"));
                        }
                        return Flow::Cancel;
                    }
                    "rebuildmap" => {
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        if let Some(id) = arg {
                            match arena::switch_map(host, &mut state, id) {
                                Ok(msg) => {
                                    let _ = host.commands().feedback(keys::colored(msg, "yellow"));
                                }
                                Err(err) => {
                                    let _ = host.commands().feedback(keys::colored(err, "red"));
                                }
                            }
                        } else {
                            let id = state.active_map_id.clone();
                            arena::rebuild_current_map(host, &mut state);
                            let _ = host.commands().feedback(keys::colored(format!("re-importing arena map '{id}'..."), "yellow"));
                        }
                        return Flow::Cancel;
                    }
                    other => {
                        let _ = host.commands().feedback(keys::colored(
                            format!("unknown bw subcommand '{other}' (try: bw status|maps|map|rebuildmap|genrate|teamsize|ai|fillteam|reset|restart|forcestart|end|breakbed|killbots|tpall|voidy)"),
                            "red",
                        ));
                        return Flow::Cancel;
                    }
                }
            }
            return Flow::Continue;
        };
        let player = *player;
        let uuid = player.uuid();
        let mut state = lock_state();

        match first {
            "hub" | "lobby" => {
                match sub {
                    "" => hub::send_to_lobby(host, &mut state, player),
                    "help" => {
                        let _ = player.tell(host, keys::bold("=== 大厅 Hub 指令帮助 ===", "gold"));
                        let _ = player.tell(host, keys::colored("/hub 或 /lobby      - 返回大厅（右键指南针选游戏/红床直达选图）", "white"));
                        let _ = player.tell(host, keys::colored("/survival           - 进入正常生存（独立存档）", "green"));
                        let _ = player.tell(host, keys::colored("/bedwars / /bw help - 进入起床战争 / 查看床战指令", "red"));
                        let _ = player.tell(host, keys::colored("/hub maps           - 查看可用大厅配置", "aqua"));
                        let _ = player.tell(host, keys::colored("/hub switch <id>    - 切换大厅地图 [需 OP 4]", "yellow"));
                        let _ = player.tell(host, keys::colored("/hub rebuild        - 重建当前大厅与 NPC [需 OP 4]", "yellow"));
                        let _ = player.tell(host, keys::colored("/hub showcase       - 刷新玩家展示台与排行榜 [需 OP 4]", "yellow"));
                    }
                    "maps" => {
                        let avail = hub::list_available_hubs(host).join(" / ");
                        let _ = player.tell(host, keys::bold(format!("当前大厅: {} ({})", state.hub_config.display_name, state.active_hub_id), "gold"));
                        let _ = player.tell(host, keys::colored(format!("可用大厅: {avail}"), "aqua"));
                    }
                    "switch" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        if let Some(id) = arg {
                            match hub::switch_hub(host, &mut state, id) {
                                Ok(msg) => { let _ = player.tell(host, keys::bold(msg, "green")); }
                                Err(err) => { let _ = player.tell(host, keys::colored(err, "red")); }
                            }
                        } else {
                            let _ = player.tell(host, keys::colored("用法: /hub switch <id> [需 OP 4]", "red"));
                        }
                    }
                    "rebuild" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        hub::rebuild_lobby(host, &mut state);
                        let _ = player.tell(host, keys::colored("正在重建大厅地图与展示台，请稍候...", "yellow"));
                    }
                    "showcase" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        hub::refresh_showcase(host, &mut state);
                        let _ = player.tell(host, keys::colored("已刷新大厅玩家展示台与排行榜！", "green"));
                    }
                    other => {
                        let _ = player.tell(
                            host,
                            keys::colored(format!("未知子命令 '/hub {other}'，请输入 /hub help 查看帮助。"), "red"),
                        );
                    }
                }
                Flow::Cancel
            }
            "survival" => {
                hub::send_to_survival(host, &mut state, player);
                Flow::Cancel
            }
            "bedwars" => {
                game::join_bedwars(host, &mut state, player);
                Flow::Cancel
            }
            "bw" => {
                match sub {
                    "" | "help" => {
                        let _ = player.tell(host, keys::bold("=== Horizon 起床战争 指令 ===", "gold"));
                        let _ = player.tell(host, keys::colored("/bw join <红|蓝|绿|黄> - 选择队伍 | /bw start - 开始对局", "white"));
                        let _ = player.tell(host, keys::colored("/bw shop / /bw upgrade - 道具商店 / 队伍升级 (仅对局存活)", "yellow"));
                        let _ = player.tell(host, keys::colored("/bw maps / /bw status  - 地图列表 / 当前状态 | /bw leave - 回大厅", "aqua"));
                        let _ = player.tell(host, keys::bold("--- 管理员指令 [需 OP 4] ---", "red"));
                        let max_sz = state.max_team_size();
                        let _ = player.tell(host, keys::colored(format!("/bw teamsize <0-{max_sz}> | /bw ai <on|off> | /bw fillteam <on|off>"), "gray"));
                        let _ = player.tell(host, keys::colored("/bw map <id> | /bw rebuildmap [id] | /bw voidy <y>", "gray"));
                        let _ = player.tell(host, keys::colored("/bw forcestart | /bw restart | /bw reset | /bw forceend [队]", "gray"));
                        let _ = player.tell(host, keys::colored("/bw genrate [起分 间隔分 止分] | /bw breakbed <队> | /bw killbots", "gray"));
                        let _ = player.tell(host, keys::colored("/bw tpall <hub|arena|wait> (自动跳过生存玩家，不动 NPC)", "gray"));
                        let _ = player.tell(host, keys::colored("/hub help 查看大厅指令", "dark_gray"));
                    }
                    "join" => {
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        if let Some(team) = arg.and_then(TeamColor::from_name) {
                            if state.zones.get(&uuid) != Some(&PlayerZone::Bedwars) {
                                game::join_bedwars(host, &mut state, player);
                            }
                            if state.phase == GamePhase::Waiting {
                                game::set_team(host, &mut state, player, team);
                            } else {
                                let _ = player.tell(host, keys::colored("仅在等待阶段可以切换队伍！", "yellow"));
                            }
                        } else {
                            let _ = player.tell(host, keys::colored("用法: /bw join red|blue|green|yellow (或 红/蓝/绿/黄)", "red"));
                        }
                    }
                    "start" => {
                        if state.phase != GamePhase::Waiting {
                            let _ = player.tell(host, keys::colored("当前不在等待阶段，无法开始新对局！", "yellow"));
                            return Flow::Cancel;
                        }
                        if state.zones.get(&uuid) != Some(&PlayerZone::Bedwars) {
                            game::join_bedwars(host, &mut state, player);
                        }
                        game::try_start_match(host, &mut state, Some(uuid));
                    }
                    "forcestart" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        if state.players.is_empty() || !state.arena_built {
                            let _ = player.tell(host, keys::colored("当前无法强制开局（无人或场地未就绪）。", "red"));
                            return Flow::Cancel;
                        }
                        game::force_start_match(host, &mut state);
                        let _ = player.tell(host, keys::bold("已重置并强制立即开局！", "green"));
                    }
                    "restart" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        game::restart_match(host, &mut state);
                        let _ = player.tell(host, keys::bold("已重置并重开对局！", "green"));
                    }
                    "end" | "forceend" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        if !matches!(state.phase, GamePhase::Running | GamePhase::Countdown) {
                            let _ = player.tell(host, keys::colored("当前没有进行中的对局可结束！", "yellow"));
                            return Flow::Cancel;
                        }
                        let winner = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => TeamColor::from_name(s),
                            _ => None,
                        });
                        game::end_match(host, &mut state, winner, None);
                    }
                    "reset" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        game::reset_to_waiting(host, &mut state);
                        let _ = player.tell(host, keys::colored("已重置起床战争场地。 | Arena reset.", "green"));
                    }
                    "killbots" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        ai::clear_all_bots(host, &mut state);
                        let _ = player.tell(host, keys::colored("已清除所有 AI 假人。", "yellow"));
                    }
                    "tpall" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        let dest = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.to_ascii_lowercase()),
                            _ => None,
                        });
                        let online: Vec<u128> = host.players().server_players().into_iter().map(|p| p.uuid()).collect();
                        let mut skipped_sv = 0usize;
                        match dest.as_deref() {
                            Some("hub" | "lobby") => {
                                for u in online {
                                    if state.zones.get(&u) == Some(&PlayerZone::Survival) {
                                        skipped_sv += 1;
                                        continue;
                                    }
                                    if let Some(p) = host.player(u) {
                                        hub::send_to_lobby(host, &mut state, p);
                                    }
                                }
                                let _ = player.tell(
                                    host,
                                    keys::colored(format!("已传送非生存玩家回大厅（跳过 {skipped_sv} 名生存玩家）。"), "green"),
                                );
                            }
                            Some("wait" | "arena") => {
                                if matches!(state.phase, GamePhase::Running | GamePhase::Ending) {
                                    let _ = player.tell(
                                        host,
                                        keys::colored("对局进行/结算中，请先 /bw end 或 /bw reset 再执行 tpall wait！", "red"),
                                    );
                                    return Flow::Cancel;
                                }
                                for u in online {
                                    if state.zones.get(&u) == Some(&PlayerZone::Survival) {
                                        skipped_sv += 1;
                                        continue;
                                    }
                                    if let Some(p) = host.player(u) {
                                        game::join_bedwars(host, &mut state, p);
                                    }
                                }
                                let _ = player.tell(
                                    host,
                                    keys::colored(format!("已传送非生存玩家至床战等待区（跳过 {skipped_sv} 名生存玩家）。"), "green"),
                                );
                            }
                            _ => {
                                let _ = player.tell(host, keys::colored("用法: /bw tpall <hub|wait|arena> [需 OP 4]", "red"));
                            }
                        }
                    }
                    "voidy" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        let y = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::Integer(v) => Some(*v),
                            _ => None,
                        });
                        if let Some(v) = y.filter(|v| (-64..=120).contains(v)) {
                            state.map_config.void_y = v as f64;
                            let _ = player.tell(host, keys::bold(format!("已设置当前地图虚空判定高度: Y={v}"), "green"));
                        } else {
                            let _ = player.tell(host, keys::colored(format!("当前 void_y={}，用法: /bw voidy <-64-120>", state.map_config.void_y), "yellow"));
                        }
                    }
                    "genrate" => {
                        if event.command.arguments.len() < 3 {
                            let cfg = state.active_gen_scaling();
                            let _ = player.tell(
                                host,
                                keys::colored(
                                    format!(
                                        "时间增产: {} 分钟起，每 {} 分钟 +{}x，{} 分钟封顶（当前 {:.2}x）",
                                        cfg.start_ticks / 1200,
                                        cfg.step_ticks / 1200,
                                        cfg.step_bonus,
                                        cfg.max_ticks / 1200,
                                        state.gen_base_multiplier(),
                                    ),
                                    "aqua",
                                ),
                            );
                            let _ = player.tell(host, keys::colored("修改: /bw genrate <起分> <间隔分> <止分> [需 OP 4]", "gray"));
                            return Flow::Cancel;
                        }
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        let get_i = |idx: usize| -> Option<u64> {
                            event.command.arguments.get(idx).and_then(|a| match &a.value {
                                CommandArgumentValue::Integer(v) if *v >= 1 => Some(*v as u64),
                                _ => None,
                            })
                        };
                        if let (Some(sm), Some(stm), Some(mm)) = (get_i(0), get_i(1), get_i(2)) {
                            let bonus = state.active_gen_scaling().step_bonus;
                            if let Some(cfg) = GenScaleConfig::safe_from_minutes(sm, stm, mm, bonus) {
                                let eff_max = mm.max(sm);
                                state.gen_scaling_override = Some(cfg);
                                let _ = player.tell(
                                    host,
                                    keys::bold(format!("已更新基础产量增产: {sm}m 起，每 {stm}m 升一阶，{eff_max}m 封顶！"), "green"),
                                );
                            } else {
                                let _ = player.tell(host, keys::colored("分钟参数须在 1..=600 之间！", "red"));
                            }
                        } else {
                            let _ = player.tell(host, keys::colored("用法: /bw genrate <起分> <间隔分> <止分>", "red"));
                        }
                    }
                    "shop" => {
                        if is_player_alive_in_match(&state, uuid) {
                            shop::open_menu(host, &mut state, uuid, MenuKind::ItemShop(ShopTab::Blocks));
                        } else {
                            let _ = player.tell(host, keys::colored("仅在床战对局进行中且存活状态下才能打开商店！", "yellow"));
                        }
                    }
                    "upgrade" => {
                        if is_player_alive_in_match(&state, uuid) {
                            shop::open_menu(host, &mut state, uuid, MenuKind::UpgradeShop);
                        } else {
                            let _ = player.tell(host, keys::colored("仅在床战对局进行中且存活状态下才能打开队伍升级！", "yellow"));
                        }
                    }
                    "leave" => {
                        game::leave_bedwars_to_hub(host, &mut state, player);
                    }
                    "teamsize" | "bots" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限才能修改队伍人数！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        let n = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::Integer(v) => Some(*v),
                            _ => None,
                        });
                        let max_sz = state.max_team_size() as i32;
                        match n {
                            Some(0) => {
                                state.ai_enabled = false;
                                let _ = player.tell(host, keys::bold("已关闭 AI 补位（纯玩家模式）", "yellow"));
                            }
                            Some(v) if (1..=max_sz).contains(&v) => {
                                state.team_size = v as u8;
                                let _ = player.tell(
                                    host,
                                    keys::bold(
                                        format!("已设置每队目标人数: {v}/{max_sz}（真人不够补 AI，下局生效）"),
                                        "yellow",
                                    ),
                                );
                            }
                            _ => {
                                let _ = player.tell(host, keys::colored(format!("用法: /bw teamsize <0-{max_sz}>（0 关闭 AI）[需 OP 4]"), "red"));
                            }
                        }
                    }
                    "ai" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限才能修改 AI 开关！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        match arg.map(|s| s.to_ascii_lowercase()).as_deref() {
                            Some("on" | "true" | "1" | "开") => {
                                state.ai_enabled = true;
                                let _ = player.tell(host, keys::bold(format!("已开启 AI 补位（每队目标 {} 人）", state.effective_team_size()), "green"));
                            }
                            Some("off" | "false" | "0" | "关") => {
                                state.ai_enabled = false;
                                let _ = player.tell(host, keys::bold("已关闭 AI 补位（纯玩家模式）", "yellow"));
                            }
                            _ => {
                                let _ = player.tell(host, keys::colored("用法: /bw ai <on|off> [需 OP 4]", "red"));
                            }
                        }
                    }
                    "fillteam" | "aiteammates" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限才能修改己方补位开关！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        match arg.map(|s| s.to_ascii_lowercase()).as_deref() {
                            Some("on" | "true" | "1" | "开") => {
                                state.fill_player_team = true;
                                let _ = player.tell(host, keys::bold("已开启己方队伍补 AI（真人+AI 合计达到目标人数）", "aqua"));
                            }
                            Some("off" | "false" | "0" | "关") => {
                                state.fill_player_team = false;
                                let _ = player.tell(host, keys::bold("已关闭己方队伍补 AI（仅敌方空队补齐至目标人数）", "yellow"));
                            }
                            _ => {
                                let _ = player.tell(host, keys::colored("用法: /bw fillteam <on|off> [需 OP 4]", "red"));
                            }
                        }
                    }
                    "maps" => {
                        let avail = arena::list_available_maps(host).join(" / ");
                        let _ = player.tell(
                            host,
                            keys::bold(
                                format!("当前地图: {} ({})", state.map_config.display_name, state.active_map_id),
                                "gold",
                            ),
                        );
                        let _ = player.tell(
                            host,
                            keys::colored(format!("可用地图: {avail}（支持 /bw map <id> 切换）"), "aqua"),
                        );
                    }
                    "map" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限才能切换地图！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        if let Some(id) = arg {
                            match arena::switch_map(host, &mut state, id) {
                                Ok(msg) => { let _ = player.tell(host, keys::bold(msg, "green")); }
                                Err(err) => { let _ = player.tell(host, keys::colored(err, "red")); }
                            }
                        } else {
                            let avail = arena::list_available_maps(host).join("|");
                            let _ = player.tell(host, keys::colored(format!("用法: /bw map <{avail}>"), "red"));
                        }
                    }
                    "rebuildmap" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        if let Some(id) = arg {
                            match arena::switch_map(host, &mut state, id) {
                                Ok(msg) => { let _ = player.tell(host, keys::colored(msg, "yellow")); }
                                Err(err) => { let _ = player.tell(host, keys::colored(err, "red")); }
                            }
                        } else {
                            let id = state.active_map_id.clone();
                            arena::rebuild_current_map(host, &mut state);
                            let _ = player.tell(host, keys::colored(format!("正在重新导入地图 '{id}'，请稍候..."), "yellow"));
                        }
                    }
                    "breakbed" => {
                        if !game::is_op4(host, player) {
                            let _ = player.tell(host, keys::colored("需要 OP 4 级权限！ | Requires OP level 4.", "red"));
                            return Flow::Cancel;
                        }
                        if state.phase != GamePhase::Running {
                            let _ = player.tell(host, keys::colored("仅在对局进行中可以使用 /bw breakbed！", "red"));
                            return Flow::Cancel;
                        }
                        let arg = event.command.arguments.first().and_then(|a| match &a.value {
                            CommandArgumentValue::String(s) => Some(s.as_str()),
                            _ => None,
                        });
                        if let Some(team) = arg.and_then(TeamColor::from_name) {
                            if game::break_team_bed(host, &mut state, team, Some(uuid), None) {
                                let _ = player.tell(host, keys::colored(format!("已强制摧毁 {} 的床。", team.display_zh()), "yellow"));
                            } else {
                                let _ = player.tell(host, keys::colored("无法摧毁该床（可能是己方床、已被摧毁或当前地图未启用）。", "red"));
                            }
                        } else {
                            let _ = player.tell(host, keys::colored("用法: /bw breakbed red|blue|green|yellow", "red"));
                        }
                    }
                    "status" => {
                        let sv = state.count_in_zone(PlayerZone::Survival);
                        let lb = state.count_in_zone(PlayerZone::Lobby);
                        let bw = state.count_in_zone(PlayerZone::Bedwars);
                        let _ = player.tell(
                            host,
                            keys::colored(
                                format!(
                                    "大厅:{lb} 生存:{sv} 床战:{bw} 阶段:{:?} 地图:{} void_y:{} 产量:{:.2}x 队伍目标:{} 已放:{} 水:{}",
                                    state.phase,
                                    state.active_map_id,
                                    state.map_config.void_y,
                                    state.gen_base_multiplier(),
                                    state.effective_team_size(),
                                    state.placed_blocks.len(),
                                    state.placed_water_blocks.len(),
                                ),
                                "aqua",
                            ),
                        );
                    }
                    other => {
                        let _ = player.tell(
                            host,
                            keys::colored(format!("未知子命令 '/bw {other}'，请输入 /bw help 查看帮助。"), "red"),
                        );
                    }
                }
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        let dim = player
            .dimension(host)
            .map(|d| d.to_string())
            .unwrap_or_default();
        if dim == LOBBY_LEVEL {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if dim != ARENA_LEVEL {
            return Flow::Continue;
        }
        let mut state = lock_state();
        let uuid = player.uuid();
        if !is_player_alive_in_match(&state, uuid) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if let Some(team) = state.team_of_bed(event.pos) {
            if !state.team_state(team).bed_alive {
                event.cancelled = true;
                return Flow::Cancel;
            }
            let Some(my_team) = state.players.get(&uuid).map(|p| p.team) else {
                event.cancelled = true;
                return Flow::Cancel;
            };
            if my_team == team {
                event.cancelled = true;
                let _ = player.action_bar(host, keys::bold("不能破坏自己队伍的床！", "red"));
                let _ = player.play_sound(host, "minecraft:block.note_block.bass", SoundSource::Players, 0.7, 0.7);
                return Flow::Cancel;
            }
            event.cancelled = true;
            let _ = game::break_team_bed(host, &mut state, team, Some(uuid), None);
            return Flow::Cancel;
        }
        // Allow extinguishing fire blocks anywhere in the Arena (e.g. fireball-ignited wool or map surfaces).
        if let Some(bid) = storage::find_level(host, ARENA_LEVEL)
            .and_then(|l| l.block(host, event.pos))
            .map(|bk| bk.id(host))
        {
            if bid == "minecraft:fire" || bid == "minecraft:soul_fire" {
                state.placed_blocks.remove(&event.pos);
                return Flow::Continue;
            }
        }
        if state.placed_blocks.contains(&event.pos) {
            state.placed_blocks.remove(&event.pos);
            // Prune fragile attached blocks directly above (carpet/torch/rail/pressure_plate/button/lever/redstone/sapling).
            let above = [event.pos[0], event.pos[1] + 1, event.pos[2]];
            if state.placed_blocks.contains(&above) {
                if let Some(bid) = storage::find_level(host, ARENA_LEVEL)
                    .and_then(|l| l.block(host, above))
                    .map(|bk| bk.id(host))
                {
                    if bid.ends_with("_carpet")
                        || bid.ends_with("_pressure_plate")
                        || bid.ends_with("_button")
                        || bid.ends_with("_sapling")
                        || bid.ends_with("torch")
                        || bid.ends_with("rail")
                        || matches!(
                            bid.as_str(),
                            "minecraft:lever" | "minecraft:redstone_wire" | "minecraft:snow"
                        )
                    {
                        state.placed_blocks.remove(&above);
                    }
                }
            }
            Flow::Continue
        } else {
            event.cancelled = true;
            let _ = player.action_bar(host, keys::colored("只能破坏玩家放置的方块和敌方床！", "red"));
            Flow::Cancel
        }
    }

    fn entity_place(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityPlaceEvent,
    ) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(_placer) = event.placer else {
            // `EntityPlaceEvent` carries no dimension when `placer` is `None`;
            // never cancel globally or Survival Overworld dispensers would break.
            return Flow::Continue;
        };
        let placer = _placer;
        let dim = placer
            .level(host)
            .and_then(|l| l.dimension().id(host))
            .unwrap_or_default();
        if dim == LOBBY_LEVEL {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if dim != ARENA_LEVEL {
            return Flow::Continue;
        }
        let mut state = lock_state();
        if state.building_world {
            return Flow::Continue;
        }
        if state.phase != GamePhase::Running {
            event.cancelled = true;
            return Flow::Cancel;
        }
        let Some(placer_uuid) = placer.known_uuid(host) else {
            event.cancelled = true;
            return Flow::Cancel;
        };
        if !is_player_alive_in_match(&state, placer_uuid) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        let block_id = event.state.block().id(host);
        if block_id == "minecraft:nether_portal" {
            event.cancelled = true;
            return Flow::Cancel;
        }
        let min_y = state.map_config.void_y as i32 + 1;
        let max_y = state.map_config.build_bounds.max[1].max(state.map_config.waiting_box.pos[1] - 2);
        let (bmin, bmax) = (state.map_config.build_bounds.min, state.map_config.build_bounds.max);
        if pos[0] < bmin[0] - 8
            || pos[0] > bmax[0] + 8
            || pos[2] < bmin[2] - 8
            || pos[2] > bmax[2] + 8
            || pos[1] < min_y
            || pos[1] > max_y
        {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if arena::is_protected_build_cell(&state, pos) || state.original_water_blocks.contains(&pos) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if block_id == "minecraft:tnt" {
            state.pending_actions.push(PendingAction::SpawnTnt(pos, Attacker::Player(placer_uuid)));
            return Flow::Continue;
        }
        state.placed_blocks.insert(pos);
        if block_id.ends_with("_door")
            || block_id.ends_with("_bed")
            || matches!(
                block_id.as_str(),
                "minecraft:tall_grass"
                    | "minecraft:large_fern"
                    | "minecraft:sunflower"
                    | "minecraft:lilac"
                    | "minecraft:rose_bush"
                    | "minecraft:peony"
            )
        {
            state.placed_blocks.insert([pos[0], pos[1] + 1, pos[2]]);
        }
        Flow::Continue
    }

    fn explosion_detonate(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ExplosionDetonateEvent<'_>,
    ) {
        if event.dimension == LOBBY_LEVEL {
            event.blocks.clear();
            event.entities.clear();
            return;
        }
        if event.dimension != ARENA_LEVEL {
            return;
        }

        let kb_pushes: Vec<(EntityRef, bool, [f64; 3])> = {
            let mut state = lock_state();
            if state.phase != GamePhase::Running {
                event.blocks.clear();
                event.entities.clear();
                return;
            }
            let level = storage::find_level(host, ARENA_LEVEL);
            let glass_keys: Vec<_> = [
                "minecraft:glass",
                "minecraft:red_stained_glass",
                "minecraft:blue_stained_glass",
                "minecraft:lime_stained_glass",
                "minecraft:yellow_stained_glass",
                "minecraft:white_stained_glass",
                "minecraft:light_blue_stained_glass",
                "minecraft:black_stained_glass",
                "minecraft:obsidian",
            ]
            .into_iter()
            .filter_map(keys::block_key)
            .collect();

            let mut retained = Vec::new();
            for &pos in event.blocks.iter() {
                if !state.placed_blocks.contains(&pos) {
                    continue;
                }
                // Fail-closed: if block cannot be read, keep it intact rather than blasting obsidian/glass!
                let Some(blk) = level.and_then(|l| l.block(host, pos)) else {
                    continue;
                };
                if glass_keys.contains(&blk) {
                    continue;
                }
                // Protect active rescue platform slime centers from explosions too!
                if state.rescue_blocks.iter().any(|(rp, rb, _)| *rp == pos && *rb == "minecraft:slime_block") {
                    continue;
                }
                state.placed_blocks.remove(&pos);
                retained.push(pos);
            }
            *event.blocks = retained;

            // Remove NPCs and showcase statues from blast effects.
            // Confirmed rule: explosives (Fireball & TNT) do NOT exempt teammates (keeps fireball-jump + friendly blast)!
            let mut kept_entities = Vec::new();
            for &ent in event.entities.iter() {
                let eid = ent.id();
                if state.npc_kind(eid).is_some() || state.showcase_entity_ids.contains(&eid) {
                    continue;
                }
                if ent.tags(host).is_some_and(|ts| ts.iter().any(|t| t == "bw_npc" || t == "bw_showcase")) {
                    continue;
                }
                // Any explosion blast interrupts Return Scroll channeling!
                if let Some(&pu) = state.entity_id_to_uuid.get(&eid) {
                    if let Some(rc) = state.active_recalls.get_mut(&pu) {
                        rc.2 = true;
                    }
                }
                kept_entities.push(ent);
            }
            // Also interrupt any recalling player within 7.0 blocks of blast center even if shielded.
            let near_recallers: Vec<u128> = state
                .active_recalls
                .iter()
                .filter_map(|(&u, &(anchor, _, _))| {
                    let dx = anchor[0] - event.center[0];
                    let dy = anchor[1] - event.center[1];
                    let dz = anchor[2] - event.center[2];
                    (dx * dx + dy * dy + dz * dz <= 7.0 * 7.0).then_some(u)
                })
                .collect();
            for u in near_recallers {
                if let Some(rc) = state.active_recalls.get_mut(&u) {
                    rc.2 = true;
                }
            }
            *event.entities = kept_entities;

            // Boosted knockback for Fireball blasts (supports classic Fireball Jump!).
            let is_fireball = is_fireball_blast_near(&state, event.center);
            if is_fireball {
                let now = state.tick;
                state.recent_fireball_blasts.push((event.center, now));
                state.active_fireballs.retain(|_, (_, pos, _)| {
                    let dx = pos[0] - event.center[0];
                    let dy = pos[1] - event.center[1];
                    let dz = pos[2] - event.center[2];
                    dx * dx + dy * dy + dz * dz > 4.5 * 4.5
                });
            }
            let mut pushes = Vec::new();
            if is_fireball {
                for &ent in event.entities.iter() {
                    let kind = ent.kind(host).map(|k| k.id(host)).unwrap_or_default();
                    let is_player = kind == "minecraft:player";
                    let is_bot = kind == "minecraft:mannequin";
                    if !is_player && !is_bot {
                        continue;
                    }
                    if let Some(epos) = ent.position(host) {
                        let dx = epos[0] - event.center[0];
                        let dy = (epos[1] + 0.5) - event.center[1];
                        let dz = epos[2] - event.center[2];
                        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                        if dist <= 6.5 {
                            let falloff = (1.0 - dist / 6.8).clamp(0.25, 1.0);
                            let hlen = (dx * dx + dz * dz).sqrt();
                            let (nx, nz) = if hlen > 0.05 {
                                (dx / hlen, dz / hlen)
                            } else {
                                (0.0, 0.0)
                            };
                            let horiz = (1.35 * falloff).clamp(0.35, 1.60);
                            let vy = (0.62 * falloff + 0.22).clamp(0.32, 0.88);
                            pushes.push((ent, is_player, [nx * horiz, vy, nz * horiz]));
                        }
                    }
                }
            }

            // Clear any accidental Nether portal blocks ignited near fireball/TNT blasts!
            let cp = [
                event.center[0].floor() as i32,
                event.center[1].floor() as i32,
                event.center[2].floor() as i32,
            ];
            arena::clear_nether_portals_near(host, cp);

            pushes
        };

        // Apply boosted fireball knockback after releasing `STATE` lock.
        for (ent, is_player, vel) in kb_pushes {
            if is_player {
                let uuid = {
                    let st = lock_state();
                    st.entity_id_to_uuid.get(&ent.id()).copied()
                };
                if let Some(u) = uuid {
                    if let Some(p) = host.player(u) {
                        let _ = p.set_velocity(host, vel);
                    }
                }
            } else {
                let _ = ent.set_velocity(host, vel);
            }
        }
    }

    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        if event.dimension != LOBBY_LEVEL && event.dimension != ARENA_LEVEL {
            return Flow::Continue;
        }
        let mut state = lock_state();
        let eid = event.entity as u32;
        if state.npc_kind(eid).is_some() || state.showcase_entity_ids.contains(&eid) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if event.dimension == LOBBY_LEVEL {
            if matches!(event.kind, "minecraft:player" | "minecraft:mannequin" | "minecraft:villager") {
                event.cancelled = true;
                return Flow::Cancel;
            }
        }
        if state.phase != GamePhase::Running {
            if matches!(event.kind, "minecraft:player" | "minecraft:mannequin") {
                event.cancelled = true;
                return Flow::Cancel;
            }
        }
        if event.dimension == ARENA_LEVEL && event.kind == "minecraft:mannequin" {
            if let Some(attacker) = host.players().acting_player() {
                let att_uuid = attacker.uuid();
                if !is_player_alive_in_match(&state, att_uuid) {
                    event.cancelled = true;
                    return Flow::Cancel;
                }
                let att_pos = attacker.entity().position(host);
                let att_team = state.players.get(&att_uuid).map(|p| p.team);
                if let Some(bot_idx) = ai::resolve_bot_for_attack(&state, eid, att_team, att_pos) {
                    if att_team == Some(state.bots[bot_idx].team) {
                        event.cancelled = true;
                        return Flow::Cancel;
                    }
                    let tick = state.tick;
                    state.bots[bot_idx].last_attacker = Some((Attacker::Player(att_uuid), tick));
                    state.bots[bot_idx].prev_human_attacker = Some((att_uuid, tick));
                }
            }
        }
        if event.dimension == ARENA_LEVEL && event.kind == "minecraft:player" {
            if let (Some(attacker), Some(&victim_uuid)) = (
                host.players().acting_player(),
                state.entity_id_to_uuid.get(&eid),
            ) {
                let att_uuid = attacker.uuid();
                if !is_player_alive_in_match(&state, att_uuid) {
                    event.cancelled = true;
                    return Flow::Cancel;
                }
                let att_team = state.players.get(&att_uuid).map(|p| p.team);
                let vic_team = state.players.get(&victim_uuid).map(|p| p.team);
                if att_uuid == victim_uuid {
                    // Do NOT overwrite last_attacker on self-hits!
                    return Flow::Continue;
                }
                if att_team.is_some() && att_team == vic_team {
                    event.cancelled = true;
                    return Flow::Cancel;
                }
                let tick = state.tick;
                state.last_attacker.insert(victim_uuid, (Attacker::Player(att_uuid), tick));
                state.last_human_assist.insert(victim_uuid, (att_uuid, tick));
            }
        }
        Flow::Continue
    }

    fn living_incoming_damage(
        &self,
        _host: &mut dyn mod_api::LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        let Some(mut state) = try_lock_state() else {
            return Flow::Continue;
        };
        let eid = event.entity as u32;
        if state.npc_kind(eid).is_some() || state.showcase_entity_ids.contains(&eid) {
            event.cancelled = true;
            return Flow::Cancel;
        }

        // Resolve attacker via projectile map (`direct`) first, then `causing`!
        let mut resolved_att: Option<Attacker> = None;
        if event.source.direct > 0 {
            if let Some(&(a, _)) = state.projectile_owner.get(&(event.source.direct as u32)) {
                resolved_att = Some(a);
            }
        }
        if resolved_att.is_none() && event.source.causing > 0 {
            let cid = event.source.causing as u32;
            if let Some(&u) = state.entity_id_to_uuid.get(&cid) {
                resolved_att = Some(Attacker::Player(u));
            } else if let Some(bi) = state.bots.iter().position(|b| b.entity_id == Some(cid)) {
                resolved_att = Some(Attacker::Bot(bi));
            }
        }

        let dmg_type = event.source.damage_type;
        let is_explosive = is_explosive_damage(dmg_type);
        let is_arrow = dmg_type == "minecraft:arrow";
        let is_fireball_hit = matches!(dmg_type, "minecraft:fireball" | "minecraft:unattributed_fireball")
            || (is_explosive && event.source.position.is_some_and(|p| is_fireball_blast_near(&state, p)));

        if event.kind == "minecraft:mannequin" {
            if let Some(bot_idx) = state
                .bots
                .iter()
                .position(|b| b.entity_id == Some(eid) && !b.eliminated && b.respawn_ticks == 0)
            {
                if state.phase != GamePhase::Running {
                    event.cancelled = true;
                    return Flow::Cancel;
                }
                let bot_team = state.bots[bot_idx].team;
                if let Some(att) = resolved_att {
                    let att_team = resolve_attacker_team(&state, att);
                    // Friendly-fire immunity for arrows & melee ONLY; explosives DO damage teammates!
                    if !is_explosive && att != Attacker::Bot(bot_idx) && att_team == Some(bot_team) {
                        event.cancelled = true;
                        return Flow::Cancel;
                    }
                    if att != Attacker::Bot(bot_idx) && att_team != Some(bot_team) {
                        let tick = state.tick;
                        state.bots[bot_idx].last_attacker = Some((att, tick));
                        if let Attacker::Player(au) = att {
                            state.bots[bot_idx].prev_human_attacker = Some((au, tick));
                        }
                    }
                }
                if is_fireball_hit {
                    let reduced = (event.container.original() * 0.38).min(5.0);
                    event.container.set_new_damage(reduced);
                }
            }
            return Flow::Continue;
        }
        if event.kind != "minecraft:player" {
            return Flow::Continue;
        }
        let Some(&victim_uuid) = state.entity_id_to_uuid.get(&eid) else {
            return Flow::Continue;
        };
        let zone = state.zones.get(&victim_uuid).copied();
        match zone {
            Some(PlayerZone::Lobby) => {
                event.cancelled = true;
                Flow::Cancel
            }
            Some(PlayerZone::Bedwars) => {
                if state.phase != GamePhase::Running {
                    event.cancelled = true;
                    return Flow::Cancel;
                }
                let Some(vp) = state.players.get(&victim_uuid).cloned() else {
                    event.cancelled = true;
                    return Flow::Cancel;
                };
                if vp.eliminated || vp.respawn_ticks > 0 {
                    event.cancelled = true;
                    return Flow::Cancel;
                }
                if let Some(att) = resolved_att {
                    let att_team = resolve_attacker_team(&state, att);
                    // Arrows & melee protect teammates; explosives (fireball & TNT) do NOT!
                    if !is_explosive && att != Attacker::Player(victim_uuid) && att_team == Some(vp.team) {
                        event.cancelled = true;
                        return Flow::Cancel;
                    }
                    // Self-hit and teammate-hit must NEVER overwrite last_attacker (prevents kill stealing/erasing!).
                    if att != Attacker::Player(victim_uuid) && att_team != Some(vp.team) {
                        let tick = state.tick;
                        if let Some((Attacker::Player(prev_u), pt)) = state.last_attacker.get(&victim_uuid).copied() {
                            if matches!(att, Attacker::Bot(_)) {
                                state.last_human_assist.insert(victim_uuid, (prev_u, pt));
                            }
                        }
                        state.last_attacker.insert(victim_uuid, (att, tick));
                        if let Attacker::Player(au) = att {
                            state.last_human_assist.insert(victim_uuid, (au, tick));
                        }
                    }
                }
                let _ = is_arrow;
                if is_fireball_hit {
                    let reduced = (event.container.original() * 0.38).min(5.0);
                    event.container.set_new_damage(reduced);
                }
                if let Some(rc) = state.active_recalls.get_mut(&victim_uuid) {
                    rc.2 = true;
                }
                Flow::Continue
            }
            _ => Flow::Continue,
        }
    }

    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        let Some(mut state) = try_lock_state() else {
            return Flow::Continue;
        };
        if state.npc_kind(event.entity).is_some() || state.showcase_entity_ids.contains(&event.entity) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        let mut explicit_att: Option<Attacker> = None;
        if event.source.direct > 0 {
            if let Some(&(a, _)) = state.projectile_owner.get(&(event.source.direct as u32)) {
                explicit_att = Some(a);
            }
        }
        if explicit_att.is_none() && event.source.causing > 0 {
            let cid = event.source.causing as u32;
            if let Some(&u) = state.entity_id_to_uuid.get(&cid) {
                explicit_att = Some(Attacker::Player(u));
            } else if let Some(bi) = state.bots.iter().position(|b| b.entity_id == Some(cid)) {
                explicit_att = Some(Attacker::Bot(bi));
            }
        }
        if event.kind == "minecraft:mannequin" {
            if let Some(bot_idx) = state
                .bots
                .iter()
                .position(|b| b.entity_id == Some(event.entity) && !b.eliminated && b.respawn_ticks == 0)
            {
                let pos = state.bots[bot_idx].pos;
                ai::handle_bot_death(host, &mut state, bot_idx, pos, false, explicit_att);
            }
            return Flow::Continue;
        }
        if event.kind != "minecraft:player" {
            return Flow::Continue;
        }
        let Some(&victim_uuid) = state.entity_id_to_uuid.get(&event.entity) else {
            return Flow::Continue;
        };
        let zone = state.zones.get(&victim_uuid).copied();
        match zone {
            Some(PlayerZone::Lobby) => {
                let Some(p) = host.player(victim_uuid) else {
                    return Flow::Continue;
                };
                if p.dimension(host).map(|d| d.to_string()).as_deref() != Some(LOBBY_LEVEL) {
                    return Flow::Continue;
                }
                event.cancelled = true;
                if let Some(lv) = host.living(p.entity()) {
                    let _ = lv.set_health(host, 20.0);
                }
                let (sp, rot) = state.hub_config.spawn_pos();
                let _ = p.entity().teleport_to_level(host, LOBBY_LEVEL, sp, Some(rot));
                let _ = p.set_time(host, FIXED_DAY_TICKS, false);
                Flow::Cancel
            }
            Some(PlayerZone::Bedwars) => {
                let Some(p) = host.player(victim_uuid) else {
                    return Flow::Continue;
                };
                if p.dimension(host).map(|d| d.to_string()).as_deref() != Some(ARENA_LEVEL) {
                    return Flow::Continue;
                }
                event.cancelled = true;
                if state.phase == GamePhase::Running {
                    let reason = match event.source.damage_type {
                        "minecraft:fall" => "摔死了",
                        "minecraft:explosion" | "minecraft:player_explosion" => "被炸飞了",
                        "minecraft:fireball" | "minecraft:unattributed_fireball" => "被烈焰弹击中阵亡",
                        "minecraft:out_of_world" => "掉入了虚空",
                        "minecraft:arrow" => "被射中阵亡",
                        "minecraft:in_fire" | "minecraft:on_fire" | "minecraft:lava" => "被烧死了",
                        _ => "阵亡了",
                    };
                    game::handle_player_death(host, &mut state, victim_uuid, reason);
                } else {
                    if let Some(lv) = host.living(p.entity()) {
                        let _ = lv.set_health(host, 20.0);
                    }
                    let safe = if state.phase == GamePhase::Ending {
                        state.map_config.spectator_pos()
                    } else {
                        state.map_config.wait_pos()
                    };
                    let _ = p.entity().teleport_to_level(host, ARENA_LEVEL, safe, Some([0.0, 0.0]));
                }
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
        let mut state = lock_state();
        shop::handle_menu_click(host, &mut state, event.uuid, event.window, event.slot, event.button, event.mode);
    }

    fn menu_closed(&self, _host: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        let mut state = lock_state();
        if state
            .open_menus
            .get(&event.uuid)
            .is_some_and(|m| m.window == event.window)
        {
            state.open_menus.remove(&event.uuid);
        }
    }

    fn entity_interact(
        &self,
        host: HostSide<'_>,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        if event.dimension != LOBBY_LEVEL && event.dimension != ARENA_LEVEL {
            return None;
        }
        let mut state = lock_state();
        let mut kind = state.npc_kind(event.entity as u32);
        let player_opt = match host {
            HostSide::Server(ref sh) => sh.players().acting_player(),
            _ => None,
        };
        let player_pos = match (host, player_opt) {
            (HostSide::Server(sh), Some(p)) => p.entity().position(sh),
            _ => None,
        };
        // Fallback by 3D NPC podium proximity (<= 6.5 blocks!).
        if kind.is_none() && event.kind == "minecraft:villager" {
            if let Some(pos) = player_pos {
                if event.dimension == LOBBY_LEVEL {
                    let mut best: Option<(f64, NpcKind)> = None;
                    for npc in &state.hub_config.npcs {
                        let d2 = (pos[0] - npc.pos[0]).powi(2)
                            + (pos[1] - npc.pos[1]).powi(2)
                            + (pos[2] - npc.pos[2]).powi(2);
                        let nk = match npc.kind.as_str() {
                            "bedwars" => NpcKind::LobbyBedwars,
                            "survival" => NpcKind::LobbySurvival,
                            "maps" => NpcKind::LobbyMaps,
                            _ => continue,
                        };
                        if d2 <= 42.25 && best.is_none_or(|(b, _)| d2 < b) {
                            best = Some((d2, nk));
                        }
                    }
                    kind = best.map(|(_, k)| k);
                } else if event.dimension == ARENA_LEVEL {
                    let mut best: Option<(f64, NpcKind)> = None;
                    for team in state.map_config.enabled_teams() {
                        let Some(tc) = state.map_config.team(team) else {
                            continue;
                        };
                        let (ip, _) = tc.item_shop_pos();
                        let d_item = (pos[0] - ip[0]).powi(2)
                            + (pos[1] - ip[1]).powi(2)
                            + (pos[2] - ip[2]).powi(2);
                        if d_item <= 42.25 && best.is_none_or(|(b, _)| d_item < b) {
                            best = Some((d_item, NpcKind::BwItemShop));
                        }
                        let (up, _) = tc.upgrade_shop_pos();
                        let d_upg = (pos[0] - up[0]).powi(2)
                            + (pos[1] - up[1]).powi(2)
                            + (pos[2] - up[2]).powi(2);
                        if d_upg <= 42.25 && best.is_none_or(|(b, _)| d_upg < b) {
                            best = Some((d_upg, NpcKind::BwUpgradeShop));
                        }
                    }
                    kind = best.map(|(_, k)| k);
                }
            }
        }
        let kind = kind?;
        if let Some(player) = player_opt {
            let uuid = player.uuid();
            match kind {
                NpcKind::LobbyBedwars => state.pending_actions.push(PendingAction::OpenMenu(uuid, MenuKind::BedwarsMapSelector)),
                NpcKind::LobbySurvival => state.pending_actions.push(PendingAction::GoToSurvival(uuid)),
                NpcKind::LobbyMaps => state.pending_actions.push(PendingAction::OpenMenu(uuid, MenuKind::BedwarsMapSelector)),
                NpcKind::BwItemShop => {
                    if is_player_alive_in_match(&state, uuid) {
                        state.pending_actions.push(PendingAction::OpenMenu(uuid, MenuKind::ItemShop(ShopTab::Blocks)));
                    }
                }
                NpcKind::BwUpgradeShop => {
                    if is_player_alive_in_match(&state, uuid) {
                        state.pending_actions.push(PendingAction::OpenMenu(uuid, MenuKind::UpgradeShop));
                    }
                }
            }
        }
        Some(InteractionResult::Success)
    }

    fn right_click_item(
        &self,
        host: HostSide<'_>,
        event: &mut RightClickItemEvent<'_>,
    ) -> Flow {
        let HostSide::Server(ref sh) = host else {
            return Flow::Continue;
        };
        let item_id = event.click.stack.item().id(&**sh);
        let uuid = event.click.player;
        let mut state = lock_state();
        let zone = state.zones.get(&uuid).copied();
        match (zone, item_id.as_str()) {
            (Some(PlayerZone::Lobby), "minecraft:compass") => {
                state.pending_actions.push(PendingAction::OpenMenu(uuid, MenuKind::HubSelector));
                *event.cancellation_result = InteractionResult::Success;
                Flow::Cancel
            }
            (Some(PlayerZone::Lobby), "minecraft:red_bed") => {
                state.pending_actions.push(PendingAction::OpenMenu(uuid, MenuKind::BedwarsMapSelector));
                *event.cancellation_result = InteractionResult::Success;
                Flow::Cancel
            }
            (Some(PlayerZone::Lobby), "minecraft:grass_block") => {
                state.pending_actions.push(PendingAction::GoToSurvival(uuid));
                *event.cancellation_result = InteractionResult::Success;
                Flow::Cancel
            }
            (Some(PlayerZone::Bedwars), "minecraft:white_wool") if state.phase == GamePhase::Waiting => {
                state.pending_actions.push(PendingAction::OpenMenu(uuid, MenuKind::TeamSelector));
                *event.cancellation_result = InteractionResult::Success;
                Flow::Cancel
            }
            (Some(PlayerZone::Bedwars), "minecraft:nether_star") if state.phase == GamePhase::Waiting => {
                state.pending_actions.push(PendingAction::StartMatch(uuid));
                *event.cancellation_result = InteractionResult::Success;
                Flow::Cancel
            }
            (Some(PlayerZone::Bedwars), "minecraft:compass") if state.phase == GamePhase::Waiting => {
                state.pending_actions.push(PendingAction::GoToHub(uuid));
                *event.cancellation_result = InteractionResult::Success;
                Flow::Cancel
            }
            (Some(PlayerZone::Bedwars), "minecraft:fire_charge") if is_player_alive_in_match(&state, uuid) => {
                state.pending_actions.push(PendingAction::UseFireball(uuid));
                *event.cancellation_result = InteractionResult::Success;
                Flow::Cancel
            }
            (Some(PlayerZone::Bedwars), "minecraft:egg") if is_player_alive_in_match(&state, uuid) => {
                if keys::has_custom_tag(&**sh, &event.click.stack, keys::TAG_BRIDGE_EGG) {
                    state.pending_actions.push(PendingAction::UseBridgeEgg(uuid));
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                Flow::Continue
            }
            (Some(PlayerZone::Bedwars), "minecraft:blaze_rod") if is_player_alive_in_match(&state, uuid) => {
                if keys::has_custom_tag(&**sh, &event.click.stack, keys::TAG_RESCUE_PLATFORM) {
                    state.pending_actions.push(PendingAction::UseRescuePlatform(uuid));
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                Flow::Continue
            }
            (Some(PlayerZone::Bedwars), "minecraft:paper") if is_player_alive_in_match(&state, uuid) => {
                if keys::has_custom_tag(&**sh, &event.click.stack, keys::TAG_RETURN_SCROLL) {
                    state.pending_actions.push(PendingAction::UseReturnScroll(uuid));
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                Flow::Continue
            }
            _ => Flow::Continue,
        }
    }

    fn right_click_block(
        &self,
        host: HostSide<'_>,
        event: &mut RightClickBlockEvent<'_>,
    ) -> Flow {
        let HostSide::Server(sh) = host else {
            return Flow::Continue;
        };
        let uuid = event.click.player;
        let clicked_pos = event.click.pos;
        let mut state = lock_state();
        let zone = state.zones.get(&uuid).copied();

        if zone == Some(PlayerZone::Lobby) {
            if let Some(stack) = event.click.stack {
                match stack.item().id(&*sh).as_str() {
                    "minecraft:compass" => state.pending_actions.push(PendingAction::OpenMenu(uuid, MenuKind::HubSelector)),
                    "minecraft:red_bed" => state.pending_actions.push(PendingAction::OpenMenu(uuid, MenuKind::BedwarsMapSelector)),
                    "minecraft:grass_block" => state.pending_actions.push(PendingAction::GoToSurvival(uuid)),
                    _ => {}
                }
                event.cancelled = true;
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if let Some(lvl) = storage::find_level(&*sh, LOBBY_LEVEL) {
                if let Some(bk) = lvl.block(&*sh, clicked_pos) {
                    let bid = bk.id(&*sh);
                    if is_lobby_interactive_block(&bid) {
                        event.cancelled = true;
                        *event.cancellation_result = InteractionResult::Fail;
                        return Flow::Cancel;
                    }
                }
            }
            return Flow::Continue;
        }

        if zone == Some(PlayerZone::Bedwars) {
            let block_id_opt = storage::find_level(&*sh, ARENA_LEVEL)
                .and_then(|lvl| lvl.block(&*sh, clicked_pos))
                .map(|bk| bk.id(&*sh));

            // Block nighttime bed sleeping in BedWars Arena!
            if block_id_opt.as_deref().is_some_and(|b| b.ends_with("_bed")) {
                event.cancelled = true;
                *event.cancellation_result = InteractionResult::Fail;
                return Flow::Cancel;
            }

            // Lock non-own-team storage containers (including decorative chests/barrels/hoppers/furnaces!).
            if let Some(ref bid) = block_id_opt {
                if is_protected_container_block(bid) {
                    if state.phase != GamePhase::Running || !is_player_alive_in_match(&state, uuid) {
                        event.cancelled = true;
                        *event.cancellation_result = InteractionResult::Fail;
                        return Flow::Cancel;
                    }
                    if let Some(owner_team) = state.team_of_chest(clicked_pos) {
                        let my_team = state.players.get(&uuid).map(|p| p.team);
                        if my_team != Some(owner_team) {
                            event.cancelled = true;
                            *event.cancellation_result = InteractionResult::Fail;
                            if let Some(p) = sh.player(uuid) {
                                let _ = p.action_bar(sh, keys::bold("这是敌方队伍箱子，不能打开！", "red"));
                            }
                            return Flow::Cancel;
                        }
                    } else if !state.placed_blocks.contains(&clicked_pos) {
                        // Lock decorative map containers (not team chest, not player-placed).
                        event.cancelled = true;
                        *event.cancellation_result = InteractionResult::Fail;
                        return Flow::Cancel;
                    }
                }
            }

            let Some(stack) = event.click.stack else {
                return Flow::Continue;
            };
            let item_id = stack.item().id(&*sh);
            if state.phase != GamePhase::Running {
                if state.phase == GamePhase::Waiting {
                    match item_id.as_str() {
                        "minecraft:white_wool" => state.pending_actions.push(PendingAction::OpenMenu(uuid, MenuKind::TeamSelector)),
                        "minecraft:nether_star" => state.pending_actions.push(PendingAction::StartMatch(uuid)),
                        "minecraft:compass" => state.pending_actions.push(PendingAction::GoToHub(uuid)),
                        _ => {}
                    }
                }
                event.cancelled = true;
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if !is_player_alive_in_match(&state, uuid) {
                event.cancelled = true;
                return Flow::Cancel;
            }
            // Block lava bucket pouring inside BedWars Arena (prevents permanent cobble/obsidian griefing!).
            if item_id == "minecraft:lava_bucket" {
                event.cancelled = true;
                *event.cancellation_result = InteractionResult::Fail;
                if let Some(p) = sh.player(uuid) {
                    let _ = p.action_bar(sh, keys::colored("起床战争禁用岩浆桶！", "red"));
                }
                return Flow::Cancel;
            }
            // Track poured water buckets (with X/Z bounds + waterloggable check) & protect landscape water!
            if item_id == "minecraft:water_bucket" {
                let adj = [
                    clicked_pos[0] + event.click.hit.face[0],
                    clicked_pos[1] + event.click.hit.face[1],
                    clicked_pos[2] + event.click.hit.face[2],
                ];
                let min_y = state.map_config.void_y as i32 + 1;
                let max_y = state.map_config.build_bounds.max[1].max(state.map_config.waiting_box.pos[1] - 2);
                let (bmin, bmax) = (state.map_config.build_bounds.min, state.map_config.build_bounds.max);
                if adj[0] < bmin[0] - 8
                    || adj[0] > bmax[0] + 8
                    || adj[2] < bmin[2] - 8
                    || adj[2] > bmax[2] + 8
                    || adj[1] < min_y
                    || adj[1] > max_y
                    || arena::is_protected_build_cell(&state, adj)
                {
                    event.cancelled = true;
                    *event.cancellation_result = InteractionResult::Fail;
                    return Flow::Cancel;
                }
                state.placed_water_blocks.insert(adj);
                if !state.original_water_blocks.contains(&clicked_pos) {
                    if let Some(ref bid) = block_id_opt {
                        if bid.ends_with("_slab")
                            || bid.ends_with("_stairs")
                            || bid.ends_with("_fence")
                            || bid.ends_with("_wall")
                            || bid.ends_with("_trapdoor")
                            || bid.ends_with("_sign")
                            || matches!(bid.as_str(), "minecraft:iron_bars" | "minecraft:chain" | "minecraft:ladder")
                        {
                            state.placed_water_blocks.insert(clicked_pos);
                        }
                    }
                }
                return Flow::Continue;
            }
            if item_id == "minecraft:bucket" && state.original_water_blocks.contains(&clicked_pos) {
                event.cancelled = true;
                *event.cancellation_result = InteractionResult::Fail;
                return Flow::Cancel;
            }
            if item_id == "minecraft:egg" && keys::has_custom_tag(&*sh, &stack, keys::TAG_BRIDGE_EGG) {
                state.pending_actions.push(PendingAction::UseBridgeEgg(uuid));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if item_id == "minecraft:fire_charge" {
                state.pending_actions.push(PendingAction::UseFireball(uuid));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if item_id == "minecraft:blaze_rod" && keys::has_custom_tag(&*sh, &stack, keys::TAG_RESCUE_PLATFORM) {
                state.pending_actions.push(PendingAction::UseRescuePlatform(uuid));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if item_id == "minecraft:paper" && keys::has_custom_tag(&*sh, &stack, keys::TAG_RETURN_SCROLL) {
                state.pending_actions.push(PendingAction::UseReturnScroll(uuid));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }

    fn item_toss(&self, host: &mut dyn ServerHost, event: &mut ItemTossEvent) -> Flow {
        let state = lock_state();
        if state.zones.get(&event.player) == Some(&PlayerZone::Lobby) {
            let _ = event.item.return_on_cancel(host);
            event.cancelled = true;
            return Flow::Cancel;
        }
        if state.zones.get(&event.player) == Some(&PlayerZone::Bedwars)
            && !is_player_alive_in_match(&state, event.player)
        {
            let _ = event.item.return_on_cancel(host);
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }
}
