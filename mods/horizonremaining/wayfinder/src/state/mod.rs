//! The mod's runtime state and frame composition.
use crate::compat::ClientCompat as _;

mod frame;
mod maps;
mod teleport;
mod waypoints;

use std::collections::VecDeque;
use std::time::Instant;

use mod_api::ClientHost;

use crate::capture::Capture;
use crate::identity::{self, WorldSource};
use crate::model::selection::{
    DEFAULT_MAP_ID, DimensionConfig, MapMeta, SURFACE_LAYER, SelectionMode,
};
use crate::model::waypoint::{Waypoint, WaypointFile};
use crate::render::bake::BakedCache;
use crate::render::far_terrain::FarTerrainCache;
use crate::render::palette::PaletteCache;
use crate::render::region_gpu::RegionGpuCache;
use crate::render::texture::DynamicTexture;
use crate::settings::Settings;
use crate::store::{self, MapStore};
use crate::ui::{MapViewState, Pending, ScreenMode, WaypointUi};

fn default_tp_command() -> String {
    "/tp @s {x} {y} {z}".to_owned()
}
fn default_tp_command_rot() -> String {
    "/tp @s {x} {y} {z} {yaw} 0".to_owned()
}
fn default_dim_tp_command() -> String {
    "/execute in {d} run tp @s {x} {y} {z}".to_owned()
}

/// Persistent mod config (not the registered settings).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ModConfig {
    pub slime_seed: Option<i64>,
    /// Item id that must be carried for the map when "require a map item" is on; `None` means
    /// the vanilla map items (`minecraft:filled_map` / `minecraft:map`).
    pub map_item_id: Option<String>,
    #[serde(default = "default_tp_command")]
    pub tp_command: String,
    #[serde(default = "default_tp_command_rot")]
    pub tp_command_rot: String,
    #[serde(default = "default_dim_tp_command")]
    pub dim_tp_command: String,
}

impl Default for ModConfig {
    fn default() -> Self {
        Self {
            slime_seed: None,
            map_item_id: None,
            tp_command: default_tp_command(),
            tp_command_rot: default_tp_command_rot(),
            dim_tp_command: default_dim_tp_command(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FarMapKey {
    cell: [i32; 2],
    bpp_100: u64,
    rot: i32,
    opacity_100: u32,
    size: [u32; 2],
    cfg: crate::render::far_terrain::FarConfig,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FarMinimapKey {
    cell: [i32; 2],
    bpp_100: u64,
    rot: i32,
    circle: bool,
    opacity_100: u32,
    far_opacity_100: u32,
    minimap_size: u32,
    cfg: crate::render::far_terrain::FarConfig,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilteredWpKey {
    pub filter: String,
    pub sort_mode: u8,
    pub current_set: String,
    pub waypoints_rev: u64,
    pub player_block: Option<[i32; 2]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideWpKey {
    pub filter: String,
    pub viewed_dim: String,
    pub waypoints_rev: u64,
    pub all_sets: bool,
    pub show_disabled: bool,
}

pub type SideWpCache = (SideWpKey, Vec<(String, u32, f64, f64)>);
pub type HoverBiomeKey = (i32, i32, String, i32);
pub type HoverBiomeCache = (HoverBiomeKey, Option<String>);

/// Everything the mod keeps while the game runs.
pub struct AtlasState {
    pub settings: Settings,
    pub store: MapStore,
    pub palette: PaletteCache,
    pub capture: Capture,
    pub source: Option<WorldSource>,
    pub dimension: String,
    pub dim_folder: String,
    pub viewed_dimension: String,
    pub viewed_dim_folder: String,
    pub viewed_store: MapStore,
    pub viewed_dim_config: DimensionConfig,
    pub viewed_layer: i32,
    pub viewed_waypoints: WaypointFile,
    pub available_dimensions: Vec<String>,
    pub paired_waypoints: WaypointFile,
    pub paired_dim_scale_ratio: f64,
    pub paired_dim_tag: Option<&'static str>,
    pub dim_config: DimensionConfig,
    pub layer: i32,
    pub waypoint_file: WaypointFile,
    pub waypoint_key: Option<(String, String, String)>,
    /// Shared waypoints received in chat that wait for the player's confirmation.
    pub pending_chat_waypoints: Vec<PendingChatWaypoint>,
    chat_wp_window: Option<Instant>,
    chat_wp_window_count: u32,
    /// Background PNG export job; polled each tick so encoding does not block the game thread.
    pub export_job: Option<crate::ui::export::PendingExport>,
    pub waypoints_dirty: bool,
    pub waypoints_rev: u64,
    pub last_waypoint_save: Option<Instant>,
    pub filtered_wp_cache: Option<(FilteredWpKey, Vec<usize>)>,
    pub side_wp_cache: Option<SideWpCache>,
    pub hover_biome_cache: Option<HoverBiomeCache>,
    pub map_view: MapViewState,
    pub screen_mode: ScreenMode,
    pub waypoint_ui: WaypointUi,
    pub ui_icons_tex: DynamicTexture,
    pub markers_tex: DynamicTexture,
    pub mob_icons_tex: DynamicTexture,
    pub minimap_enlarged: bool,
    /// Smoothly interpolated minimap zoom used for rendering (tracks `effective_minimap_zoom`).
    pub minimap_zoom_cur: f32,
    pub map_bake: BakedCache,
    pub minimap_bake: BakedCache,
    pub viewed_bake: BakedCache,
    pub region_gpu: RegionGpuCache,
    pub minimap_region_gpu: RegionGpuCache,
    pub viewed_region_gpu: RegionGpuCache,
    /// `true` when minimap's bake settings differ from world map's so it renders from
    /// `minimap_region_gpu` without thrashing `region_gpu` on map open/close.
    pub minimap_uses_own_gpu: bool,
    pub far_terrain: FarTerrainCache,
    pub far_map_tex: DynamicTexture,
    pub far_minimap_tex: DynamicTexture,
    pub far_map_ready: bool,
    pub far_minimap_ready: bool,
    pub(crate) far_map_key: Option<FarMapKey>,
    pub(crate) far_minimap_key: Option<FarMinimapKey>,
    /// Cached minimap HUD info lines refreshed only when player block/tick/settings change.
    pub minimap_info_lines: Vec<String>,
    minimap_info_key: Option<([i32; 3], i32, i32, i32, u64)>,
    last_map_preload: Option<(i32, [i32; 4], bool, u64)>,
    last_minimap_preload: Option<(i32, [i32; 4], bool, u64)>,
    settings_dirty: bool,
    views_seen_seq: u64,
    far_last_preload: Option<Instant>,
    pub pending: Pending,
    pub config: ModConfig,
    pub last_error: Option<(String, Instant)>,
    pub last_compose_ms: f32,
    cave_pending_target: Option<(bool, Instant)>,
    pending_spawn_select: bool,
    has_map_item_cached: bool,
    last_item_check_tick: u64,
    respawned_at: Option<u64>,
    was_alive: bool,
    global_brightness: f32,
    /// Dimensions of previous levels whose `client_level_unload` is still expected after a
    /// new `client_level_load` replaced them.
    pending_unloads: VecDeque<String>,
}

#[derive(Clone, Debug)]
pub struct PendingChatWaypoint {
    /// The dimension folder the shared waypoint was sent for at receive time.
    pub dim_folder: String,
    pub wp: Waypoint,
}

impl Default for AtlasState {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            store: MapStore::new(),
            palette: PaletteCache::new(),
            capture: Capture::default(),
            source: None,
            dimension: String::new(),
            dim_folder: String::new(),
            viewed_dimension: String::new(),
            viewed_dim_folder: String::new(),
            viewed_store: MapStore::new(),
            viewed_dim_config: DimensionConfig::default(),
            viewed_layer: SURFACE_LAYER,
            viewed_waypoints: WaypointFile::default(),
            available_dimensions: Vec::new(),
            paired_waypoints: WaypointFile::default(),
            paired_dim_scale_ratio: 1.0,
            paired_dim_tag: None,
            dim_config: DimensionConfig::default(),
            layer: SURFACE_LAYER,
            waypoint_file: WaypointFile::default(),
            waypoint_key: None,
            pending_chat_waypoints: Vec::new(),
            chat_wp_window: None,
            chat_wp_window_count: 0,
            export_job: None,
            waypoints_dirty: false,
            waypoints_rev: 0,
            last_waypoint_save: None,
            filtered_wp_cache: None,
            side_wp_cache: None,
            hover_biome_cache: None,
            map_view: MapViewState {
                bpp: 1.0,
                target_bpp: 1.0,
                ..MapViewState::default()
            },
            screen_mode: ScreenMode::Map,
            waypoint_ui: WaypointUi::default(),
            ui_icons_tex: DynamicTexture::new(crate::render::texture::UI_ICONS_TEXTURE_ID),
            markers_tex: DynamicTexture::new(crate::render::texture::MARKERS_TEXTURE_ID),
            mob_icons_tex: DynamicTexture::new(crate::render::texture::MOB_ICONS_TEXTURE_ID),
            minimap_enlarged: false,
            minimap_zoom_cur: 1.0,
            map_bake: BakedCache::new(4096),
            minimap_bake: BakedCache::new(2048),
            viewed_bake: BakedCache::new(2048),
            region_gpu: RegionGpuCache::with_prefix(64, "wreg"),
            minimap_region_gpu: RegionGpuCache::with_prefix_and_lod(16, "mreg", 0),
            viewed_region_gpu: RegionGpuCache::with_prefix(64, "vreg"),
            minimap_uses_own_gpu: false,
            far_terrain: FarTerrainCache::default(),
            far_map_tex: DynamicTexture::new(crate::render::texture::FAR_MAP_TEXTURE_ID),
            far_minimap_tex: DynamicTexture::new(crate::render::texture::FAR_MINIMAP_TEXTURE_ID),
            far_map_ready: false,
            far_minimap_ready: false,
            far_map_key: None,
            far_minimap_key: None,
            minimap_info_lines: Vec::new(),
            minimap_info_key: None,
            last_map_preload: None,
            last_minimap_preload: None,
            settings_dirty: true,
            views_seen_seq: 0,
            far_last_preload: None,
            pending: Pending::None,
            config: ModConfig::default(),
            last_error: None,
            last_compose_ms: 0.0,
            cave_pending_target: None,
            pending_spawn_select: false,
            has_map_item_cached: true,
            last_item_check_tick: 0,
            respawned_at: None,
            was_alive: true,
            global_brightness: 1.0,
            pending_unloads: VecDeque::new(),
        }
    }
}

impl AtlasState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bump_waypoints_rev(&mut self) {
        self.waypoints_rev = self.waypoints_rev.wrapping_add(1);
    }

    pub fn set_error(&mut self, msg: String) {
        self.last_error = Some((msg, Instant::now()));
    }

    pub fn active_error(&self) -> Option<&str> {
        let (msg, at) = self.last_error.as_ref()?;
        if at.elapsed().as_secs() < 8 {
            Some(msg.as_str())
        } else {
            None
        }
    }

    pub fn refresh_settings(&mut self, host: &dyn ClientHost) {
        self.settings_dirty = false;
        let settings = Settings::load(host);
        if settings != self.settings {
            let depth_changed = settings.cave_mode_depth != self.settings.cave_mode_depth;
            self.settings = settings;
            if depth_changed {
                self.dim_config.cave_mode_depth = self.settings.cave_mode_depth;
                self.save_dimension_config(host);
                self.capture
                    .set_layer_and_depth(self.layer, self.dim_config.cave_mode_depth, true);
            }
            self.minimap_info_key = None;
            self.store.max_loaded = self.settings.max_loaded_regions;
            self.viewed_store.max_loaded = self.settings.max_loaded_regions;
        }
    }

    fn load_config(&mut self, host: &dyn ClientHost) {
        self.config = store::read_json(host, &identity::config_path()).unwrap_or_default();
    }

    /// Start mapping a newly loaded client level.
    pub fn start_level(&mut self, host: &mut dyn ClientHost, dimension: &str) {
        let prev_source_folder = self.source.as_ref().map(|s| s.folder.clone());
        // A previous level is still open (dimension change or a replaced level): flush its map
        // and waypoints, and expect its `client_level_unload` to follow this load.
        if self.source.is_some() {
            self.save_waypoints(&*host, true);
            self.save_dimension_config(&*host);
            if !self.store.source().is_empty() {
                let _ = self.store.flush_all(&*host);
            }
            if !self.dimension.is_empty() {
                self.pending_unloads.push_back(self.dimension.clone());
            }
        }
        self.refresh_settings(host);
        self.pending = Pending::None;
        self.export_job = None;
        self.last_error = None;
        self.cave_pending_target = None;
        self.respawned_at = None;
        self.was_alive = true;
        self.map_view.reset_transient();
        self.map_view.side_panel = 0;
        self.map_view.side_filter.clear();
        self.map_view.centered_once = false;
        self.waypoint_ui.reset_transient();
        self.waypoint_ui.return_to_map = false;
        self.hover_biome_cache = None;
        self.screen_mode = ScreenMode::Map;
        self.store.max_loaded = self.settings.max_loaded_regions;
        self.viewed_store.max_loaded = self.settings.max_loaded_regions;

        let differentiate = self.settings.differentiate_by_address;
        let server = host.client_session().client_server();
        self.source = WorldSource::from_server(server.as_ref(), differentiate);
        let same_source = prev_source_folder.is_some()
            && prev_source_folder.as_deref() == self.source.as_ref().map(|s| s.folder.as_str());
        if !same_source {
            self.pending_chat_waypoints.clear();
        }
        self.dimension = dimension.to_owned();
        self.dim_folder = identity::dimension_folder(dimension);
        self.viewed_dimension = self.dimension.clone();
        self.viewed_dim_folder = self.dim_folder.clone();
        self.viewed_store.reset();
        self.viewed_bake.clear();
        self.viewed_dim_config = DimensionConfig::default();
        self.viewed_layer = SURFACE_LAYER;
        self.viewed_waypoints = WaypointFile::default();
        self.load_config(host);

        // Load the dimension's map selection config.
        let mut config = self
            .source
            .as_ref()
            .and_then(|s| {
                store::read_json::<DimensionConfig>(
                    host,
                    &identity::dimension_config_path(&s.folder, &self.dim_folder),
                )
            })
            .unwrap_or_else(|| {
                let mode = match self.settings.selection_mode {
                    1 => SelectionMode::Manual,
                    2 => SelectionMode::WorldSpawn,
                    _ => SelectionMode::Single,
                };
                DimensionConfig {
                    cave_mode_type: self.settings.default_cave_mode,
                    cave_mode_depth: self.settings.cave_mode_depth,
                    mode,
                    confirmed: mode != SelectionMode::Manual,
                    ..DimensionConfig::default()
                }
            });
        config.ensure();
        let manual_needs_choice = config.mode == SelectionMode::Manual && !config.confirmed;
        let mut selected_spawn: Option<[i32; 3]> = None;
        if config.mode == SelectionMode::WorldSpawn {
            let spawn = host
                .client_session()
                .client_level()
                .and_then(|level| level.respawn_data(&*host))
                .map(|data| data.pos);
            if let Some(sp) = spawn {
                let target_id = config.automatic_map_id(Some(sp), None);
                config.selected = Some(target_id);
                selected_spawn = Some([sp[0] >> 6, sp[1] >> 6, sp[2] >> 6]);
                self.pending_spawn_select = false;
            } else {
                self.pending_spawn_select = true;
            }
        } else {
            self.pending_spawn_select = false;
        }
        let map_id = config.map_id().to_owned();
        if config.maps.iter().all(|m| m.id != map_id) {
            let name = if map_id == DEFAULT_MAP_ID {
                crate::i18n::tr(&*host, "wayfinder.ui.default_map", "Default")
            } else {
                map_id.clone()
            };
            let mut meta = MapMeta::new(&map_id, &name, now_millis());
            meta.spawn_key = selected_spawn;
            config.add_map(meta);
        }
        config.ensure();
        self.dim_config = config;
        if manual_needs_choice {
            let msg = crate::i18n::tr(
                &*host,
                "wayfinder.msg.manual_select_map",
                "Choose a map in the Maps menu",
            );
            self.waypoint_ui.set_message(msg);
            self.map_view.map_menu_open = true;
        }

        let map_id = self.dim_config.map_id().to_owned();
        if let Some(source) = &self.source {
            self.store
                .configure(&source.folder, &self.dim_folder, &map_id);
            self.waypoint_key = None;
            self.ensure_waypoints(host);
            self.save_dimension_config(host);
            self.discover_dimensions(host);
            self.refresh_paired_waypoints(host);
        } else {
            self.store.reset();
            self.waypoint_file = WaypointFile::default();
            self.waypoint_key = None;
            self.available_dimensions.clear();
            self.paired_waypoints = WaypointFile::default();
            self.paired_dim_tag = None;
            self.paired_dim_scale_ratio = 1.0;
        }

        self.layer = SURFACE_LAYER;
        self.capture.active_layer = SURFACE_LAYER;
        self.capture.active_depth = self.dim_config.cave_mode_depth;
        self.capture.start_level(host, dimension);
        if self.capture.player.is_none() {
            self.capture.update_player(host);
        }
        self.has_map_item_cached = self.carries_map_item(&*host);
        self.last_item_check_tick = self.capture.current_tick();
        if let Some(track) = self.capture.player
            && !self.map_view.centered_once
        {
            self.map_view.center = [track.pos[0], track.pos[2]];
            self.map_view.centered_once = true;
        }
        self.minimap_info_key = None;
        self.last_map_preload = None;
        self.last_minimap_preload = None;
        self.far_terrain.clear();
        self.far_map_ready = false;
        self.far_minimap_ready = false;
        self.far_map_key = None;
        self.far_minimap_key = None;
        self.map_bake.clear();
        self.minimap_bake.clear();
        self.region_gpu.release_all(host);
        self.minimap_region_gpu.release_all(host);
        self.viewed_region_gpu.release_all(host);
    }

    /// A level unloaded: ignore the old level's unload that follows a replacement load.
    pub fn on_level_unload(&mut self, host: &mut dyn ClientHost, dimension: &str) {
        if let Some(pos) = self.pending_unloads.iter().position(|d| d == dimension) {
            self.pending_unloads.remove(pos);
            return;
        }
        self.leave_level(host);
    }

    /// Persist and forget the current level.
    pub fn leave_level(&mut self, host: &mut dyn ClientHost) {
        self.pending_unloads.clear();
        self.save_waypoints(host, true);
        self.save_dimension_config(host);
        if !self.store.source().is_empty() {
            let flushed = self.store.flush_all(host);
            if !flushed {
                eprintln!("wayfinder: some map regions could not be saved before leaving");
            }
        }
        self.store.reset();
        self.viewed_store.reset();
        self.map_bake.clear();
        self.minimap_bake.clear();
        self.viewed_bake.clear();
        self.region_gpu.release_all(host);
        self.minimap_region_gpu.release_all(host);
        self.viewed_region_gpu.release_all(host);
        self.minimap_info_lines.clear();
        self.minimap_info_key = None;
        self.last_map_preload = None;
        self.last_minimap_preload = None;
        self.capture.reset();
        self.source = None;
        self.dimension.clear();
        self.viewed_dimension.clear();
        self.viewed_dim_folder.clear();
        self.viewed_dim_config = DimensionConfig::default();
        self.viewed_layer = SURFACE_LAYER;
        self.viewed_waypoints = WaypointFile::default();
        self.available_dimensions.clear();
        self.paired_waypoints = WaypointFile::default();
        self.paired_dim_tag = None;
        self.paired_dim_scale_ratio = 1.0;
        self.waypoint_file = WaypointFile::default();
        self.waypoint_key = None;
        self.pending = Pending::None;
        self.export_job = None;
        self.pending_chat_waypoints.clear();
        self.last_error = None;
        self.cave_pending_target = None;
        self.pending_spawn_select = false;
        self.respawned_at = None;
        self.was_alive = true;
        self.map_view.reset_transient();
        self.map_view.side_panel = 0;
        self.map_view.side_filter.clear();
        self.map_view.centered_once = false;
        self.waypoint_ui.selected = None;
        self.waypoint_ui.filter.clear();
        self.waypoint_ui.reset_transient();
        self.waypoint_ui.return_to_map = false;
        self.filtered_wp_cache = None;
        self.side_wp_cache = None;
        self.hover_biome_cache = None;
        self.far_terrain.clear();
        self.far_map_ready = false;
        self.far_minimap_ready = false;
        self.far_map_key = None;
        self.far_minimap_key = None;
        self.minimap_enlarged = false;
        self.minimap_zoom_cur = 1.0;
    }

    /// Best-effort save on game shutdown.
    pub fn stopping(&mut self, host: &mut dyn ClientHost) {
        self.save_waypoints(host, true);
        self.save_dimension_config(host);
        if !self.store.source().is_empty() {
            let _ = self.store.flush_all(host);
        }
        self.ui_icons_tex.release(host);
        self.markers_tex.release(host);
        self.mob_icons_tex.release(host);
        self.far_map_tex.release(host);
        self.far_minimap_tex.release(host);
        self.region_gpu.release_all(host);
        self.minimap_region_gpu.release_all(host);
        self.viewed_region_gpu.release_all(host);
    }

    pub fn save_dimension_config(&self, host: &dyn ClientHost) {
        let Some(source) = &self.source else {
            return;
        };
        let path = identity::dimension_config_path(&source.folder, &self.dim_folder);
        if !store::write_json(host, &path, &self.dim_config) {
            // Reported by write_json already.
        }
    }

    /// Write a registered setting and mark the snapshot stale so the next tick reloads it
    /// (`ClientHost::set_setting` itself does not fire `setting_changed`).
    pub fn write_setting(&mut self, host: &dyn ClientHost, key: &str, value: &str) {
        host.set_setting(crate::MOD_ID, key, value);
        self.settings_dirty = true;
    }

    /// Whether the player carries a configured map item (main hand, off hand, or inventory).
    fn carries_map_item(&self, host: &dyn ClientHost) -> bool {
        let matches_item = |id: &str| match self.config.map_item_id.as_deref() {
            Some(want) => id == want,
            None => id == "minecraft:filled_map" || id == "minecraft:map",
        };
        if let Some(off) = host.local_held_stack(mod_api::Hand::Off)
            && matches_item(&off.item().id(host))
        {
            return true;
        }
        if let Some(main) = host.local_held_stack(mod_api::Hand::Main)
            && matches_item(&main.item().id(host))
        {
            return true;
        }
        let Some(player) = host.local_player() else {
            return true;
        };
        let Some(stacks) = player.inventory(host) else {
            return true;
        };
        stacks
            .iter()
            .any(|stack| matches_item(&stack.item().id(host)))
    }

    /// Whether the player may see the world map screen ("require a map item" setting).
    pub fn has_map_item(&self, _host: &dyn ClientHost) -> bool {
        !self.settings.map_item_only || self.has_map_item_cached
    }

    /// Whether the player may see the minimap ("require a map item" setting).
    pub fn has_minimap_item(&self, _host: &dyn ClientHost) -> bool {
        !self.settings.minimap_item_only || self.has_map_item_cached
    }
}

pub(super) fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The client's GUI size in GUI pixels (window size divided by the GUI scale), bounded.
pub fn gui_size(host: &dyn ClientHost) -> [u32; 2] {
    let scale = host.gui_scale().unwrap_or(2).max(1);
    match host.window_size() {
        Some([w, h]) => [
            ((w.saturating_add(scale - 1)) / scale).clamp(64, 4096),
            ((h.saturating_add(scale - 1)) / scale).clamp(64, 4096),
        ],
        None => [640, 360],
    }
}

/// The effective minimap zoom: optional further zoom-out (0.5x), enlarged zoom override, and
/// cave-mode multiplier, capped at 6x.
pub fn effective_minimap_zoom(settings: &Settings, enlarged: bool, layer: i32) -> f32 {
    let mut zoom = settings.minimap_zoom as f64;
    if zoom < 1.0 && !settings.minimap_further_zoomout {
        zoom = 1.0;
    }
    if enlarged && settings.minimap_enlarged_zoom >= 0.5 {
        zoom = settings.minimap_enlarged_zoom as f64;
    }
    if layer != SURFACE_LAYER {
        zoom *= settings.minimap_cave_zoom.max(1.0) as f64;
    }
    let min = if enlarged || settings.minimap_further_zoomout {
        0.25
    } else {
        1.0
    };
    zoom.clamp(min, 6.0) as f32
}

/// The side length a minimap image is drawn at. `base <= 0` picks an automatic size for the
/// current screen.
pub fn effective_minimap_size(base: f32, enlarged: bool, gui_w: u32, gui_h: u32) -> u32 {
    let base = if base <= 0.0 {
        let min_side = gui_w.min(gui_h) as f32;
        (min_side * 0.24).clamp(64.0, 240.0)
    } else {
        base.clamp(32.0, 512.0)
    };
    let size = if enlarged {
        (gui_w.min(gui_h) as f32 * 0.75).max(base).min(512.0)
    } else {
        base
    };
    size.round().clamp(32.0, 512.0) as u32
}
