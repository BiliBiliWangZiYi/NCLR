//! Dimension discovery, map switching/management, cave mode, and layer selection.

use mod_api::{ClientHost, LevelRef};

use crate::identity;
use crate::model::selection::{
    DEFAULT_MAP_ID, DimensionConfig, FULL_CAVE_LAYER, MapMeta, SURFACE_LAYER, SelectionMode,
};
use crate::model::shading::ShadeSettings;
use crate::model::waypoint::WaypointFile;
use crate::render::compose::CaveShade;
use crate::store::{self, MapStore};

use super::{AtlasState, now_millis};

impl AtlasState {
    pub fn is_viewing_live_dimension(&self) -> bool {
        self.viewed_dimension.is_empty() || self.viewed_dimension == self.dimension
    }

    pub fn active_map_store(&self) -> &MapStore {
        if self.is_viewing_live_dimension() {
            &self.store
        } else {
            &self.viewed_store
        }
    }

    pub fn active_map_store_mut(&mut self) -> &mut MapStore {
        if self.is_viewing_live_dimension() {
            &mut self.store
        } else {
            &mut self.viewed_store
        }
    }

    pub fn active_map_waypoints(&self) -> &WaypointFile {
        if self.is_viewing_live_dimension() {
            &self.waypoint_file
        } else {
            &self.viewed_waypoints
        }
    }

    pub fn active_map_layer(&self, _host: &dyn ClientHost) -> i32 {
        if self.is_viewing_live_dimension() {
            self.layer
        } else {
            self.viewed_layer
        }
    }

    pub(super) fn shade_settings_for(&self, dim: &str, is_live: bool) -> ShadeSettings {
        let shadow = if dim.contains("the_nether") {
            [0.95, 0.25, 0.20]
        } else if dim.ends_with("overworld") || dim.is_empty() {
            [0.55, 0.70, 1.0]
        } else {
            [1.0, 1.0, 1.0]
        };
        let brightness = if is_live {
            self.global_brightness
        } else if dim.contains("the_nether") {
            0.85
        } else {
            1.0
        };
        ShadeSettings {
            terrain_depth: self.settings.terrain_depth,
            terrain_slopes: self.settings.terrain_slopes,
            light_shading: self.settings.map_lighting,
            legible_caves: self.settings.legible_cave_maps,
            shadow,
            brightness,
        }
    }

    fn resolve_viewed_layer(
        &self,
        host: &dyn ClientHost,
        source_folder: &str,
        map_id: &str,
    ) -> i32 {
        if self.is_viewing_live_dimension() {
            return self.layer;
        }
        if !self.viewed_dimension.contains("the_nether") {
            return SURFACE_LAYER;
        }
        match self.viewed_dim_config.cave_mode_type {
            0 => SURFACE_LAYER,
            2 => FULL_CAVE_LAYER,
            _ => {
                if let Some(y) = self.viewed_dim_config.cave_mode_start {
                    return y;
                }
                let caves_dir = format!(
                    "worlds/{source_folder}/{}/maps/{map_id}/caves",
                    self.viewed_dim_folder
                );
                let mut existing: Vec<i32> = store::list_folder(host, &caves_dir)
                    .into_iter()
                    .filter_map(|e| e.parse::<i32>().ok())
                    .filter(|&k| k != SURFACE_LAYER && k != FULL_CAVE_LAYER)
                    .collect();
                existing.sort_unstable();
                if let Some(&k) = existing
                    .iter()
                    .find(|&&k| k == 4)
                    .or_else(|| existing.last())
                {
                    k.saturating_mul(16)
                } else {
                    4 * 16
                }
            }
        }
    }

    pub fn discover_dimensions(&mut self, host: &dyn ClientHost) {
        let mut dims = vec![
            "minecraft:overworld".to_owned(),
            "minecraft:the_nether".to_owned(),
            "minecraft:the_end".to_owned(),
        ];
        if !self.dimension.is_empty() && !dims.contains(&self.dimension) {
            dims.push(self.dimension.clone());
        }
        if let Some(source) = &self.source {
            let folder = format!("worlds/{}", source.folder);
            for entry in store::list_folder(host, &folder) {
                let cfg_path = identity::dimension_config_path(&source.folder, &entry);
                if store::read_json::<DimensionConfig>(host, &cfg_path).is_none() {
                    continue;
                }
                let dim = identity::folder_to_dimension(&entry);
                if !dim.is_empty() && !dims.contains(&dim) {
                    dims.push(dim);
                }
            }
        }
        self.available_dimensions = dims;
    }

    pub fn switch_viewed_dimension(&mut self, host: &dyn ClientHost, target_dim: &str) {
        if target_dim.is_empty() || self.viewed_dimension == target_dim {
            return;
        }
        let old_scale = identity::dim_coord_scale(&self.viewed_dimension);
        let new_scale = identity::dim_coord_scale(target_dim);
        if new_scale > 0.0 {
            let factor = old_scale / new_scale;
            self.map_view.center[0] *= factor;
            self.map_view.center[1] *= factor;
        }
        self.viewed_dimension = target_dim.to_owned();
        self.viewed_dim_folder = identity::dimension_folder(target_dim);
        if self.is_viewing_live_dimension() {
            self.viewed_store.reset();
            self.viewed_bake.clear();
            self.viewed_dim_config = DimensionConfig::default();
            self.viewed_layer = self.layer;
            self.viewed_waypoints = WaypointFile::default();
            self.viewed_region_gpu.invalidate();
        } else if let Some(source) = self.source.clone() {
            let mut dim_cfg = store::read_json::<DimensionConfig>(
                host,
                &identity::dimension_config_path(&source.folder, &self.viewed_dim_folder),
            )
            .unwrap_or_default();
            dim_cfg.ensure();
            let map_id = dim_cfg.map_id().to_owned();
            self.viewed_dim_config = dim_cfg;
            self.viewed_layer = self.resolve_viewed_layer(host, &source.folder, &map_id);
            self.viewed_store.max_loaded = self.settings.max_loaded_regions;
            self.viewed_store
                .configure(&source.folder, &self.viewed_dim_folder, &map_id);
            let wp_path =
                identity::waypoints_path(&source.folder, &map_id, &self.viewed_dim_folder);
            self.viewed_waypoints = store::read_json(host, &wp_path).unwrap_or_default();
            self.viewed_bake.clear();
            self.viewed_region_gpu.invalidate();
        }
        self.last_map_preload = None;
        self.export_job = None;
        self.hover_biome_cache = None;
        self.bump_waypoints_rev();
        self.far_map_ready = false;
        self.far_map_key = None;
    }

    pub fn cycle_viewed_dimension(&mut self, host: &dyn ClientHost) {
        if self.available_dimensions.is_empty() {
            self.discover_dimensions(host);
        }
        if self.available_dimensions.len() <= 1 {
            return;
        }
        let cur = self
            .available_dimensions
            .iter()
            .position(|d| d == &self.viewed_dimension)
            .unwrap_or(0);
        let next = self.available_dimensions[(cur + 1) % self.available_dimensions.len()].clone();
        self.switch_viewed_dimension(host, &next);
    }

    pub fn set_cave_top_y(&mut self, host: &dyn ClientHost, top_y: Option<i32>) {
        let max_top = self.capture.max_y.saturating_sub(1).max(self.capture.min_y);
        self.dim_config.cave_mode_start = top_y.map(|y| y.clamp(self.capture.min_y, max_top));
        if self.dim_config.cave_mode_start.is_some() && self.dim_config.cave_mode_type != 1 {
            self.dim_config.cave_mode_type = 1;
        }
        self.save_dimension_config(host);
        let desired = self.desired_layer(host, self.capture.level);
        self.layer = desired;
        if self.is_viewing_live_dimension() {
            self.viewed_layer = desired;
        }
        self.capture
            .set_layer_and_depth(desired, self.dim_config.cave_mode_depth, true);
        self.far_terrain.clear();
        self.far_map_ready = false;
        self.far_minimap_ready = false;
        self.far_map_key = None;
        self.far_minimap_key = None;
    }

    pub fn cycle_cave_mode(&mut self, host: &dyn ClientHost) {
        if !self.settings.cave_mode_allowed {
            return;
        }
        self.dim_config.cave_mode_type = (self.dim_config.cave_mode_type + 1) % 3;
        self.save_dimension_config(host);
        let desired = self.desired_layer(host, self.capture.level);
        self.layer = desired;
        if self.is_viewing_live_dimension() {
            self.viewed_layer = desired;
        }
        self.cave_pending_target = None;
        self.capture
            .set_layer_and_depth(desired, self.dim_config.cave_mode_depth, true);
        self.far_terrain.clear();
        self.far_map_ready = false;
        self.far_minimap_ready = false;
        self.far_map_key = None;
        self.far_minimap_key = None;
    }

    pub fn rename_current_map(&mut self, host: &dyn ClientHost, new_name: &str) {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return;
        }
        let id = self.dim_config.map_id().to_owned();
        if let Some(meta) = self.dim_config.map_mut(&id) {
            meta.name = trimmed.to_owned();
            self.save_dimension_config(host);
        }
    }

    /// Switch the active map instance of this dimension, optionally flushing the old one first.
    pub fn switch_map(&mut self, host: &dyn ClientHost, map_id: &str) {
        self.switch_map_inner(host, map_id, true);
    }

    fn switch_map_inner(&mut self, host: &dyn ClientHost, map_id: &str, flush_old: bool) {
        if self.source.is_none() {
            return;
        }
        if self.store.map_id() == map_id {
            if self.dim_config.mode == SelectionMode::Manual && !self.dim_config.confirmed {
                self.dim_config.confirmed = true;
                self.save_dimension_config(host);
            }
            return;
        }
        if self.dim_config.maps.iter().all(|m| m.id != map_id) {
            self.dim_config
                .add_map(MapMeta::new(map_id, map_id, now_millis()));
        }
        if flush_old {
            self.save_waypoints(host, true);
            let flushed = self.store.flush_all(host);
            if !flushed {
                let msg = crate::i18n::tr(
                    host,
                    "wayfinder.msg.old_map_save_failed",
                    "Could not save the old map's regions",
                );
                self.set_error(msg);
            }
        }
        self.dim_config.selected = Some(map_id.to_owned());
        if self.dim_config.mode == SelectionMode::Manual {
            self.dim_config.confirmed = true;
        }
        self.save_dimension_config(host);
        if let Some(source) = self.source.clone() {
            self.store
                .configure(&source.folder, &self.dim_folder, map_id);
        }
        self.waypoint_key = None;
        self.ensure_waypoints(host);
        self.capture.requeue_all();
        self.capture.known_bounds = None;
        self.minimap_info_key = None;
        self.last_map_preload = None;
        self.last_minimap_preload = None;
        self.map_bake.clear();
        self.minimap_bake.clear();
        self.far_terrain.clear();
        self.far_map_ready = false;
        self.far_minimap_ready = false;
        self.far_map_key = None;
        self.far_minimap_key = None;
        self.region_gpu.invalidate();
        self.minimap_region_gpu.invalidate();
        self.export_job = None;
        self.hover_biome_cache = None;
        self.map_view.reset_transient();
        self.waypoint_ui.selected = None;
        self.waypoint_ui.reset_transient();
    }

    fn folder_has_wfd(host: &dyn ClientHost, base: &str) -> bool {
        if store::list_folder(host, base)
            .iter()
            .any(|e| e.ends_with(".wfd"))
        {
            return true;
        }
        let caves = format!("{base}/caves");
        for layer_dir in store::list_folder(host, &caves) {
            if store::list_folder(host, &format!("{caves}/{layer_dir}"))
                .iter()
                .any(|e| e.ends_with(".wfd"))
            {
                return true;
            }
        }
        false
    }

    /// Create a new map instance for this dimension and switch to it.
    pub fn new_map(&mut self, host: &dyn ClientHost) {
        let Some(source_folder) = self.source.as_ref().map(|s| s.folder.clone()) else {
            return;
        };
        let mut n = 1usize;
        let id = loop {
            let candidate = format!("map_{n}");
            let unused_in_cfg = self.dim_config.maps.iter().all(|m| m.id != candidate);
            let dir = format!(
                "worlds/{source_folder}/{}/maps/{candidate}",
                self.dim_folder
            );
            let unused_on_disk = !Self::folder_has_wfd(host, &dir);
            if unused_in_cfg && unused_on_disk {
                break candidate;
            }
            n += 1;
        };
        let ns = n.to_string();
        let name = crate::i18n::tr_args(host, "wayfinder.ui.map_default_name", "Map {0}", &[&ns]);
        self.dim_config
            .add_map(MapMeta::new(&id, &name, now_millis()));
        self.switch_map(host, &id);
    }

    /// Delete the selected map instance (never the last one), switch to the first remaining,
    /// and best-effort remove the deleted map's files on disk.
    pub fn delete_map(&mut self, host: &dyn ClientHost) {
        if self.source.is_none() {
            return;
        }
        if self.dim_config.maps.len() <= 1 {
            let msg = crate::i18n::tr(
                host,
                "wayfinder.msg.at_least_one_map",
                "At least one map must remain",
            );
            self.waypoint_ui.set_message(msg);
            return;
        }
        let current = self.dim_config.map_id().to_owned();
        self.dim_config.maps.retain(|m| m.id != current);
        let next = self
            .dim_config
            .maps
            .first()
            .map(|m| m.id.clone())
            .unwrap_or_else(|| DEFAULT_MAP_ID.to_owned());
        self.dim_config.selected = Some(next.clone());
        self.switch_map_inner(host, &next, false);
        self.save_dimension_config(host);
        if let Some(source) = &self.source {
            let base = format!(
                "worlds/{}/{}/maps/{current}",
                source.folder, self.dim_folder
            );
            for entry in store::list_folder(host, &base) {
                store::delete_file(host, &format!("{base}/{entry}"));
            }
            let caves_base = format!("{base}/caves");
            for layer_dir in store::list_folder(host, &caves_base) {
                let lp = format!("{caves_base}/{layer_dir}");
                for entry in store::list_folder(host, &lp) {
                    store::delete_file(host, &format!("{lp}/{entry}"));
                }
            }
            let wp_path = identity::waypoints_path(&source.folder, &current, &self.dim_folder);
            store::delete_file(host, &wp_path);
        }
    }

    /// Cycle the dimension's map selection mode.
    pub fn cycle_selection_mode(&mut self, host: &dyn ClientHost) {
        self.dim_config.mode = match self.dim_config.mode {
            SelectionMode::Single => SelectionMode::Manual,
            SelectionMode::Manual => SelectionMode::WorldSpawn,
            SelectionMode::WorldSpawn => SelectionMode::Single,
        };
        self.dim_config.confirmed = self.dim_config.mode != SelectionMode::Manual;
        if self.dim_config.mode == SelectionMode::WorldSpawn {
            self.pending_spawn_select = true;
        }
        self.save_dimension_config(host);
    }

    /// The layer (cave layer key) the map and minimap should show now.
    pub(super) fn desired_layer(&mut self, host: &dyn ClientHost, level: Option<LevelRef>) -> i32 {
        if !self.settings.cave_mode_allowed {
            return SURFACE_LAYER;
        }
        let max_top = self.capture.max_y.saturating_sub(1).max(self.capture.min_y);
        match self.dim_config.cave_mode_type {
            0 => SURFACE_LAYER,
            2 => FULL_CAVE_LAYER,
            _ => {
                if let Some(y) = self.dim_config.cave_mode_start {
                    return y.clamp(self.capture.min_y, max_top);
                }
                if let Some(level) = level {
                    if let Some(dim) = level.dimension_type(host)
                        && dim.has_ceiling
                        && let Some(track) = self.capture.player
                    {
                        let logical_top = self
                            .capture
                            .min_y
                            .saturating_add(self.capture.logical_height)
                            .saturating_sub(1)
                            .min(max_top)
                            .max(self.capture.min_y);
                        if track.pos[1] >= logical_top as f64 + 1.0 {
                            return SURFACE_LAYER;
                        }
                        return (track.pos[1].floor() as i32)
                            .saturating_add(3)
                            .clamp(self.capture.min_y, logical_top);
                    }
                    if let Some(start) = self.capture.detect_cave_start(host, level) {
                        return start.clamp(self.capture.min_y, max_top);
                    }
                }
                SURFACE_LAYER
            }
        }
    }

    pub(super) fn cave_shade_for(&self, layer: i32, depth: u8) -> Option<CaveShade> {
        if layer == SURFACE_LAYER {
            return None;
        }
        let logical = self.capture.max_y.saturating_sub(self.capture.min_y).max(1);
        let max_top = self.capture.max_y.saturating_sub(1).max(self.capture.min_y);
        if layer == FULL_CAVE_LAYER {
            Some(CaveShade {
                bottom: self.capture.min_y,
                top: self.capture.max_y,
                full: true,
                logical_height: logical,
            })
        } else {
            // Quantize to the 16-block cave storage band so jumping 1 block in caves/Nether
            // never changes `BakeConfig` and never wipes the GPU region cache.
            let band_top = crate::model::coords::cave_layer_key(layer)
                .saturating_mul(16)
                .saturating_add(15)
                .clamp(self.capture.min_y, max_top);
            let bottom = band_top
                .saturating_sub(depth as i32)
                .max(self.capture.min_y);
            Some(CaveShade {
                bottom,
                top: band_top,
                full: false,
                logical_height: logical,
            })
        }
    }
}
