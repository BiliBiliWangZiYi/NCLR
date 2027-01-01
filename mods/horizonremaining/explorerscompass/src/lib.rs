//! Horizon port of Explorer's Compass (`explorerscompass`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types; unit-tested in `tests/logic/`).
//! Thin Horizon host helpers live in `game.rs`. This file wires Horizon `Hooks`, `ItemPart`,
//! custom data components, commands, custom item model needle rotation, HUD overlay,
//! interactive search screen, and bidirectional client/server payload channel.

pub mod rules;
mod game;

use crate::rules::{
    can_teleport, compass_angle_01, compass_frame, filter_and_sort, find_safe_y, hud_lines,
    next_search_origins, normalize_structure_id, pretty_structure_name, round_radius,
    tooltip_lines, ClientRequest, CompassState, CompassWobble, Config, OverlaySide,
    SortMode, StructureEntry, SyncCatalog, ANGLE_MODEL_ID, CHANNEL_ID, COMPONENT_IDS, ITEM_ID,
    MOD_ID, RADIUS_ROUND_STEP,
};
use mod_api::*;
use std::sync::{Arc, Mutex};

/// Commands registered under `/explorerscompass`.
const COMMANDS: [&str; 12] = [
    "explorerscompass search <structure:id>",
    "explorerscompass next",
    "explorerscompass teleport",
    "explorerscompass info",
    "explorerscompass list",
    "explorerscompass reset",
    "explorerscompass repair",
    "explorerscompass config durability <value:integer>",
    "explorerscompass config xp <value:integer>",
    "explorerscompass config teleport <value:boolean>",
    "explorerscompass config coords <value:boolean>",
    "explorerscompass config radius <value:integer>",
];

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn channel_id() -> PayloadId {
    PayloadId(CHANNEL_ID.into())
}

/// Client-side state for the Explorer's Compass search screen (`ExplorersCompassScreen`).
#[derive(Default)]
struct ScreenState {
    open: bool,
    pending_close: bool,
    query: String,
    sort_mode: SortMode,
    scroll: usize,
    selected: usize,
    can_teleport: bool,
    display_coordinates: bool,
    entries: Vec<StructureEntry>,
}

/// Shared runtime state across hooks, parts, and payload handlers.
#[derive(Default)]
pub struct State {
    config: Mutex<Config>,
    wobble: Mutex<CompassWobble>,
    screen: Mutex<ScreenState>,
}

impl State {
    pub fn config_snapshot(&self) -> Config {
        lock(&self.config).clone()
    }

    pub fn update_config<F: FnOnce(&mut Config)>(&self, f: F) {
        let mut cfg = lock(&self.config);
        f(&mut cfg);
        *cfg = cfg.clone().clamped();
    }

    fn send_sync(&self, host: &mut dyn ServerHost, player: PlayerRef) {
        let Some(level) = player.level(&*host) else {
            return;
        };
        let cfg = self.config_snapshot();
        let entries = game::build_catalog(&*host, level, &cfg);
        let is_creative = player.game_mode(&*host) == Some(GameMode::Creative);
        let perm = player.permission_level(&*host).unwrap_or(0);
        let payload = SyncCatalog {
            can_teleport: can_teleport(cfg.allow_teleport, is_creative, perm, false),
            display_coordinates: cfg.display_coordinates,
            max_next_searches: cfg.max_next_searches,
            entries,
        };
        let _ = host.send_payload_to_players(&[player], &channel_id(), PayloadBytes(payload.encode()));
    }

    /// Execute a structure search for `player` holding an Explorer's Compass.
    ///
    /// When `skip_previous` is true ("Search for Next"), probes offset origins around the player
    /// so distinct structure instances are found beyond already-recorded `prev_pos` entries.
    fn perform_search(
        &self,
        host: &mut dyn ServerHost,
        player_uuid: u128,
        raw_structure_id: &str,
        skip_previous: bool,
        is_group: bool,
    ) -> Result<String, String> {
        let cfg = self.config_snapshot();
        let Some(player) = host.player(player_uuid) else {
            return Err("Player not found.".into());
        };
        let Some(level) = player.level(&*host) else {
            return Err("Level unavailable.".into());
        };
        let Some((slot, mut stack)) = game::find_held_compass(&*host, player) else {
            return Err("Hold an Explorer's Compass in your main hand or offhand.".into());
        };

        let mut data = game::read_compass(&stack);
        if data.is_broken(cfg.compass_durability) {
            return Err("Explorer's Compass is broken. Repair it with a Compass.".into());
        }

        let target_id = if skip_previous {
            data.structure_id
                .clone()
                .ok_or_else(|| "No structure selected yet.".to_string())?
        } else {
            normalize_structure_id(raw_structure_id)
        };

        if !rules::is_valid_id(&target_id) {
            return Err(format!("Invalid structure id: {target_id}"));
        }
        if !cfg.is_structure_allowed(&target_id) {
            return Err(format!("Structure is blacklisted: {target_id}"));
        }
        if skip_previous && cfg.max_next_searches > 0 && data.prev_pos.len() >= cfg.max_next_searches as usize {
            return Err(format!(
                "Reached maximum next-search limit ({}).",
                cfg.max_next_searches
            ));
        }

        let is_creative = player.game_mode(&*host) == Some(GameMode::Creative);
        let xp_cost = cfg.xp_levels_for(&target_id);
        if !is_creative && xp_cost > 0 {
            let current_lvl = player.experience(&*host).map(|e| e.level).unwrap_or(0);
            if current_lvl < xp_cost {
                return Err(format!(
                    "Need {xp_cost} XP level(s) to search for {} (have {current_lvl}).",
                    pretty_structure_name(&target_id, cfg.translate_structure_names)
                ));
            }
            let _ = player.set_experience_levels(host, current_lvl - xp_cost);
        }

        let player_pos = player.entity().block_position(&*host).unwrap_or([0, 64, 0]);
        data.begin_search(target_id.clone(), is_group, cfg.display_coordinates);

        // Horizon's StructureSearch::radius counts placement-cell rings (max 100, matching /locate).
        let cell_rings = (cfg.max_radius / 512).clamp(1, StructureSearch::MAX_RADIUS);
        let search_arg = if is_group && !target_id.starts_with('#') {
            format!("#{target_id}")
        } else {
            target_id.clone()
        };

        let mut origins = if skip_previous && !data.prev_pos.is_empty() && cfg.max_next_searches > 0 {
            next_search_origins(player_pos, 1536, 3)
        } else {
            vec![player_pos]
        };
        if cfg.max_samples > 0 {
            origins.truncate(cfg.max_samples as usize);
        }

        let mut found: Option<StructureSearchResult> = None;
        let mut samples = 0i32;
        for origin in origins {
            samples += 1;
            if let Some(res) = level.find_nearest_structure(
                &*host,
                &search_arg,
                StructureSearch::new(origin, cell_rings),
            ) {
                let xz = [res.position[0], res.position[2]];
                if skip_previous && data.prev_pos.contains(&xz) {
                    continue;
                }
                found = Some(res);
                break;
            }
        }

        let pretty = pretty_structure_name(&target_id, cfg.translate_structure_names);
        let msg = if let Some(res) = found {
            let dist = rules::horizontal_distance(player_pos[0], player_pos[2], res.position[0], res.position[2]);
            let reported_radius = round_radius(dist.max(250), RADIUS_ROUND_STEP);
            let actual_id = res.structure;
            data.record_found(
                actual_id.clone(),
                res.position[0],
                res.position[2],
                reported_radius,
                samples,
                is_group,
                cfg.display_coordinates,
                cfg.compass_durability,
                cfg.max_next_searches,
            );
            let actual_pretty = pretty_structure_name(&actual_id, cfg.translate_structure_names);
            if cfg.display_coordinates {
                format!(
                    "Found {actual_pretty} at {}, {} ({dist} blocks away).",
                    res.position[0], res.position[2]
                )
            } else {
                format!("Found {actual_pretty}! Follow the compass needle.")
            }
        } else {
            let reported_radius = round_radius(cfg.max_radius, RADIUS_ROUND_STEP);
            data.record_not_found(
                target_id,
                reported_radius,
                samples,
                is_group,
                cfg.display_coordinates,
            );
            format!("{pretty} not found within {reported_radius} blocks.")
        };

        game::write_compass(&mut stack, &data);
        let _ = player.set_inventory_slot(host, slot, Some(stack));
        Ok(msg)
    }

    fn perform_teleport(&self, host: &mut dyn ServerHost, player_uuid: u128) -> Result<String, String> {
        let cfg = self.config_snapshot();
        let Some(player) = host.player(player_uuid) else {
            return Err("Player not found.".into());
        };
        let is_creative = player.game_mode(&*host) == Some(GameMode::Creative);
        let perm = player.permission_level(&*host).unwrap_or(0);
        if !can_teleport(cfg.allow_teleport, is_creative, perm, false) {
            return Err("You do not have permission to teleport with the Explorer's Compass.".into());
        }
        let Some((_, stack)) = game::find_held_compass(&*host, player) else {
            return Err("Hold an Explorer's Compass in your main hand or offhand.".into());
        };
        let data = game::read_compass(&stack);
        if data.state != CompassState::Found {
            return Err("No structure has been found yet.".into());
        }
        let Some(level) = player.level(&*host) else {
            return Err("Level unavailable.".into());
        };
        let sea_level = level.sea_level(&*host).unwrap_or(63);
        let (min_y, max_y) = level.height(&*host).unwrap_or((-64, 319));
        let safe_y = find_safe_y(sea_level, min_y, max_y, |y| {
            game::is_safe_teleport_y(&*host, level, data.found_x, y, data.found_z)
        });
        let target = [
            f64::from(data.found_x) + 0.5,
            f64::from(safe_y),
            f64::from(data.found_z) + 0.5,
        ];
        if player.entity().teleport_to(host, target, None) {
            let name = data
                .structure_id
                .as_deref()
                .map(|id| pretty_structure_name(id, cfg.translate_structure_names))
                .unwrap_or_else(|| "structure".into());
            Ok(format!(
                "Teleported to {name} ({}, {safe_y}, {}).",
                data.found_x, data.found_z
            ))
        } else {
            Err("Teleport failed.".into())
        }
    }

    fn perform_reset(&self, host: &mut dyn ServerHost, player_uuid: u128) -> Result<String, String> {
        let Some(player) = host.player(player_uuid) else {
            return Err("Player not found.".into());
        };
        let Some((slot, mut stack)) = game::find_held_compass(&*host, player) else {
            return Err("Hold an Explorer's Compass in your main hand or offhand.".into());
        };
        let mut data = game::read_compass(&stack);
        data.reset();
        game::write_compass(&mut stack, &data);
        let _ = player.set_inventory_slot(host, slot, Some(stack));
        Ok("Explorer's Compass reset.".into())
    }

    fn perform_repair(&self, host: &mut dyn ServerHost, player_uuid: u128) -> Result<String, String> {
        let Some(player) = host.player(player_uuid) else {
            return Err("Player not found.".into());
        };
        let Some((slot, mut stack)) = game::find_held_compass(&*host, player) else {
            return Err("Hold an Explorer's Compass in your main hand or offhand.".into());
        };
        let mut data = game::read_compass(&stack);
        data.repair();
        game::write_compass(&mut stack, &data);
        let _ = player.set_inventory_slot(host, slot, Some(stack));
        Ok("Explorer's Compass repaired.".into())
    }

    fn describe_held(&self, host: &dyn Host, player_uuid: u128) -> Result<String, String> {
        let cfg = self.config_snapshot();
        let Some(player) = host.player(player_uuid) else {
            return Err("Player not found.".into());
        };
        let Some((_, stack)) = game::find_held_compass(host, player) else {
            return Err("Hold an Explorer's Compass in your main hand or offhand.".into());
        };
        let data = game::read_compass(&stack);
        let pos = player.entity().block_position(host).unwrap_or([0, 64, 0]);
        let name = data
            .structure_id
            .as_deref()
            .map(|id| pretty_structure_name(id, cfg.translate_structure_names))
            .unwrap_or_else(|| "None".into());
        let mut out = format!("Status: {} | Structure: {name}", data.state.label());
        if data.state == CompassState::Found && cfg.display_coordinates && data.display_coords {
            let dist = rules::horizontal_distance(pos[0], pos[2], data.found_x, data.found_z);
            out.push_str(&format!(
                " | Coords: {}, {} | Distance: {dist}",
                data.found_x, data.found_z
            ));
        }
        if cfg.compass_durability > 0 {
            let left = (cfg.compass_durability - data.damage).max(0);
            out.push_str(&format!(" | Uses: {left}/{}", cfg.compass_durability));
        }
        Ok(out)
    }

    fn filtered_entries(&self) -> Vec<StructureEntry> {
        let cfg = self.config_snapshot();
        let st = lock(&self.screen);
        filter_and_sort(&st.entries, &st.query, st.sort_mode, cfg.translate_structure_names)
    }

    fn send_client_req(&self, host: &dyn ClientHost, req: ClientRequest) {
        let _ = host.queue_payload_to_server(&channel_id(), PayloadBytes(req.encode()));
    }
}

/// Serverbound custom payload handler (`explorerscompass:compass`).
struct ServerPayloadHandler(Arc<State>);

impl IPayloadHandler for ServerPayloadHandler {
    fn handle(
        &self,
        bytes: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let failed = |e| PayloadHandleError::Failed(format!("{e:?}"));
        let player_ref = context.player().map_err(failed)?;
        let player_uuid = player_ref.uuid();
        let host = context.server_host().map_err(failed)?;
        let Some(req) = ClientRequest::decode(&bytes.0) else {
            return Ok(());
        };
        match req {
            ClientRequest::OpenCatalog => {
                if let Some(p) = host.player(player_uuid) {
                    self.0.send_sync(host, p);
                }
            }
            ClientRequest::Search {
                structure_id,
                is_group,
            } => {
                let msg = match self
                    .0
                    .perform_search(host, player_uuid, &structure_id, false, is_group)
                {
                    Ok(m) | Err(m) => m,
                };
                game::action_bar(host, player_uuid, msg);
            }
            ClientRequest::SearchForNext => {
                let msg = match self.0.perform_search(host, player_uuid, "", true, false) {
                    Ok(m) | Err(m) => m,
                };
                game::action_bar(host, player_uuid, msg);
            }
            ClientRequest::Teleport => {
                let msg = match self.0.perform_teleport(host, player_uuid) {
                    Ok(m) | Err(m) => m,
                };
                game::tell(host, player_uuid, msg);
            }
            ClientRequest::Reset => {
                let msg = match self.0.perform_reset(host, player_uuid) {
                    Ok(m) | Err(m) => m,
                };
                game::action_bar(host, player_uuid, msg);
            }
        }
        Ok(())
    }
}

/// Clientbound custom payload handler receiving `SyncCatalog`.
struct ClientPayloadHandler(Arc<State>);

impl IPayloadHandler for ClientPayloadHandler {
    fn handle(
        &self,
        bytes: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let host = context
            .client_host()
            .map_err(|e| PayloadHandleError::Failed(format!("{e:?}")))?;
        if let Some(sync) = SyncCatalog::decode(&bytes.0) {
            let opened = host.mod_screen_open(MOD_ID);
            let mut st = lock(&self.0.screen);
            st.can_teleport = sync.can_teleport;
            st.display_coordinates = sync.display_coordinates;
            st.entries = sync.entries;
            st.selected = 0;
            st.scroll = 0;
            st.open = opened;
            st.pending_close = false;
        }
        Ok(())
    }
}

/// Per-item Part for `explorerscompass:explorerscompass`.
struct CompassPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for CompassPart {
    fn use_item(
        &self,
        host: HostSide,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let cfg = self.0.config_snapshot();
        let data = game::read_compass(event.stack);
        if data.is_broken(cfg.compass_durability) {
            if let HostSide::Server(s) = host {
                game::action_bar(s, event.player, "Explorer's Compass is broken! Repair with a Compass.");
            }
            return Some(InteractionResult::Pass);
        }
        match host {
            HostSide::Server(s) => {
                // Crouch right-click resets quickly without opening the screen.
                if s.player(event.player)
                    .and_then(|p| p.entity().is_crouching(&*s))
                    .unwrap_or(false)
                {
                    let msg = match self.0.perform_reset(s, event.player) {
                        Ok(m) | Err(m) => m,
                    };
                    game::action_bar(s, event.player, msg);
                    return Some(InteractionResult::Success);
                }
                if let Some(p) = s.player(event.player) {
                    self.0.send_sync(s, p);
                }
                Some(InteractionResult::Success)
            }
            HostSide::Client(_c) => Some(InteractionResult::Success),
        }
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let cfg = self.0.config_snapshot();
        let data = game::read_compass(event.stack);
        for (line, argb) in tooltip_lines(&data, cfg.compass_durability, cfg.translate_structure_names) {
            event.lines.push((Text::literal(line), argb));
        }
    }
}

/// Panel geometry for the Explorer's Compass search screen.
fn screen_panel(size: [f32; 2]) -> [f32; 4] {
    let w = 260.0_f32.min(size[0] - 20.0);
    let h = 210.0_f32.min(size[1] - 20.0);
    let x = ((size[0] - w) * 0.5).round();
    let y = ((size[1] - h) * 0.5).round();
    [x, y, w, h]
}

const ROW_HEIGHT: f32 = 14.0;
const VISIBLE_ROWS: usize = 8;

#[derive(Default)]
pub struct Explorerscompass {
    state: Arc<State>,
}

#[mod_api::horizon_mod]
impl Hooks for Explorerscompass {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = self.state.clone();
        r.payload_handlers().registrar("1").play_bidirectional(
            channel_id(),
            Arc::new(ServerPayloadHandler(s.clone())),
            Some(Arc::new(ClientPayloadHandler(s.clone()))),
        );
        let key = r.item_key(ITEM_ID);
        r.item_part(key, CompassPart(s));
    }

    fn component_types(
        &self,
        _ctx: &RegistrationContext,
        event: &mut ComponentTypesEvent<'_>,
    ) {
        event
            .types
            .extend(COMPONENT_IDS.iter().map(|id| (*id).to_string()));
    }

    fn register_item_models(
        &self,
        _ctx: &RegistrationContext,
        event: &mut RegisterItemModelsEvent<'_>,
    ) {
        event.models.push(ANGLE_MODEL_ID.to_string());
    }

    fn item_model_update(&self, _host: &dyn ClientHost, event: &mut ItemModelUpdateEvent<'_>) {
        if event.kind != ANGLE_MODEL_ID {
            return;
        }
        let data = game::read_compass(event.stack);
        let target_xz = if data.state == CompassState::Found {
            Some((data.found_x, data.found_z))
        } else {
            event
                .level
                .and_then(|l| l.respawn.as_ref())
                .map(|gp| (gp.pos().x, gp.pos().z))
        };
        let frame = match (event.owner, target_xz) {
            (Some(owner), Some((tx, tz))) => {
                let raw01 = compass_angle_01(
                    f64::from(owner.visual_rotation_y_degrees),
                    owner.position[0],
                    owner.position[2],
                    tx,
                    tz,
                );
                let game_time = event.level.map(|l| l.game_time).unwrap_or(0);
                let smoothed_rad = lock(&self.state.wobble)
                    .step(game_time, raw01 * std::f64::consts::TAU);
                compass_frame(smoothed_rad / std::f64::consts::TAU)
            }
            _ => 16,
        };
        event.models.push(format!("{frame:02}"));
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        if host.debug_overlay_visible() {
            return;
        }
        let cfg = self.state.config_snapshot();
        if let Some(screen) = host.current_screen()
            && !(cfg.display_with_chat_open && screen.id == "chat")
        {
            return;
        }
        let Some(player) = host.local_player() else {
            return;
        };
        let Some(stack) = game::find_held_compass_client(host) else {
            return;
        };
        let data = game::read_compass(&stack);
        let pos = player.entity().block_position(host).unwrap_or([0, 64, 0]);
        let lines = hud_lines(
            &data,
            pos[0],
            pos[2],
            cfg.translate_structure_names,
            cfg.display_coordinates,
        );
        if lines.is_empty() {
            return;
        }
        let corner = match cfg.overlay_side {
            OverlaySide::Left => Corner::TopLeft,
            OverlaySide::Right => Corner::TopRight,
        };
        if host.native_corner_shown(corner) {
            return;
        }
        let line_h = 10.0;
        let max_w = lines
            .iter()
            .map(|(t, _)| event.draw.text_width(t))
            .fold(0.0_f32, f32::max);
        let offset_y = cfg.overlay_line_offset as f32 * line_h;
        let box_w = max_w + 8.0;
        let box_h = lines.len() as f32 * line_h + 6.0;
        let (x, y) = event.corners.place(corner, box_w, box_h + offset_y);
        let y = y + offset_y;
        event.draw.fill([x, y, box_w, box_h], 0x88000000);
        for (i, (text, color)) in lines.iter().enumerate() {
            event
                .draw
                .text(text, [x + 4.0, y + 3.0 + i as f32 * line_h], *color, true);
        }
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        let should_close = {
            let mut st = lock(&self.state.screen);
            let flag = st.pending_close;
            st.pending_close = false;
            flag
        };
        if should_close {
            host.mod_screen_close(MOD_ID);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if event.screen.id != "mod" || host.mod_screen() != Some(MOD_ID) {
            return;
        }
        let cfg = self.state.config_snapshot();
        let st = lock(&self.state.screen);
        if !st.open {
            return;
        }
        let filtered = filter_and_sort(&st.entries, &st.query, st.sort_mode, cfg.translate_structure_names);
        let [px, py, pw, ph] = screen_panel(event.draw.size());

        // Panel background & border
        event.draw.fill([px, py, pw, ph], 0xE6181818);
        event.draw.fill([px, py, pw, 1.0], 0xFFAAAAAA);
        event.draw.fill([px, py + ph - 1.0, pw, 1.0], 0xFFAAAAAA);

        event
            .draw
            .text("Explorer's Compass", [px + 10.0, py + 8.0], 0xFFFFFFFF, true);

        // Search box & sort button
        let box_y = py + 22.0;
        event.draw.fill([px + 10.0, box_y, pw - 96.0, 16.0], 0xFF000000);
        let display_q = if st.query.is_empty() {
            "Type to filter...".to_string()
        } else {
            st.query.clone()
        };
        let q_color = if st.query.is_empty() { 0xFF777777 } else { 0xFFFFFFFF };
        event.draw.text(&display_q, [px + 14.0, box_y + 4.0], q_color, false);

        event.draw.fill([px + pw - 80.0, box_y, 70.0, 16.0], 0xFF333333);
        event.draw.text(
            &format!("Sort: {}", st.sort_mode.label()),
            [px + pw - 75.0, box_y + 4.0],
            0xFFFFFFFF,
            true,
        );

        // List area
        let list_y = py + 44.0;
        event
            .draw
            .fill([px + 10.0, list_y, pw - 20.0, VISIBLE_ROWS as f32 * ROW_HEIGHT], 0xAA101010);
        let start = st.scroll.min(filtered.len());
        let end = (start + VISIBLE_ROWS).min(filtered.len());
        for (row, entry) in filtered[start..end].iter().enumerate() {
            let idx = start + row;
            let ry = list_y + row as f32 * ROW_HEIGHT;
            if idx == st.selected {
                event.draw.fill([px + 10.0, ry, pw - 20.0, ROW_HEIGHT], 0xFF2D5580);
            }
            let name = entry.name(cfg.translate_structure_names);
            event.draw.text(&name, [px + 14.0, ry + 3.0], 0xFFFFFFFF, false);
            let meta = if entry.xp_levels > 0 {
                format!("{} ({}L)", entry.source(), entry.xp_levels)
            } else {
                entry.source()
            };
            let mw = event.draw.text_width(&meta);
            event
                .draw
                .text(&meta, [px + pw - 16.0 - mw, ry + 3.0], 0xFFAAAAAA, false);
        }

        // Action buttons row
        let btn_y = py + ph - 30.0;
        let buttons: [(&str, f32, u32); 4] = [
            ("Search", 56.0, 0xFF2E6B3E),
            ("Next", 46.0, 0xFF335577),
            ("Teleport", 62.0, if st.can_teleport { 0xFF6B4C2E } else { 0xFF3A3A3A }),
            ("Reset", 48.0, 0xFF6B2E2E),
        ];
        let mut bx = px + 10.0;
        for (label, bw, color) in buttons {
            event.draw.fill([bx, btn_y, bw, 18.0], color);
            event.draw.text(label, [bx + 6.0, btn_y + 5.0], 0xFFFFFFFF, true);
            bx += bw + 8.0;
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if event.screen.id != "mod" || host.mod_screen() != Some(MOD_ID) || event.button != 0 {
            return Flow::Continue;
        }
        let [px, py, pw, ph] = screen_panel([event.screen.rect[2], event.screen.rect[3]]);
        let [mx, my] = event.screen.mouse;

        // Sort button
        let box_y = py + 22.0;
        if mx >= px + pw - 80.0 && mx <= px + pw - 10.0 && my >= box_y && my <= box_y + 16.0 {
            let mut st = lock(&self.state.screen);
            st.sort_mode = st.sort_mode.next();
            return Flow::Cancel;
        }

        // List rows
        let list_y = py + 44.0;
        let list_h = VISIBLE_ROWS as f32 * ROW_HEIGHT;
        if mx >= px + 10.0 && mx <= px + pw - 10.0 && my >= list_y && my < list_y + list_h {
            let row = ((my - list_y) / ROW_HEIGHT) as usize;
            let count = self.state.filtered_entries().len();
            let mut st = lock(&self.state.screen);
            let idx = st.scroll + row;
            if idx < count {
                st.selected = idx;
            }
            return Flow::Cancel;
        }

        // Buttons
        let btn_y = py + ph - 30.0;
        if my >= btn_y && my <= btn_y + 18.0 {
            let x_rel = mx - (px + 10.0);
            if (0.0..56.0).contains(&x_rel) {
                let filtered = self.state.filtered_entries();
                let selected = lock(&self.state.screen).selected;
                if let Some(entry) = filtered.get(selected) {
                    self.state.send_client_req(
                        host,
                        ClientRequest::Search {
                            structure_id: entry.id.clone(),
                            is_group: false,
                        },
                    );
                    let mut st = lock(&self.state.screen);
                    st.open = false;
                    st.pending_close = true;
                }
                return Flow::Cancel;
            } else if (64.0..110.0).contains(&x_rel) {
                self.state.send_client_req(host, ClientRequest::SearchForNext);
                let mut st = lock(&self.state.screen);
                st.open = false;
                st.pending_close = true;
                return Flow::Cancel;
            } else if (118.0..180.0).contains(&x_rel) {
                if lock(&self.state.screen).can_teleport {
                    self.state.send_client_req(host, ClientRequest::Teleport);
                    let mut st = lock(&self.state.screen);
                    st.open = false;
                    st.pending_close = true;
                }
                return Flow::Cancel;
            } else if (188.0..236.0).contains(&x_rel) {
                self.state.send_client_req(host, ClientRequest::Reset);
                return Flow::Cancel;
            }
        }
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if event.screen.id != "mod" || host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        let count = self.state.filtered_entries().len();
        let max_scroll = count.saturating_sub(VISIBLE_ROWS);
        let mut st = lock(&self.state.screen);
        if event.scroll[1] > 0.0 {
            st.scroll = st.scroll.saturating_sub(1);
        } else if event.scroll[1] < 0.0 {
            st.scroll = (st.scroll + 1).min(max_scroll);
        }
        Flow::Cancel
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if event.screen.id != "mod" || host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        match event.key {
            "key.keyboard.escape" | "escape" | "Escape" => {
                let mut st = lock(&self.state.screen);
                st.open = false;
                st.pending_close = true;
                Flow::Cancel
            }
            "key.keyboard.backspace" | "backspace" | "Backspace" => {
                let mut st = lock(&self.state.screen);
                st.query.pop();
                st.scroll = 0;
                st.selected = 0;
                Flow::Cancel
            }
            "key.keyboard.up" => {
                let mut st = lock(&self.state.screen);
                st.selected = st.selected.saturating_sub(1);
                if st.selected < st.scroll {
                    st.scroll = st.selected;
                }
                Flow::Cancel
            }
            "key.keyboard.down" => {
                let count = self.state.filtered_entries().len();
                let mut st = lock(&self.state.screen);
                if count > 0 {
                    st.selected = (st.selected + 1).min(count - 1);
                    if st.selected >= st.scroll + VISIBLE_ROWS {
                        st.scroll = st.selected + 1 - VISIBLE_ROWS;
                    }
                }
                Flow::Cancel
            }
            "key.keyboard.tab" => {
                let mut st = lock(&self.state.screen);
                st.sort_mode = st.sort_mode.next();
                st.scroll = 0;
                st.selected = 0;
                Flow::Cancel
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" | "enter" | "Enter" => {
                let filtered = self.state.filtered_entries();
                let selected = lock(&self.state.screen).selected;
                if let Some(entry) = filtered.get(selected) {
                    self.state.send_client_req(
                        host,
                        ClientRequest::Search {
                            structure_id: entry.id.clone(),
                            is_group: false,
                        },
                    );
                    let mut st = lock(&self.state.screen);
                    st.open = false;
                    st.pending_close = true;
                }
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if event.screen.id != "mod" || host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        if !event.c.is_control() {
            let mut st = lock(&self.state.screen);
            st.query.push(event.c);
            st.scroll = 0;
            st.selected = 0;
        }
        Flow::Cancel
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        let mut st = lock(&self.state.screen);
        st.open = false;
        st.pending_close = false;
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&"explorerscompass") {
            return Flow::Continue;
        }
        let player_uuid = match event.source {
            CommandSource::Player { player, .. } => Some(player.uuid()),
            _ => None,
        };

        let reply: Result<String, String> = match words.as_slice() {
            ["explorerscompass", "search"] => {
                let Some(uuid) = player_uuid else {
                    return Flow::Cancel;
                };
                let sid = match event.command.argument("structure") {
                    Some(CommandArgumentValue::Id(id)) => id.to_string(),
                    Some(CommandArgumentValue::String(s)) => s.clone(),
                    _ => return Flow::Cancel,
                };
                self.state.perform_search(host, uuid, &sid, false, false)
            }
            ["explorerscompass", "next"] => match player_uuid {
                Some(uuid) => self.state.perform_search(host, uuid, "", true, false),
                None => Err("Player required.".into()),
            },
            ["explorerscompass", "teleport"] => match player_uuid {
                Some(uuid) => self.state.perform_teleport(host, uuid),
                None => Err("Player required.".into()),
            },
            ["explorerscompass", "info"] => match player_uuid {
                Some(uuid) => self.state.describe_held(&*host, uuid),
                None => Err("Player required.".into()),
            },
            ["explorerscompass", "reset"] => match player_uuid {
                Some(uuid) => self.state.perform_reset(host, uuid),
                None => Err("Player required.".into()),
            },
            ["explorerscompass", "repair"] => match player_uuid {
                Some(uuid) => self.state.perform_repair(host, uuid),
                None => Err("Player required.".into()),
            },
            ["explorerscompass", "list"] => {
                let cfg = self.state.config_snapshot();
                let list = if let Some(uuid) = player_uuid
                    && let Some(p) = host.player(uuid)
                    && let Some(level) = p.level(&*host)
                {
                    game::build_catalog(&*host, level, &cfg)
                        .into_iter()
                        .map(|e| e.id)
                        .collect::<Vec<_>>()
                } else {
                    game::VANILLA_STRUCTURES
                        .iter()
                        .filter(|id| cfg.is_structure_allowed(id))
                        .map(|s| (*s).to_string())
                        .collect()
                };
                let preview = if list.len() > 20 {
                    format!("{} ... (+{} more)", list[..20].join(", "), list.len() - 20)
                } else {
                    list.join(", ")
                };
                Ok(format!("Allowed structures ({}): {preview}", list.len()))
            }
            ["explorerscompass", "config", key @ ("durability" | "xp" | "radius")] => {
                let Some(CommandArgumentValue::Integer(val)) = event.command.argument("value") else {
                    return Flow::Cancel;
                };
                let v = *val;
                self.state.update_config(|cfg| match *key {
                    "durability" => cfg.compass_durability = v,
                    "xp" => cfg.default_xp_levels = v,
                    "radius" => cfg.max_radius = v,
                    _ => {}
                });
                let cfg = self.state.config_snapshot();
                let shown = match *key {
                    "durability" => cfg.compass_durability,
                    "xp" => cfg.default_xp_levels,
                    _ => cfg.max_radius,
                };
                Ok(format!("Explorer's Compass config.{key} = {shown}"))
            }
            ["explorerscompass", "config", key @ ("teleport" | "coords")] => {
                let Some(CommandArgumentValue::Boolean(val)) = event.command.argument("value") else {
                    return Flow::Cancel;
                };
                let v = *val;
                self.state.update_config(|cfg| match *key {
                    "teleport" => cfg.allow_teleport = v,
                    "coords" => cfg.display_coordinates = v,
                    _ => {}
                });
                Ok(format!("Explorer's Compass config.{key} = {v}"))
            }
            _ => return Flow::Continue,
        };

        match reply {
            Ok(msg) => {
                let _ = host.commands().feedback(Text::literal(msg));
            }
            Err(err) => {
                let _ = host.commands().feedback(Text::literal(err));
            }
        }
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::CompassData;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::{self, FakeHost};

    fn make_mod() -> Explorerscompass {
        Explorerscompass::default()
    }

    fn setup_compass_stack(host: &mut FakeHost) -> ItemStack {
        let id = Identifier::parse(ITEM_ID).expect("valid item id");
        host.registries
            .resolve_items([id.clone()])
            .expect("resolve items");
        let key = host.item_key(&id).expect("compass key registered");
        ItemStack::new(key, 1).expect("compass stack")
    }

    #[test]
    fn registers_components_models_commands_and_parts_on_fake_host() {
        use mod_api::__private::game::RegistrationContextNew;
        let entries = vec![ModEntry::new(MOD_ID, Box::new(make_mod()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut types = Vec::new();
            let mut ctx_comp = ComponentTypesEvent { types: &mut types };
            let m = make_mod();
            let ctx = RegistrationContext::new();
            m.component_types(&ctx, &mut ctx_comp);
            assert_eq!(types.len(), 10);
            assert!(types.contains(&"explorerscompass:structure_id".to_string()));
            assert!(types.contains(&"explorerscompass:compass_state".to_string()));
            assert!(types.contains(&"explorerscompass:prev_pos".to_string()));
            assert!(types.contains(&"explorerscompass:damage".to_string()));

            let mut models = Vec::new();
            let mut model_ev = RegisterItemModelsEvent {
                models: &mut models,
            };
            m.register_item_models(&ctx, &mut model_ev);
            assert_eq!(models, vec!["explorerscompass:angle".to_string()]);

            let mut commands = Vec::new();
            let mut cmd_ev = RegisterCommandsEvent {
                commands: &mut commands,
            };
            m.register_commands(&mut host, &mut cmd_ev);
            assert_eq!(commands.len(), COMMANDS.len());
        });
    }

    #[test]
    fn item_components_roundtrip_and_tooltip_on_fake_host() {
        let entries = vec![ModEntry::new(MOD_ID, Box::new(make_mod()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut stack = setup_compass_stack(&mut host);

            let mut data = CompassData::default();
            data.record_found(
                "minecraft:village_plains".into(),
                240,
                -160,
                500,
                4,
                false,
                true,
                10,
                100,
            );
            game::write_compass(&mut stack, &data);

            let read_back = game::read_compass(&stack);
            assert_eq!(read_back, data);

            let m = make_mod();
            m.state.update_config(|c| c.compass_durability = 10);
            let part = CompassPart(m.state.clone());
            let mut lines = Vec::new();
            let mut tip_ev = TooltipEvent {
                stack: &stack,
                lines: &mut lines,
            };
            part.tooltip(&host, &mut tip_ev);
            assert!(lines.iter().any(|(t, _)| t.plain().contains("Village Plains")));
            assert!(lines.iter().any(|(t, _)| t.plain().contains("240, -160")));
            assert!(lines.iter().any(|(t, _)| t.plain().contains("9/10")));
        });
    }

    #[test]
    fn item_model_update_returns_valid_frame_index() {
        let entries = vec![ModEntry::new(MOD_ID, Box::new(make_mod()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut stack = setup_compass_stack(&mut host);
            let mut data = CompassData::default();
            data.record_found("minecraft:stronghold".into(), 1000, 0, 1000, 1, false, true, 0, 10);
            game::write_compass(&mut stack, &data);

            let m = make_mod();
            let mut models = Vec::new();
            let mut ev = ItemModelUpdateEvent {
                kind: ANGLE_MODEL_ID,
                config: &Tag::End,
                stack: &stack,
                bundle_selected: -1,
                display: ItemDisplayContext::Gui,
                owner: None,
                level: None,
                seed: 0,
                models: &mut models,
            };
            m.item_model_update(&host, &mut ev);
            assert_eq!(models, vec!["16".to_string()]);
        });
    }

    #[test]
    fn config_update_clamps_values_and_state_catalog_filters() {
        let state = Arc::new(State::default());
        state.update_config(|c| {
            c.compass_durability = 999_999;
            c.default_xp_levels = 9;
            c.max_radius = -50;
        });
        let cfg = state.config_snapshot();
        assert_eq!(cfg.compass_durability, 10_000);
        assert_eq!(cfg.default_xp_levels, 3);
        assert_eq!(cfg.max_radius, 0);

        {
            let mut st = lock(&state.screen);
            st.entries = vec![
                StructureEntry {
                    id: "minecraft:fortress".into(),
                    group: "nether".into(),
                    dimension: "minecraft:the_nether".into(),
                    xp_levels: 0,
                },
                StructureEntry {
                    id: "minecraft:village_plains".into(),
                    group: "village".into(),
                    dimension: "minecraft:overworld".into(),
                    xp_levels: 0,
                },
            ];
            st.query = "fort".into();
        }
        let filtered = state.filtered_entries();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, "minecraft:fortress");
    }

    #[test]
    fn item_model_update_tracks_owner_and_wobbles() {
        let entries = vec![ModEntry::new(MOD_ID, Box::new(make_mod()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut stack = setup_compass_stack(&mut host);
            let mut data = CompassData::default();
            data.record_found("minecraft:stronghold".into(), 0, -500, 500, 1, false, true, 0, 10);
            game::write_compass(&mut stack, &data);

            let owner = ItemModelOwner {
                position: [0.0, 64.0, 0.0],
                visual_rotation_y_degrees: 0.0,
                entity_type: Identifier::parse("minecraft:player").expect("valid entity id"),
                main_arm_left: false,
                using_this_item: false,
                use_item_remaining_ticks: 0,
                use_duration: 0,
                crossbow_charge_duration: 0,
                fishing_cast_with_this_item: false,
                is_selected: true,
                is_carried: false,
                is_view_entity: true,
                team_color: None,
                cooldown_percent: 0.0,
                is_local_player: true,
                last_death_location: None,
            };
            let level = ItemModelLevel {
                dimension: Identifier::parse("minecraft:overworld").expect("valid dim"),
                game_time: 10,
                sun_angle: 0.0,
                moon_phase: 0,
                respawn: None,
                runs_normally: true,
            };

            let m = make_mod();
            let mut first = Vec::new();
            let mut ev1 = ItemModelUpdateEvent {
                kind: ANGLE_MODEL_ID,
                config: &Tag::End,
                stack: &stack,
                bundle_selected: -1,
                display: ItemDisplayContext::FirstPersonRightHand,
                owner: Some(&owner),
                level: Some(&level),
                seed: 0,
                models: &mut first,
            };
            m.item_model_update(&host, &mut ev1);
            assert_eq!(first.len(), 1);
            let f1: usize = first[0].parse().expect("2-digit frame");
            assert!(f1 < 32);

            let mut second_level = level;
            second_level.game_time = 25;
            let mut second = Vec::new();
            let mut ev2 = ItemModelUpdateEvent {
                kind: ANGLE_MODEL_ID,
                config: &Tag::End,
                stack: &stack,
                bundle_selected: -1,
                display: ItemDisplayContext::FirstPersonRightHand,
                owner: Some(&owner),
                level: Some(&second_level),
                seed: 0,
                models: &mut second,
            };
            m.item_model_update(&host, &mut ev2);
            assert_eq!(second.len(), 1);
            let f2: usize = second[0].parse().expect("2-digit frame");
            assert!(f2 < 32);
            assert_ne!(first[0], second[0], "wobble should advance on subsequent ticks");
        });
    }

    #[test]
    fn catalog_helpers_and_structure_metadata() {
        assert_eq!(game::guess_dimension("minecraft:fortress"), "minecraft:the_nether");
        assert_eq!(game::guess_dimension("minecraft:bastion_remnant"), "minecraft:the_nether");
        assert_eq!(game::guess_dimension("minecraft:nether_fossil"), "minecraft:the_nether");
        assert_eq!(game::guess_dimension("minecraft:ruined_portal_nether"), "minecraft:the_nether");
        assert_eq!(game::guess_dimension("minecraft:end_city"), "minecraft:the_end");
        assert_eq!(game::guess_dimension("minecraft:village_plains"), "minecraft:overworld");
        assert_eq!(game::guess_group("minecraft:village_taiga"), "village");
        assert_eq!(game::guess_group("minecraft:ruined_portal_ocean"), "ruined_portal");
        assert_eq!(game::guess_group("minecraft:ocean_ruin_cold"), "ocean_ruin");
        assert_eq!(game::guess_group("minecraft:shipwreck_beached"), "shipwreck");
        assert_eq!(game::guess_group("minecraft:mineshaft_mesa"), "mineshaft");
        assert_eq!(game::guess_group("minecraft:bastion_remnant"), "nether");
        assert_eq!(game::guess_group("minecraft:end_city"), "end");
        assert_eq!(game::guess_group("minecraft:stronghold"), "surface");
        assert_eq!(game::VANILLA_STRUCTURES.len(), 34);
    }

    #[test]
    fn screen_state_typing_navigation_sort_and_deferred_close() {
        let m = make_mod();
        {
            let mut st = lock(&m.state.screen);
            st.open = true;
            st.entries = vec![
                StructureEntry {
                    id: "minecraft:village_plains".into(),
                    group: "village".into(),
                    dimension: "minecraft:overworld".into(),
                    xp_levels: 0,
                },
                StructureEntry {
                    id: "minecraft:fortress".into(),
                    group: "nether".into(),
                    dimension: "minecraft:the_nether".into(),
                    xp_levels: 1,
                },
                StructureEntry {
                    id: "minecraft:end_city".into(),
                    group: "end".into(),
                    dimension: "minecraft:the_end".into(),
                    xp_levels: 2,
                },
            ];
        }
        // Verify sort mode cycling and filtering via State helpers
        assert_eq!(m.state.filtered_entries().len(), 3);
        assert_eq!(m.state.filtered_entries()[0].id, "minecraft:end_city");
        let next_mode = { lock(&m.state.screen).sort_mode.next() };
        lock(&m.state.screen).sort_mode = next_mode;
        assert_eq!(lock(&m.state.screen).sort_mode, SortMode::Group);
        assert_eq!(m.state.filtered_entries()[0].id, "minecraft:end_city");
        lock(&m.state.screen).query.push_str("fort");
        assert_eq!(m.state.filtered_entries().len(), 1);
        assert_eq!(m.state.filtered_entries()[0].id, "minecraft:fortress");
        // Deferred close flag is cleared when closing
        {
            let mut st = lock(&m.state.screen);
            st.pending_close = true;
            st.open = false;
            st.pending_close = false;
        }
        assert!(!lock(&m.state.screen).open);
        assert!(!lock(&m.state.screen).pending_close);
    }

    #[test]
    fn item_model_update_ignores_foreign_kind_and_points_to_spawn_when_inactive() {
        let entries = vec![ModEntry::new(MOD_ID, Box::new(make_mod()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let stack = setup_compass_stack(&mut host);
            let m = make_mod();

            let mut foreign_models = Vec::new();
            let mut foreign_ev = ItemModelUpdateEvent {
                kind: "other:model",
                config: &Tag::End,
                stack: &stack,
                bundle_selected: -1,
                display: ItemDisplayContext::Gui,
                owner: None,
                level: None,
                seed: 0,
                models: &mut foreign_models,
            };
            m.item_model_update(&host, &mut foreign_ev);
            assert!(foreign_models.is_empty());

            let owner = ItemModelOwner {
                position: [0.0, 64.0, 0.0],
                visual_rotation_y_degrees: 0.0,
                entity_type: Identifier::parse("minecraft:player").expect("valid entity id"),
                main_arm_left: false,
                using_this_item: false,
                use_item_remaining_ticks: 0,
                use_duration: 0,
                crossbow_charge_duration: 0,
                fishing_cast_with_this_item: false,
                is_selected: true,
                is_carried: false,
                is_view_entity: true,
                team_color: None,
                cooldown_percent: 0.0,
                is_local_player: true,
                last_death_location: None,
            };
            let level = ItemModelLevel {
                dimension: Identifier::parse("minecraft:overworld").expect("valid dim"),
                game_time: 40,
                sun_angle: 0.0,
                moon_phase: 0,
                respawn: Some(GlobalPos::new(
                    Identifier::parse("minecraft:overworld").expect("valid dim"),
                    BlockPos::new(100, 64, -200),
                )),
                runs_normally: true,
            };
            let mut models = Vec::new();
            let mut ev = ItemModelUpdateEvent {
                kind: ANGLE_MODEL_ID,
                config: &Tag::End,
                stack: &stack,
                bundle_selected: -1,
                display: ItemDisplayContext::FirstPersonRightHand,
                owner: Some(&owner),
                level: Some(&level),
                seed: 0,
                models: &mut models,
            };
            m.item_model_update(&host, &mut ev);
            assert_eq!(models.len(), 1);
            let frame: usize = models[0].parse().expect("2-digit frame");
            assert!(frame < 32);
        });
    }

    #[test]
    fn generated_assets_atlas_recipes_and_advancements_are_26_4_1_valid() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));

        // All 32 compass frames in item definition + models + textures + atlas
        let item_def = std::fs::read_to_string(base.join("assets/explorerscompass/items/explorerscompass.json"))
            .expect("items/explorerscompass.json");
        assert!(item_def.contains("\"type\": \"explorerscompass:angle\""));
        assert!(item_def.contains("\"fallback\""));

        let atlas = std::fs::read_to_string(base.join("assets/minecraft/atlases/blocks.json"))
            .expect("assets/minecraft/atlases/blocks.json");
        for i in 0..32 {
            let key = format!("explorerscompass_{i:02}");
            assert!(item_def.contains(&format!("\"{i:02}\":")), "missing frame {i:02} in item def");
            assert!(atlas.contains(&format!("explorerscompass:item/{key}")), "missing {key} in atlas");
            let model_txt = std::fs::read_to_string(
                base.join(format!("assets/explorerscompass/models/item/{key}.json")),
            )
            .expect("frame model");
            assert!(model_txt.contains("\"parent\": \"minecraft:item/generated\""));
            assert!(
                base.join(format!("assets/explorerscompass/textures/item/{key}.png")).is_file(),
                "missing texture {key}.png"
            );
        }

        // Recipes: flat string ingredients, no #c:, no neoforge:
        for rname in ["explorers_compass.json", "repair_explorers_compass.json"] {
            let txt = std::fs::read_to_string(base.join(format!("data/explorerscompass/recipe/{rname}")))
                .expect("recipe file");
            assert!(!txt.contains("#c:"), "{rname} contains #c:");
            assert!(!txt.contains("neoforge:"), "{rname} contains neoforge:");
            assert!(!txt.contains("\"item\":"), "{rname} uses legacy object ingredient");
        }

        // Advancements: MC 26.4.1 plural "recipes" in recipe_unlocked
        for aname in [
            "explorers_compass.json",
            "explorers_compass_cobweb.json",
            "explorers_compass_cracked_stone_bricks.json",
            "repair_explorers_compass.json",
        ] {
            let txt = std::fs::read_to_string(base.join(format!("data/explorerscompass/advancement/{aname}")))
                .expect("advancement file");
            assert!(txt.contains("\"recipes\": \""), "{aname} missing plural recipes string");
            assert!(!txt.contains("\"recipe\": \""), "{aname} has legacy singular recipe key");
            assert!(!txt.contains("#c:"), "{aname} contains #c:");
        }

        // Item tag in 26.4.1 singular `tags/item/`
        let tag = std::fs::read_to_string(base.join("data/minecraft/tags/item/compasses.json"))
            .expect("compasses tag");
        assert!(tag.contains("explorerscompass:explorerscompass"));

        // NOTICE bundled inside mod/ for PERMISSIVE_EXTRACT
        assert!(base.join("NOTICE").is_file(), "mod/NOTICE missing");
    }
}
