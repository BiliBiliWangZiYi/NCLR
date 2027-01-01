//! Frame composition, per-tick update, input polling, view options, and PNG export trigger.

use std::time::{Duration, Instant};

use mod_api::ClientHost;

use crate::capture::PlayerTrack;
use crate::model::selection::SURFACE_LAYER;
use crate::model::waypoint::{Waypoint, WaypointKind};
use crate::render::compose::{ComposeOptions, view_to_world};
use crate::render::minimap;
use crate::render::region_gpu::RegionGpuCache;
use crate::ui::{MOD_SCREEN_ID, Pending, ScreenMode};

use super::{
    AtlasState, FarMapKey, FarMinimapKey, effective_minimap_size, effective_minimap_zoom, gui_size,
    now_millis,
};

const MAP_BASE_FILTER: crate::compat::DynamicTextureFilter = crate::compat::DynamicTextureFilter::Nearest;
const MAP_LOD_FILTER: crate::compat::DynamicTextureFilter = crate::compat::DynamicTextureFilter::Linear;
/// Region disk loads allowed per frame for the open world map.
const MAP_PRELOAD_BUDGET: usize = 4;
/// Region disk loads allowed per frame for the minimap.
const MINIMAP_PRELOAD_BUDGET: usize = 2;

impl AtlasState {
    /// Export the known area of the map to a PNG under the game's screenshots folder.
    pub fn export_map(&mut self, host: &dyn ClientHost) {
        if self.export_job.is_some() {
            let msg = crate::i18n::tr(
                host,
                "wayfinder.msg.export_busy",
                "Map export is already in progress",
            );
            self.waypoint_ui.set_message(msg);
            return;
        }
        match crate::ui::export::export_map(host, self) {
            Ok(crate::ui::export::ExportOutcome::Pending(job)) => {
                self.export_job = Some(job);
                let msg = crate::i18n::tr(host, "wayfinder.msg.exporting", "Exporting map...");
                self.waypoint_ui.set_message(msg);
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn active_minimap_gpu(&self) -> &RegionGpuCache {
        if self.minimap_uses_own_gpu {
            &self.minimap_region_gpu
        } else {
            &self.region_gpu
        }
    }

    pub fn animated_map_bpp(&self) -> f64 {
        let factor = if self.settings.map_opening_animation {
            1.0 + 0.5 * self.map_view.opening.clamp(0.0, 1.0) as f64
        } else {
            1.0
        };
        // Start slightly zoomed out (`bpp * 1.5`) and zoom smoothly in to `bpp`.
        self.map_view.bpp * factor
    }

    pub fn map_options(&self, width: u32, height: u32) -> ComposeOptions {
        let is_live = self.is_viewing_live_dimension();
        let layer = if is_live {
            self.layer
        } else {
            self.viewed_layer
        };
        let depth = if is_live {
            self.dim_config.cave_mode_depth
        } else {
            self.viewed_dim_config.cave_mode_depth
        };
        let dim = if is_live {
            self.dimension.as_str()
        } else {
            self.viewed_dimension.as_str()
        };
        let mut opts = ComposeOptions::new(width, height);
        opts.layer = crate::model::coords::cave_layer_key(layer);
        opts.center = self.map_view.center;
        opts.bpp = self.animated_map_bpp();
        opts.rotation_deg = self.map_view.rotation;
        opts.shade = self.shade_settings_for(dim, is_live);
        opts.vanilla_colors = self.settings.vanilla_colors;
        opts.biome_colors_in_vanilla = self.settings.biome_colors_in_vanilla;
        opts.grid = self.settings.map_chunk_grid;
        opts.slime_chunks = self.settings.map_slime;
        opts.slime_seed = self.config.slime_seed;
        opts.light_mode = if self.settings.map_light_overlay {
            1
        } else {
            0
        };
        opts.light_min = self
            .settings
            .light_overlay_min
            .min(self.settings.light_overlay_max);
        opts.light_max = self
            .settings
            .light_overlay_max
            .max(self.settings.light_overlay_min);
        opts.light_color = [
            ((self.settings.light_overlay_color >> 16) & 0xFF) as u8,
            ((self.settings.light_overlay_color >> 8) & 0xFF) as u8,
            (self.settings.light_overlay_color & 0xFF) as u8,
        ];
        opts.cave = self.cave_shade_for(layer, depth);
        opts
    }

    pub fn minimap_options(
        &self,
        width: u32,
        height: u32,
        track: &PlayerTrack,
        enlarged: bool,
    ) -> ComposeOptions {
        let mut opts = ComposeOptions::new(width, height);
        opts.layer = crate::model::coords::cave_layer_key(self.layer);
        opts.center = [track.pos[0], track.pos[2]];
        opts.bpp =
            1.0 / effective_minimap_zoom(&self.settings, enlarged, self.layer).max(0.05) as f64;
        opts.rotation_deg = if self.settings.minimap_north_locked {
            0.0
        } else {
            track.yaw + 180.0
        };
        opts.shade = self.shade_settings_for(&self.dimension, true);
        opts.shade.light_shading = self.settings.minimap_lighting;
        opts.vanilla_colors = self.settings.vanilla_colors;
        opts.biome_colors_in_vanilla = self.settings.biome_colors_in_vanilla;
        opts.grid = self.settings.minimap_grid;
        opts.slime_chunks = self.settings.minimap_slime;
        opts.slime_seed = self.config.slime_seed;
        opts.light_mode = self.settings.minimap_light_overlay.min(3);
        opts.light_min = self
            .settings
            .light_overlay_min
            .min(self.settings.light_overlay_max);
        opts.light_max = self
            .settings
            .light_overlay_max
            .max(self.settings.light_overlay_min);
        opts.light_color = [
            ((self.settings.light_overlay_color >> 16) & 0xFF) as u8,
            ((self.settings.light_overlay_color >> 8) & 0xFF) as u8,
            (self.settings.light_overlay_color & 0xFF) as u8,
        ];
        opts.opacity = self.settings.minimap_opacity;
        opts.filter = self.settings.minimap_anti_aliasing;
        opts.cave = self.cave_shade_for(self.layer, self.dim_config.cave_mode_depth);
        opts
    }

    /// Run queued host-mutating actions and gameplay key bindings.
    pub fn poll_pending_and_keys(&mut self, host: &mut dyn ClientHost) {
        let pending = std::mem::take(&mut self.pending);
        match pending {
            Pending::None => {}
            Pending::CloseScreen => {
                host.mod_screen_close(MOD_SCREEN_ID);
            }
            Pending::CloseThenModSettings => {
                host.mod_screen_close(MOD_SCREEN_ID);
                self.pending = Pending::OpenModSettings;
            }
            Pending::OpenModSettings => {
                if !host.open_mod_settings(crate::MOD_ID) {
                    let msg = crate::i18n::tr(
                        host,
                        "wayfinder.msg.could_not_open_settings",
                        "Could not open mod settings",
                    );
                    self.set_error(msg);
                }
            }
            Pending::SendChat(command) => {
                if let Err(e) = host.send_chat(&command) {
                    let e = e.to_string();
                    let msg = crate::i18n::tr_args(
                        &*host,
                        "wayfinder.msg.chat_failed",
                        "Chat command failed: {0}",
                        &[&e],
                    );
                    self.set_error(msg);
                }
            }
            Pending::ExportMap => {
                self.export_map(&*host);
            }
        }

        let screen_open = host.mod_screen() == Some(MOD_SCREEN_ID);
        if !host.playing() || screen_open {
            if self.minimap_enlarged && !self.settings.minimap_toggled_enlarged {
                self.minimap_enlarged = false;
            }
            return;
        }
        use crate::keys;
        let settings_now = self.settings.clone();
        let has_world = self.source.is_some();

        if has_world && keys::clicked(host, keys::OPEN_MAP) {
            if !self.has_map_item(&*host) {
                let msg = crate::i18n::tr(
                    host,
                    "wayfinder.ui.map_item_required",
                    "A map item is required to view the map",
                );
                let _ = host.show_action_bar(mod_api::Text::literal(msg.clone()));
                self.set_error(msg);
            } else {
                let live_dim = self.dimension.clone();
                if !live_dim.is_empty() && !self.is_viewing_live_dimension() {
                    self.switch_viewed_dimension(&*host, &live_dim);
                }
                self.screen_mode = ScreenMode::Map;
                self.map_view.opening = 1.0;
                if let Some(track) = self.capture.player {
                    self.map_view.center = [track.pos[0], track.pos[2]];
                }
                self.map_view.centered_once = true;
                self.map_view.context_menu = None;
                self.map_view.map_menu_open = false;
                self.map_view.cave_menu_open = false;
                host.mod_screen_open(MOD_SCREEN_ID);
            }
        }
        if has_world && keys::clicked(host, keys::WAYPOINTS_MENU) {
            self.ensure_waypoints(host);
            self.refresh_paired_waypoints(host);
            self.screen_mode = ScreenMode::Waypoints;
            self.waypoint_ui.return_to_map = false;
            self.map_view.context_menu = None;
            host.mod_screen_open(MOD_SCREEN_ID);
        }
        if has_world
            && keys::clicked(host, keys::NEW_WAYPOINT)
            && let Some(track) = self.capture.player
        {
            let pos = [
                track.pos[0].floor() as i32,
                track.pos[1].floor() as i32,
                track.pos[2].floor() as i32,
            ];
            self.ensure_waypoints(host);
            let set_name = self.waypoint_file.current_set.clone();
            self.waypoint_ui.editing = Some(crate::ui::WaypointEdit::new_for_creation(
                set_name,
                pos[0],
                pos[1],
                pos[2],
                crate::model::waypoint::random_color(now_millis()),
            ));
            self.waypoint_ui.cursor = 0;
            self.waypoint_ui.cursor_blink_at = Some(Instant::now());
            self.waypoint_ui.return_to_map = false;
            self.screen_mode = ScreenMode::Waypoints;
            self.map_view.context_menu = None;
            host.mod_screen_open(MOD_SCREEN_ID);
        }
        if keys::clicked(host, keys::SETTINGS) {
            host.open_mod_settings(crate::MOD_ID);
        }
        let min_zoom = if settings_now.minimap_further_zoomout {
            0.5
        } else {
            1.0
        };
        if keys::clicked(host, keys::ZOOM_IN) {
            let target = (settings_now.minimap_zoom + 0.25).clamp(min_zoom, 6.0);
            self.write_setting(host, "minimap.zoom", &format!("{target:.2}"));
        }
        if keys::clicked(host, keys::ZOOM_OUT) {
            let target = (settings_now.minimap_zoom - 0.25).clamp(min_zoom, 6.0);
            self.write_setting(host, "minimap.zoom", &format!("{target:.2}"));
        }
        if self.settings.minimap_toggled_enlarged {
            if keys::clicked(host, keys::ENLARGE_MINIMAP) {
                self.minimap_enlarged = !self.minimap_enlarged;
            }
        } else {
            let down = host.is_down(crate::MOD_ID, keys::ENLARGE_MINIMAP);
            if down != self.minimap_enlarged {
                self.minimap_enlarged = down;
            }
        }
        if keys::clicked(host, keys::TOGGLE_MINIMAP) {
            let next = !settings_now.minimap_enabled;
            self.write_setting(host, "minimap.enabled", if next { "true" } else { "false" });
            let state = on_off_label(&*host, next);
            let text = crate::i18n::tr_args(
                &*host,
                "wayfinder.action.minimap",
                "Minimap: {0}",
                &[&state],
            );
            let _ = host.show_action_bar(mod_api::Text::literal(text));
        }
        if keys::clicked(host, keys::TOGGLE_WAYPOINTS) {
            let next = !settings_now.waypoints_enabled;
            self.write_setting(
                host,
                "waypoints.enabled",
                if next { "true" } else { "false" },
            );
            let state = on_off_label(&*host, next);
            let text = crate::i18n::tr_args(
                &*host,
                "wayfinder.action.waypoints",
                "Waypoints: {0}",
                &[&state],
            );
            let _ = host.show_action_bar(mod_api::Text::literal(text));
        }
        if keys::clicked(host, keys::TOGGLE_RADAR) {
            let next = !settings_now.minimap_radar;
            self.write_setting(host, "minimap.radar", if next { "true" } else { "false" });
            let state = on_off_label(&*host, next);
            let text =
                crate::i18n::tr_args(&*host, "wayfinder.action.radar", "Radar: {0}", &[&state]);
            let _ = host.show_action_bar(mod_api::Text::literal(text));
        }
        if keys::clicked(host, keys::TOGGLE_GRID) {
            let next = !settings_now.minimap_grid;
            self.write_setting(host, "minimap.grid", if next { "true" } else { "false" });
            let state = on_off_label(&*host, next);
            let text = crate::i18n::tr_args(
                &*host,
                "wayfinder.action.chunk_grid",
                "Chunk grid: {0}",
                &[&state],
            );
            let _ = host.show_action_bar(mod_api::Text::literal(text));
        }
        if keys::clicked(host, keys::TOGGLE_SLIME) {
            let next = !settings_now.minimap_slime;
            self.write_setting(
                host,
                "minimap.slime_chunks",
                if next { "true" } else { "false" },
            );
            let state = on_off_label(&*host, next);
            let text = crate::i18n::tr_args(
                &*host,
                "wayfinder.action.slime_chunks",
                "Slime chunks: {0}",
                &[&state],
            );
            let _ = host.show_action_bar(mod_api::Text::literal(text));
        }
        if keys::clicked(host, keys::LIGHT_OVERLAY) {
            let next = (settings_now.minimap_light_overlay + 1) % 4;
            self.write_setting(host, "minimap.light_overlay", &next.to_string());
            let state = match next {
                0 => crate::i18n::tr(&*host, "wayfinder.ui.off", "OFF"),
                1 => crate::i18n::tr(&*host, "wayfinder.action.light_block", "Block"),
                2 => crate::i18n::tr(&*host, "wayfinder.action.light_sky", "Sky"),
                _ => crate::i18n::tr(&*host, "wayfinder.action.light_both", "Both"),
            };
            let text = crate::i18n::tr_args(
                &*host,
                "wayfinder.action.light_overlay",
                "Light overlay: {0}",
                &[&state],
            );
            let _ = host.show_action_bar(mod_api::Text::literal(text));
        }
        if has_world
            && keys::clicked(host, keys::TOGGLE_CAVE_MODE)
            && self.settings.cave_mode_allowed
        {
            self.cycle_cave_mode(host);
            let mode = match self.dim_config.cave_mode_type {
                0 => crate::i18n::tr(host, "wayfinder.action.cave_off", "OFF"),
                1 => crate::i18n::tr(host, "wayfinder.action.cave_auto", "AUTO"),
                _ => crate::i18n::tr(host, "wayfinder.action.cave_full", "FULL"),
            };
            let text = crate::i18n::tr_args(
                &*host,
                "wayfinder.action.cave_mode",
                "Cave mode: {0}",
                &[&mode],
            );
            let _ = host.show_action_bar(mod_api::Text::literal(text));
        }
        if has_world
            && keys::clicked(host, keys::SWITCH_WAYPOINT_SET)
            && self.waypoint_file.sets.len() > 1
        {
            let idx = self.waypoint_file.current_set_index();
            let next = (idx + 1) % self.waypoint_file.sets.len();
            let name = self.waypoint_file.sets[next].name.clone();
            self.waypoint_file.current_set = name.clone();
            self.waypoint_ui.selected = None;
            self.waypoint_ui.delete_armed = None;
            self.mark_waypoints_dirty();
            self.save_waypoints(host, true);
            let text = crate::i18n::tr_args(
                &*host,
                "wayfinder.action.waypoint_set",
                "Waypoint set: {0}",
                &[&name],
            );
            let _ = host.show_action_bar(mod_api::Text::literal(text));
        }
        if has_world && keys::clicked(host, keys::EXPORT_MAP) {
            if self.export_job.is_some() {
                let text = crate::i18n::tr(
                    host,
                    "wayfinder.msg.export_busy",
                    "Map export is already in progress",
                );
                let _ = host.show_action_bar(mod_api::Text::literal(text));
            } else {
                self.pending = Pending::ExportMap;
                let text = crate::i18n::tr(host, "wayfinder.msg.exporting", "Exporting map...");
                let _ = host.show_action_bar(mod_api::Text::literal(text));
            }
        }
        if has_world
            && keys::clicked(host, keys::TEMPORARY_WAYPOINT)
            && let Some(track) = self.capture.player
        {
            let pos = [
                track.pos[0].floor() as i32,
                track.pos[1].floor() as i32,
                track.pos[2].floor() as i32,
            ];
            let mut wp = Waypoint::new(
                &crate::i18n::tr(&*host, "wayfinder.ui.default_waypoint", "Waypoint"),
                pos[0],
                pos[1],
                pos[2],
                crate::model::waypoint::random_color(now_millis()),
            );
            wp.initials = "X".to_owned();
            wp.kind = WaypointKind::Temporary;
            wp.created_at = now_millis();
            wp.visibility = if self.settings.temporary_waypoints_global {
                crate::model::waypoint::WaypointVisibility::Global
            } else {
                crate::model::waypoint::WaypointVisibility::Local
            };
            self.waypoint_file.current_set().waypoints.push(wp);
            self.bump_waypoints_rev();
            let (xs, ys, zs) = (pos[0].to_string(), pos[1].to_string(), pos[2].to_string());
            let text = crate::i18n::tr_args(
                &*host,
                "wayfinder.action.temporary_waypoint",
                "Temporary waypoint: {0} {1} {2}",
                &[&xs, &ys, &zs],
            );
            let _ = host.show_action_bar(mod_api::Text::literal(text));
        }
    }

    /// Per-tick work: settings, capture, layer switching, autosave, deathpoints, waypoints save.
    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        let export_result = if let Some(mut job) = self.export_job.take() {
            match job.step(host, self) {
                Some(result) => Some(result),
                None => {
                    self.export_job = Some(job);
                    None
                }
            }
        } else {
            None
        };
        if let Some(result) = export_result {
            let show_bar = host.mod_screen() != Some(MOD_SCREEN_ID);
            match result {
                Ok((width, height, path)) => {
                    let (ws, hs) = (width.to_string(), height.to_string());
                    let msg = crate::i18n::tr_args(
                        host,
                        "wayfinder.msg.exported",
                        "Exported {0}x{1} map to {2}",
                        &[&ws, &hs, &path],
                    );
                    if show_bar {
                        let _ = host.show_action_bar(mod_api::Text::literal(msg.clone()));
                    }
                    self.waypoint_ui.set_message(msg);
                }
                Err(error) => {
                    if show_bar {
                        let _ = host.show_action_bar(mod_api::Text::literal(error.clone()));
                    }
                    self.set_error(error);
                }
            }
        }
        if self.settings_dirty {
            self.refresh_settings(host);
        }
        self.poll_pending_and_keys(host);
        self.store.max_loaded = self.settings.max_loaded_regions;
        self.viewed_store.max_loaded = self.settings.max_loaded_regions;
        self.waypoint_ui.forget_expired();

        if self.source.is_none() {
            return;
        }

        if let Some(err) = self.store.last_error.take() {
            self.set_error(err);
        }
        if let Some(err) = self.viewed_store.last_error.take() {
            self.set_error(err);
        }

        // Refresh cached inventory map-item check periodically instead of cloning every frame.
        let tick_now = self.capture.current_tick();
        if tick_now.wrapping_sub(self.last_item_check_tick) >= 5 {
            self.has_map_item_cached = self.carries_map_item(&*host);
            self.last_item_check_tick = tick_now;
        }

        // Handle deferred WorldSpawn map selection once the player/level is ready.
        if self.pending_spawn_select
            && let Some(track) = self.capture.player
        {
            self.pending_spawn_select = false;
            let spawn = host
                .client_session()
                .client_level()
                .and_then(|lvl| lvl.respawn_data(&*host))
                .map(|d| d.pos)
                .unwrap_or([
                    track.pos[0].floor() as i32,
                    track.pos[1].floor() as i32,
                    track.pos[2].floor() as i32,
                ]);
            let key = [spawn[0] >> 6, spawn[1] >> 6, spawn[2] >> 6];
            let target_id = self
                .dim_config
                .maps
                .iter()
                .find(|m| m.spawn_key == Some(key))
                .map(|m| m.id.clone())
                .unwrap_or_else(|| self.dim_config.automatic_map_id(Some(spawn), None));
            if self.dim_config.maps.iter().all(|m| m.id != target_id) {
                let mut meta =
                    crate::model::selection::MapMeta::new(&target_id, &target_id, now_millis());
                meta.spawn_key = Some(key);
                self.dim_config.add_map(meta);
            }
            self.switch_map(&*host, &target_id);
        }

        // Layer selection (cave mode) runs BEFORE capture.tick so tick 0 in the Nether switches
        // straight to the cave layer without wasting a surface scan on the bedrock roof.
        let level = self.capture.level;
        if self.capture.current_tick().is_multiple_of(3) {
            let desired = self.desired_layer(&*host, level);
            if desired != self.layer {
                let toggling_surface = (desired == SURFACE_LAYER) != (self.layer == SURFACE_LAYER);
                let auto = self.dim_config.cave_mode_type == 1
                    && self.dim_config.cave_mode_start.is_none();
                let need_debounce = self.settings.cave_mode_allowed
                    && auto
                    && toggling_surface
                    && self.settings.cave_mode_toggle_timer > 0.0;
                let allow_switch = if !need_debounce {
                    self.cave_pending_target = None;
                    true
                } else {
                    let want_cave = desired != SURFACE_LAYER;
                    let now = Instant::now();
                    match self.cave_pending_target {
                        Some((pending_cave, since)) if pending_cave == want_cave => {
                            if now.duration_since(since).as_secs_f64()
                                >= self.settings.cave_mode_toggle_timer
                            {
                                self.cave_pending_target = None;
                                true
                            } else {
                                false
                            }
                        }
                        _ => {
                            self.cave_pending_target = Some((want_cave, now));
                            false
                        }
                    }
                };
                if allow_switch {
                    self.layer = desired;
                    if self.is_viewing_live_dimension() {
                        self.viewed_layer = desired;
                    }
                    self.capture.set_layer_and_depth(
                        desired,
                        self.dim_config.cave_mode_depth,
                        false,
                    );
                }
            } else {
                self.cave_pending_target = None;
            }
        }

        // Terrain scanning; skip entity radar polling while neither minimap nor map is visible.
        let on_map_screen =
            host.mod_screen() == Some(MOD_SCREEN_ID) && self.screen_mode == ScreenMode::Map;
        let radar_visible = (minimap::hud_visible(&*host, self) && self.settings.minimap_radar)
            || (on_map_screen && self.settings.map_display_minimap_radar);
        let radar_mask = if radar_visible {
            (self.settings.radar_players as u8)
                | ((self.settings.radar_hostile as u8) << 1)
                | ((self.settings.radar_friendly as u8) << 2)
                | ((self.settings.radar_items as u8) << 3)
                | ((self.settings.radar_other as u8) << 4)
        } else {
            0
        };
        let _worked = self.capture.tick(
            &*host,
            &mut self.store,
            self.settings.radar_names,
            self.settings.radar_hide_invisible,
            radar_mask,
            self.settings.radar_height_limit as f64,
        );

        if let Some(track) = self.capture.player {
            if !self.was_alive && track.alive {
                self.respawned_at = Some(now_millis());
            }
            self.was_alive = track.alive;
        }

        // Deathpoints.
        if let Some(pos) = self.capture.take_death_position()
            && self.settings.deathpoints
        {
            self.add_deathpoint(&*host, pos);
        }

        // Reached temporary waypoints and (optionally) deathpoints disappear.
        let (_any_removed, persistent_removed) = self.cleanup_reached_waypoints();
        if persistent_removed {
            self.mark_waypoints_dirty();
            self.save_waypoints(&*host, true);
        }

        // Update day/night global brightness once per tick instead of every render frame.
        self.update_global_brightness(&*host);

        // Autosave (soft time-budgeted so periodic saves never cause noticeable tick hitches).
        let now = Instant::now();
        if self.store.autosave_due(now) {
            let _ = self
                .store
                .flush_budgeted(&*host, 6, Duration::from_micros(2000));
        }
        self.save_waypoints(&*host, false);
    }

    /// Called every frame before world rendering: compose dirty images and upload them.
    fn update_global_brightness(&mut self, host: &dyn ClientHost) {
        let Some(level) = host.client_session().client_level() else {
            self.global_brightness = 1.0;
            return;
        };
        let dim = level.dimension_type(host);
        let has_sky_light = dim.as_ref().map(|d| d.has_skylight).unwrap_or(true);
        let ambient_light = dim.as_ref().map(|d| d.ambient_light).unwrap_or(0.0);
        let ambient = (0.375 + ambient_light).min(1.0);
        if !has_sky_light {
            let end_like = ambient_light >= 0.25
                || dim
                    .as_ref()
                    .map(|d| d.has_ender_dragon_fight)
                    .unwrap_or(false);
            self.global_brightness = if end_like {
                1.0
            } else {
                // Nether / dark non-skylight dimensions: keep a steady bright cave ambient
                // instead of calling `get_sky_darken`.
                (0.375 + ambient_light.max(0.475)).min(1.0)
            };
        } else if self.layer == SURFACE_LAYER {
            let darken = level.get_sky_darken(host).unwrap_or(0);
            let sky_factor = (1.0 - darken as f32 / 15.0).clamp(0.0, 1.0);
            let sun = ((sky_factor - 0.24) / 0.76).clamp(0.0, 1.0);
            self.global_brightness = ambient + (1.0 - ambient) * sun;
        } else {
            self.global_brightness = ambient;
        }
    }

    pub fn frame_pre(&mut self, host: &mut dyn ClientHost) {
        let started = Instant::now();
        // Always drain deferred GPU texture frees even while no map is visible.
        self.region_gpu.drain_pending_frees(host);
        self.minimap_region_gpu.drain_pending_frees(host);
        self.viewed_region_gpu.drain_pending_frees(host);
        self.ui_icons_tex.ensure_embedded(
            host,
            crate::embedded_sheets::UI_SHEET_SIDE,
            crate::render::texture::ui_icons_pixels(),
        );
        self.markers_tex.ensure_embedded_linear(
            host,
            crate::embedded_sheets::MARKER_SHEET_SIDE,
            crate::render::texture::markers_pixels(),
        );
        self.mob_icons_tex.ensure_embedded_linear(
            host,
            crate::render::mob_icons::ATLAS_SIDE,
            crate::render::mob_icons::mob_icons_pixels(),
        );
        let screen_id = host.mod_screen();
        let on_map_screen = screen_id == Some(MOD_SCREEN_ID) && self.screen_mode == ScreenMode::Map;
        let dt = self
            .map_view
            .last_frame
            .map(|t| started.duration_since(t).as_secs_f64().clamp(0.0, 0.1))
            .unwrap_or(1.0 / 60.0);
        self.map_view.last_frame = Some(started);
        if on_map_screen && self.map_view.opening > 0.0 {
            if self.settings.map_opening_animation {
                // Frame-rate independent exponential decay for the opening zoom animation.
                let power = dt * 60.0;
                self.map_view.opening = ((self.map_view.opening as f64) * 0.88_f64.powf(power)
                    - 0.001 * power)
                    .max(0.0) as f32;
            } else {
                self.map_view.opening = 0.0;
            }
        }
        // Smooth continuous keyboard panning (WASD / arrows) and rotation (Q / E) on the world map.
        if on_map_screen
            && !self.map_view.slime_seed_editing
            && !self.map_view.tp_cmd_editing
            && !self.map_view.map_rename_editing
            && !self.map_view.side_filter_focus
            && !self.map_view.map_menu_open
            && !self.map_view.cave_menu_open
            && self.map_view.context_menu.is_none()
        {
            let mut sx = 0.0f64;
            let mut sy = 0.0f64;
            if host.is_key_down("key.keyboard.w") || host.is_key_down("key.keyboard.up") {
                sy -= 1.0;
            }
            if host.is_key_down("key.keyboard.s") || host.is_key_down("key.keyboard.down") {
                sy += 1.0;
            }
            if host.is_key_down("key.keyboard.a") || host.is_key_down("key.keyboard.left") {
                sx -= 1.0;
            }
            if host.is_key_down("key.keyboard.d") || host.is_key_down("key.keyboard.right") {
                sx += 1.0;
            }
            if sx != 0.0 || sy != 0.0 {
                let len = sx.hypot(sy);
                sx /= len;
                sy /= len;
                let fast = host.is_key_down("key.keyboard.left.shift")
                    || host.is_key_down("key.keyboard.right.shift");
                let speed_px_per_sec = if fast { 720.0 } else { 320.0 };
                let dist = speed_px_per_sec * dt * self.animated_map_bpp();
                let theta = (self.map_view.rotation as f64).to_radians();
                let (cos, sin) = (theta.cos(), theta.sin());
                self.map_view.center[0] += (sx * cos - sy * sin) * dist;
                self.map_view.center[1] += (sx * sin + sy * cos) * dist;
                self.map_view.zoom_anchor = None;
            }
            let mut rot_dir = 0.0f64;
            if host.is_key_down("key.keyboard.q") {
                rot_dir -= 1.0;
            }
            if host.is_key_down("key.keyboard.e") {
                rot_dir += 1.0;
            }
            if rot_dir != 0.0 {
                self.map_view.rotation =
                    (self.map_view.rotation + (rot_dir * 90.0 * dt) as f32).rem_euclid(360.0);
            }
        }
        if on_map_screen
            && (self.map_view.target_bpp - self.map_view.bpp).abs() > self.map_view.bpp * 0.002
        {
            let [gw, gh] = gui_size(&*host);
            let anchor = self
                .map_view
                .zoom_anchor
                .unwrap_or([gw as f32 / 2.0, gh as f32 / 2.0]);
            let before_opts = self.map_options(gw, gh);
            let before = view_to_world(&before_opts, anchor[0], anchor[1]);
            let alpha = 1.0 - (-18.0 * dt).exp();
            let log_cur = self.map_view.bpp.max(1e-9).ln();
            let log_tgt = self.map_view.target_bpp.max(1e-9).ln();
            self.map_view.bpp = (log_cur + (log_tgt - log_cur) * alpha).exp();
            if (self.map_view.bpp - self.map_view.target_bpp).abs()
                <= self.map_view.target_bpp * 0.002
            {
                self.map_view.bpp = self.map_view.target_bpp;
                self.map_view.zoom_anchor = None;
            }
            let after_opts = self.map_options(gw, gh);
            let after = view_to_world(&after_opts, anchor[0], anchor[1]);
            self.map_view.center[0] += before[0] - after[0];
            self.map_view.center[1] += before[1] - after[1];
        } else if on_map_screen {
            self.map_view.bpp = self.map_view.target_bpp;
            self.map_view.zoom_anchor = None;
        }

        if screen_id != Some(MOD_SCREEN_ID) && self.map_view.dragging.is_some() {
            self.map_view.dragging = None;
            self.map_view.drag_moved = false;
        }

        // Sync visible GPU region textures, preloading only when region bounds change or remain incomplete.
        let [gw, gh] = gui_size(&*host);
        let map_allowed = self.has_map_item(&*host);
        let map_active = on_map_screen && self.source.is_some() && map_allowed;
        let hud_visible = minimap::hud_visible(&*host, self);

        let map_tex_opts = if map_active {
            let mut opts = self.map_options(gw, gh);
            opts.bpp = self.animated_map_bpp();
            Some(opts)
        } else {
            None
        };
        let minimap_size = if hud_visible {
            effective_minimap_size(self.settings.minimap_size, self.minimap_enlarged, gw, gh)
        } else {
            0
        };
        if hud_visible {
            let target_zoom =
                effective_minimap_zoom(&self.settings, self.minimap_enlarged, self.layer).max(0.05);
            if self.minimap_zoom_cur <= 0.01
                || (self.minimap_zoom_cur - target_zoom).abs() <= target_zoom * 0.004
            {
                self.minimap_zoom_cur = target_zoom;
            } else {
                let alpha = (1.0 - (-16.0 * dt).exp()) as f32;
                let log_cur = self.minimap_zoom_cur.ln();
                let log_tgt = target_zoom.ln();
                self.minimap_zoom_cur = (log_cur + (log_tgt - log_cur) * alpha).exp();
            }
        }

        let minimap_opts = if hud_visible {
            self.capture.player.map(|track| {
                let mut opts =
                    self.minimap_options(minimap_size, minimap_size, &track, self.minimap_enlarged);
                opts.bpp = 1.0 / self.minimap_zoom_cur.max(0.05) as f64;
                opts
            })
        } else {
            None
        };
        let map_rect = map_tex_opts.as_ref().map(view_block_rect);
        let minimap_rect = minimap_opts.as_ref().map(view_block_rect);

        let region_bounds = |rect: [i32; 4]| -> [i32; 4] {
            [
                crate::model::coords::region_of_chunk(crate::model::coords::chunk_of(rect[0])),
                crate::model::coords::region_of_chunk(crate::model::coords::chunk_of(rect[1])),
                crate::model::coords::region_of_chunk(crate::model::coords::chunk_of(rect[2])),
                crate::model::coords::region_of_chunk(crate::model::coords::chunk_of(rect[3])),
            ]
        };

        // Pin and preload missing regions from disk only when the visible region bounds change
        // or the previous preload hit its budget, avoiding per-frame HashSet/Vec churn.
        let live_view = self.is_viewing_live_dimension();
        let map_evict_epoch = if live_view {
            self.store.evict_epoch()
        } else {
            self.viewed_store.evict_epoch()
        };
        if let (Some(rect), Some(opts)) = (map_rect, map_tex_opts.as_ref()) {
            let bounds = region_bounds(rect);
            let need_preload = match self.last_map_preload {
                Some((prev_layer, prev_bounds, prev_incomplete, prev_epoch)) => {
                    prev_layer != opts.layer
                        || prev_bounds != bounds
                        || prev_incomplete
                        || prev_epoch != map_evict_epoch
                }
                None => true,
            };
            if need_preload {
                let cap = self.store.max_loaded.max(16);
                let target_store = if live_view {
                    &mut self.store
                } else {
                    &mut self.viewed_store
                };
                target_store.clear_pinned();
                let (complete, _loaded) =
                    target_store.preload_rect(&*host, opts.layer, rect, MAP_PRELOAD_BUDGET, cap);
                let new_epoch = target_store.evict_epoch();
                self.last_map_preload = Some((opts.layer, bounds, !complete, new_epoch));
            }
        }
        let minimap_evict_epoch = self.store.evict_epoch();
        if let (Some(rect), Some(opts)) = (minimap_rect, minimap_opts.as_ref()) {
            let bounds = region_bounds(rect);
            let need_preload = match self.last_minimap_preload {
                Some((prev_layer, prev_bounds, prev_incomplete, prev_epoch)) => {
                    prev_layer != opts.layer
                        || prev_bounds != bounds
                        || prev_incomplete
                        || prev_epoch != minimap_evict_epoch
                }
                None => true,
            };
            if need_preload {
                let cap = self.store.max_loaded.max(16);
                if !map_active || !live_view {
                    self.store.clear_pinned();
                }
                let (complete, _loaded) =
                    self.store
                        .preload_rect(&*host, opts.layer, rect, MINIMAP_PRELOAD_BUDGET, cap);
                let new_epoch = self.store.evict_epoch();
                self.last_minimap_preload = Some((opts.layer, bounds, !complete, new_epoch));
            }
        }

        // Propagate newly written tiles to GPU region dirty bitsets.
        let seq = self.store.write_seq();
        if self.views_seen_seq != seq {
            for (layer, cx, cz) in self.store.recent_writes_since(self.views_seen_seq) {
                self.region_gpu.mark_chunk_dirty(layer, cx, cz);
                self.minimap_region_gpu.mark_chunk_dirty(layer, cx, cz);
            }
            self.views_seen_seq = seq;
        }

        // Quantize global brightness to 8 steps (0.125) so night (0.375) stays exact and
        // dawn/dusk transitions are smoother without thrashing every frame.
        let quantized_brightness = (self.global_brightness * 8.0).round() / 8.0;
        let palette_ver = host.block_sprites_version();

        if map_active && let (Some(rect), Some(opts_tex)) = (map_rect, map_tex_opts.as_ref()) {
            let mut gpu_opts = opts_tex.clone();
            if live_view {
                gpu_opts.shade.brightness = quantized_brightness;
            }
            let cfg = crate::render::bake::BakeConfig::from_options(&gpu_opts, palette_ver);
            let host_ref: &mut dyn ClientHost = host;
            let live_level = if live_view { self.capture.level } else { None };
            let (target_store, target_gpu, target_bake) = if live_view {
                (&self.store, &mut self.region_gpu, &mut self.map_bake)
            } else {
                (
                    &self.viewed_store,
                    &mut self.viewed_region_gpu,
                    &mut self.viewed_bake,
                )
            };
            target_gpu.set_filters(MAP_BASE_FILTER, MAP_LOD_FILTER);
            target_gpu.sync_visible(
                host_ref,
                target_store,
                &mut self.palette,
                target_bake,
                live_level,
                cfg,
                crate::render::region_gpu::VisibleRegionRequest {
                    layer: gpu_opts.layer,
                    rect,
                    center: [
                        self.map_view.center[0].floor() as i32,
                        self.map_view.center[1].floor() as i32,
                    ],
                },
            );
        }

        // Minimap GPU sync: share `region_gpu` when bake settings match the world map (zero extra
        // VRAM), otherwise use `minimap_region_gpu` so opening/closing the world map never
        // invalidates or re-bakes either cache.
        if hud_visible
            && let (Some(track), Some(rect), Some(opts)) =
                (self.capture.player, minimap_rect, minimap_opts.as_ref())
        {
            let mut gpu_opts = opts.clone();
            gpu_opts.shade.brightness = quantized_brightness;
            let cfg = crate::render::bake::BakeConfig::from_options(&gpu_opts, palette_ver);
            let map_light_mode = if self.settings.map_light_overlay {
                1
            } else {
                0
            };
            let host_ref: &mut dyn ClientHost = host;
            let minimap_lod_filter = if self.settings.minimap_anti_aliasing {
                crate::compat::DynamicTextureFilter::Linear
            } else {
                crate::compat::DynamicTextureFilter::Nearest
            };
            let minimap_base_filter = if self.settings.minimap_anti_aliasing {
                crate::compat::DynamicTextureFilter::Linear
            } else {
                crate::compat::DynamicTextureFilter::Nearest
            };
            let bake_configs_match = self.settings.minimap_lighting == self.settings.map_lighting
                && self.settings.minimap_slime == self.settings.map_slime
                && self.settings.minimap_light_overlay.min(3) == map_light_mode;
            let share_gpu = bake_configs_match && !self.settings.minimap_anti_aliasing;
            let own_gpu = !share_gpu;
            if self.minimap_uses_own_gpu && share_gpu {
                self.minimap_region_gpu.release_all(host_ref);
            }
            if bake_configs_match && self.minimap_uses_own_gpu != own_gpu {
                self.minimap_bake.clear();
            }
            self.minimap_uses_own_gpu = own_gpu;
            if own_gpu {
                let lod_tier = if self.settings.minimap_further_zoomout {
                    1
                } else {
                    0
                };
                self.minimap_region_gpu.set_max_lod_tier(lod_tier);
                self.minimap_region_gpu
                    .set_filters(minimap_base_filter, minimap_lod_filter);
                let target_bake = if bake_configs_match {
                    &mut self.map_bake
                } else {
                    &mut self.minimap_bake
                };
                self.minimap_region_gpu.sync_visible(
                    host_ref,
                    &self.store,
                    &mut self.palette,
                    target_bake,
                    self.capture.level,
                    cfg,
                    crate::render::region_gpu::VisibleRegionRequest {
                        layer: gpu_opts.layer,
                        rect,
                        center: [track.pos[0].floor() as i32, track.pos[2].floor() as i32],
                    },
                );
            } else {
                if !map_active {
                    self.region_gpu
                        .set_filters(minimap_base_filter, minimap_lod_filter);
                }
                self.region_gpu.sync_visible(
                    host_ref,
                    &self.store,
                    &mut self.palette,
                    &mut self.map_bake,
                    self.capture.level,
                    cfg,
                    crate::render::region_gpu::VisibleRegionRequest {
                        layer: gpu_opts.layer,
                        rect,
                        center: [track.pos[0].floor() as i32, track.pos[2].floor() as i32],
                    },
                );
            }

            // Refresh cached minimap HUD text lines only when block coords, layer, angles,
            // or periodic tick bucket change (instead of querying biome/light/clock every frame).
            let block_pos = [
                track.pos[0].floor() as i32,
                track.pos[1].floor() as i32,
                track.pos[2].floor() as i32,
            ];
            let (yaw_k, pitch_k) = if self.settings.minimap_angles {
                (track.yaw.round() as i32, track.pitch.round() as i32)
            } else {
                (0, 0)
            };
            let tick_bucket = self.capture.current_tick() / 10;
            let info_key = (block_pos, yaw_k, pitch_k, self.layer, tick_bucket);
            if self.minimap_info_key != Some(info_key) {
                self.minimap_info_lines =
                    minimap::build_info_lines(&*host, &self.settings, track, self);
                self.minimap_info_key = Some(info_key);
            }
        }

        // Live Far Terrain (LOD) background for unexplored surface areas.
        let far_allowed = self.layer == SURFACE_LAYER && self.capture.has_skylight;
        let far_interval = Duration::from_millis(100);
        let far_throttle = self
            .far_last_preload
            .map(|t| t.elapsed() >= far_interval)
            .unwrap_or(true);
        let far_cfg = crate::render::far_terrain::FarConfig {
            palette_version: palette_ver,
            vanilla_colors: self.settings.vanilla_colors,
            biome_colors_in_vanilla: self.settings.biome_colors_in_vanilla,
            shade: {
                let mut s = self.shade_settings_for(&self.dimension, true);
                s.brightness = quantized_brightness;
                s
            },
        };
        if map_active && live_view && far_allowed && self.settings.map_far_terrain {
            if let (Some(rect), Some(opts_tex)) = (map_rect, map_tex_opts.as_ref()) {
                let fw = gw.clamp(128, 384);
                let fh = ((fw as f64) * (gh as f64 / gw.max(1) as f64))
                    .round()
                    .clamp(64.0, 256.0) as u32;
                let far_bpp = opts_tex.bpp * (gw as f64 / fw as f64);
                let loaded = if far_throttle {
                    self.far_last_preload = Some(started);
                    self.far_terrain.preload_view(
                        &*host,
                        &self.store,
                        &mut self.palette,
                        far_cfg,
                        rect,
                        far_bpp,
                    )
                } else {
                    false
                };
                let step = (opts_tex.bpp * 2.0).clamp(4.0, 16.0);
                let key = FarMapKey {
                    cell: [
                        (self.map_view.center[0] / step).floor() as i32,
                        (self.map_view.center[1] / step).floor() as i32,
                    ],
                    bpp_100: (opts_tex.bpp * 100.0).round() as u64,
                    rot: opts_tex.rotation_deg.round() as i32,
                    opacity_100: (self.settings.map_far_terrain_opacity * 100.0).round() as u32,
                    size: [fw, fh],
                    cfg: far_cfg,
                };
                if loaded || !self.far_map_ready || self.far_map_key.as_ref() != Some(&key) {
                    self.far_map_tex.ensure_size(fw, fh);
                    self.far_terrain.render_into(
                        &mut self.far_map_tex.pixels,
                        crate::render::far_terrain::FarRenderView {
                            width: fw,
                            height: fh,
                            center: self.map_view.center,
                            bpp: far_bpp,
                            rotation_deg: opts_tex.rotation_deg,
                            opacity: self.settings.map_far_terrain_opacity,
                        },
                    );
                    self.far_map_tex.mark_dirty();
                    self.far_map_tex.upload_linear(host);
                    self.far_map_ready = self.far_terrain.len() > 0;
                    self.far_map_key = Some(key);
                }
            }
        } else {
            self.far_map_ready = false;
        }
        if hud_visible && far_allowed && self.settings.minimap_far_terrain {
            if let (Some(track), Some(rect), Some(opts)) =
                (self.capture.player, minimap_rect, minimap_opts.as_ref())
            {
                const FS: u32 = 128;
                let far_bpp = opts.bpp * (minimap_size.max(1) as f64 / FS as f64);
                let loaded = if far_throttle {
                    self.far_last_preload = Some(started);
                    self.far_terrain.preload_view(
                        &*host,
                        &self.store,
                        &mut self.palette,
                        far_cfg,
                        rect,
                        far_bpp,
                    )
                } else {
                    false
                };
                let rot_deg = if self.settings.minimap_north_locked {
                    0.0
                } else {
                    track.yaw + 180.0
                };
                let key = FarMinimapKey {
                    cell: [
                        (track.pos[0] / 4.0).floor() as i32,
                        (track.pos[2] / 4.0).floor() as i32,
                    ],
                    bpp_100: (opts.bpp * 100.0).round() as u64,
                    rot: (rot_deg / 2.0).round() as i32,
                    circle: self.settings.minimap_circle,
                    opacity_100: (self.settings.minimap_opacity * 100.0).round() as u32,
                    far_opacity_100: (self.settings.map_far_terrain_opacity * 100.0).round() as u32,
                    minimap_size,
                    cfg: far_cfg,
                };
                if loaded || !self.far_minimap_ready || self.far_minimap_key.as_ref() != Some(&key)
                {
                    self.far_minimap_tex.ensure_size(FS, FS);
                    self.far_terrain.render_into(
                        &mut self.far_minimap_tex.pixels,
                        crate::render::far_terrain::FarRenderView {
                            width: FS,
                            height: FS,
                            center: [track.pos[0], track.pos[2]],
                            bpp: far_bpp,
                            rotation_deg: rot_deg,
                            opacity: self.settings.map_far_terrain_opacity
                                * self.settings.minimap_opacity,
                        },
                    );
                    if self.settings.minimap_circle {
                        minimap::apply_circle_mask(&mut self.far_minimap_tex.pixels, FS);
                    }
                    self.far_minimap_tex.mark_dirty();
                    self.far_minimap_tex.upload_linear(host);
                    self.far_minimap_ready = self.far_terrain.len() > 0;
                    self.far_minimap_key = Some(key);
                }
            }
        } else {
            self.far_minimap_ready = false;
        }

        self.last_compose_ms = started.elapsed().as_secs_f32() * 1000.0;
    }
}

fn on_off_label(host: &dyn ClientHost, on: bool) -> String {
    if on {
        crate::i18n::tr(host, "wayfinder.ui.on", "ON")
    } else {
        crate::i18n::tr(host, "wayfinder.ui.off", "OFF")
    }
}

/// Block-coordinate rectangle `[min_x, max_x, min_z, max_z]` covered by a view, with a one-block
/// margin so slope-neighbour tiles are covered.
fn view_block_rect(opts: &ComposeOptions) -> [i32; 4] {
    let w = opts.width as f32;
    let h = opts.height as f32;
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_z = f64::INFINITY;
    let mut max_z = f64::NEG_INFINITY;
    for (px, py) in [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)] {
        let world = view_to_world(opts, px, py);
        min_x = min_x.min(world[0]);
        max_x = max_x.max(world[0]);
        min_z = min_z.min(world[1]);
        max_z = max_z.max(world[1]);
    }
    let f = |v: f64| -> i32 {
        v.floor()
            .clamp(i32::MIN as f64 + 2.0, i32::MAX as f64 - 2.0) as i32
    };
    [
        f(min_x).saturating_sub(1),
        f(max_x).saturating_add(1),
        f(min_z).saturating_sub(1),
        f(max_z).saturating_add(1),
    ]
}

#[cfg(test)]
fn rect_intersects_tile(rect: [i32; 4], cx: i32, cz: i32) -> bool {
    let tile_min_x = cx.saturating_mul(16);
    let tile_max_x = tile_min_x.saturating_add(15);
    let tile_min_z = cz.saturating_mul(16);
    let tile_max_z = tile_min_z.saturating_add(15);
    tile_min_x <= rect[1] && tile_max_x >= rect[0] && tile_min_z <= rect[3] && tile_max_z >= rect[2]
}

/// View-pixel offset of `center` from the composed centre `composed_center`.
#[cfg(test)]
fn pan_offset(
    center: [f64; 2],
    composed_center: [f64; 2],
    bpp: f64,
    rotation_deg: f32,
) -> [f32; 2] {
    let dx = center[0] - composed_center[0];
    let dz = center[1] - composed_center[1];
    let theta = (rotation_deg as f64).to_radians();
    let (cos, sin) = (theta.cos(), theta.sin());
    let bpp = if bpp > 1e-9 { bpp } else { 1.0 };
    [
        ((dx * cos + dz * sin) / bpp) as f32,
        ((-dx * sin + dz * cos) / bpp) as f32,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_rect_expands_one_block() {
        let mut opts = ComposeOptions::new(100, 100);
        opts.center = [0.0, 0.0];
        opts.bpp = 1.0;
        assert_eq!(view_block_rect(&opts), [-51, 51, -51, 51]);
    }

    #[test]
    fn tile_intersects_rect() {
        let rect = [0, 20, 0, 20];
        assert!(rect_intersects_tile(rect, 0, 0));
        assert!(rect_intersects_tile(rect, 1, 1));
        assert!(!rect_intersects_tile(rect, 2, 0));
        assert!(!rect_intersects_tile(rect, 0, -1));
        assert!(!rect_intersects_tile(rect, -1, 0));
    }

    #[test]
    fn pan_offset_maps_center_delta_to_view_pixels() {
        let off = pan_offset([10.0, 20.0], [5.0, 10.0], 0.5, 0.0);
        assert!((off[0] - 10.0).abs() < 1e-4, "{off:?}");
        assert!((off[1] - 20.0).abs() < 1e-4, "{off:?}");
        let rotated = pan_offset([1.0, 0.0], [0.0, 0.0], 1.0, 90.0);
        assert!(rotated[0].abs() < 1e-4, "{rotated:?}");
        assert!((rotated[1] + 1.0).abs() < 1e-4, "{rotated:?}");
    }

    #[test]
    fn enlarged_minimap_bpp_matches_effective_zoom() {
        let mut st = AtlasState::new();
        let track = PlayerTrack::default();
        st.settings.minimap_zoom = 2.0;
        st.settings.minimap_enlarged_zoom = 0.0;
        let normal = st.minimap_options(128, 128, &track, false);
        let normal_expected = 1.0 / effective_minimap_zoom(&st.settings, false, st.layer) as f64;
        assert!((normal.bpp - normal_expected).abs() < 1e-6);

        let enlarged = st.minimap_options(256, 256, &track, true);
        let enlarged_expected = 1.0 / effective_minimap_zoom(&st.settings, true, st.layer) as f64;
        assert!((enlarged.bpp - enlarged_expected).abs() < 1e-6);
        // When enlarged_zoom is 0, keep the base zoom (no automatic halving).
        assert!((enlarged.bpp - normal.bpp).abs() < 1e-6);

        st.settings.minimap_enlarged_zoom = 3.0;
        let custom = st.minimap_options(256, 256, &track, true);
        assert!((custom.bpp - (1.0 / 3.0)).abs() < 1e-6);
    }
}
