//! The mod's settings: registered on Options > Mods, read typed through `ClientHost`.

use mod_api::{ClientHost, Registrar};
use crate::compat::SettingSpecBuilder;

use crate::MOD_ID;

/// Translation key prefix for choice options.
const OPT: &str = "wayfinder.option";

pub fn register(reg: &mut dyn Registrar) {
    let mut builder = SettingSpecBuilder::new(MOD_ID);

    builder.group("minimap", |b| {
        b.toggle("enabled", true);
        b.choice(
            "size",
            [
                format!("{OPT}.size.auto"),
                format!("{OPT}.size.96"),
                format!("{OPT}.size.128"),
                format!("{OPT}.size.192"),
                format!("{OPT}.size.256"),
            ],
            0,
        );
        b.choice(
            "shape",
            [format!("{OPT}.shape.square"), format!("{OPT}.shape.circle")],
            0,
        );
        b.choice(
            "corner",
            [
                format!("{OPT}.corner.top_left"),
                format!("{OPT}.corner.top_right"),
                format!("{OPT}.corner.bottom_left"),
                format!("{OPT}.corner.bottom_right"),
            ],
            1,
        );
        b.range("offset_x", -256.0, 256.0, 1.0, 0.0);
        b.range("offset_y", -256.0, 256.0, 1.0, 0.0);
        b.toggle("north_locked", false);
        b.range("zoom", 0.25, 6.0, 0.25, 1.0);
        b.range("arrow_scale", 0.5, 3.0, 0.1, 1.5);
        b.range("arrow_opacity", 10.0, 100.0, 5.0, 100.0);
        b.choice(
            "arrow_color",
            [
                format!("{OPT}.arrow_color.red"),
                format!("{OPT}.arrow_color.green"),
                format!("{OPT}.arrow_color.blue"),
                format!("{OPT}.arrow_color.yellow"),
                format!("{OPT}.arrow_color.purple"),
                format!("{OPT}.arrow_color.white"),
                format!("{OPT}.arrow_color.black"),
                format!("{OPT}.arrow_color.legacy"),
            ],
            0,
        );
        b.range("opacity", 0.25, 1.0, 0.05, 1.0);
        b.toggle("lighting", true);
        b.choice(
            "frame",
            [
                format!("{OPT}.frame.default"),
                format!("{OPT}.frame.thick"),
                format!("{OPT}.frame.thin"),
                format!("{OPT}.frame.off"),
            ],
            0,
        );
        b.color("frame_color", 0x5555FF);
        b.toggle("coords", true);
        b.toggle("biome", false);
        b.toggle("light_level", false);
        b.toggle("clock", false);
        b.toggle("angles", false);
        b.toggle("waypoints", true);
        b.toggle("radar", true);
        b.toggle("grid", false);
        b.toggle("slime_chunks", false);
        b.choice(
            "light_overlay",
            [
                format!("{OPT}.light.off"),
                format!("{OPT}.light.block"),
                format!("{OPT}.light.sky"),
                format!("{OPT}.light.both"),
            ],
            0,
        );
        b.toggle("enlarge_centered", false);
        b.toggle("toggled_enlarged", false);
        b.toggle("item_only", false);
        b.toggle("further_zoomout", false);
        b.range("cave_zoom", 1.0, 4.0, 1.0, 2.0);
        b.range("enlarged_zoom", 0.0, 6.0, 1.0, 0.0);
        b.choice(
            "compass_location",
            [
                format!("{OPT}.compass.off"),
                format!("{OPT}.compass.inside"),
                format!("{OPT}.compass.frame"),
            ],
            1,
        );
        b.range("compass_scale", 0.5, 2.0, 0.1, 1.0);
        b.color("compass_shadow_color", 0x5555FF);
        b.color("compass_north_shadow_color", 0x5555FF);
        b.toggle("compass_over_everything", true);
        b.toggle("hide_under_f3", true);
        b.toggle("hide_under_screen", true);
        b.range("undiscovered_opacity", 0.0, 100.0, 5.0, 50.0);
        b.range("info_bg_opacity", 0.0, 100.0, 5.0, 40.0);
        b.color("info_bg_color", 0x000000);
        b.toggle("anti_aliasing", true);
        b.toggle("far_terrain", false);
        b.choice(
            "info_alignment",
            [
                format!("{OPT}.align.center"),
                format!("{OPT}.align.left"),
                format!("{OPT}.align.right"),
            ],
            0,
        );
    });

    builder.group("map", |b| {
        b.toggle("terrain_depth", true);
        b.choice(
            "terrain_slopes",
            [
                format!("{OPT}.slopes.off"),
                format!("{OPT}.slopes.legacy"),
                format!("{OPT}.slopes.3d"),
                format!("{OPT}.slopes.2d"),
            ],
            2,
        );
        b.choice(
            "colors",
            [
                format!("{OPT}.colors.textures"),
                format!("{OPT}.colors.vanilla"),
            ],
            0,
        );
        b.toggle("biome_colors_in_vanilla", false);
        b.toggle("lighting", true);
        b.toggle("cave_mode_allowed", true);
        b.choice(
            "default_cave_mode",
            [
                format!("{OPT}.cave_mode.off"),
                format!("{OPT}.cave_mode.on"),
                format!("{OPT}.cave_mode.full"),
            ],
            1,
        );
        b.range("cave_mode_depth", 4.0, 64.0, 1.0, 30.0);
        b.toggle("legible_cave_maps", false);
        b.range("cave_mode_toggle_timer", 0.0, 10.0, 0.5, 1.0);
        b.toggle("footsteps", true);
        b.toggle("coordinates", true);
        b.toggle("biome_on_hover", true);
        b.toggle("zoom_buttons", true);
        b.toggle("display_zoom", true);
        b.toggle("display_cave_mode_start", true);
        b.toggle("opening_animation", true);
        b.toggle("display_map_distances", true);
        b.toggle("tracked_players", true);
        b.toggle("display_minimap_radar", true);
        b.toggle("render_waypoints", true);
        b.range("minimum_local_waypoint_zoom", 0.0, 3.0, 0.25, 0.0);
        b.choice(
            "arrow_color",
            [
                format!("{OPT}.arrow_color.follow"),
                format!("{OPT}.arrow_color.red"),
                format!("{OPT}.arrow_color.green"),
                format!("{OPT}.arrow_color.blue"),
                format!("{OPT}.arrow_color.yellow"),
                format!("{OPT}.arrow_color.purple"),
                format!("{OPT}.arrow_color.white"),
                format!("{OPT}.arrow_color.black"),
                format!("{OPT}.arrow_color.legacy"),
            ],
            0,
        );
        b.toggle("chunk_grid", false);
        b.toggle("waypoint_background", true);
        b.range("waypoint_scale", 0.5, 2.0, 0.1, 1.0);
        b.toggle("slime_chunks", false);
        b.toggle("light_overlay", false);
        b.toggle("map_item_only", false);
        b.toggle("skip_world_render", true);
        b.toggle("far_terrain", false);
        b.range("far_terrain_opacity", 20.0, 100.0, 5.0, 75.0);
        b.toggle("unlimited_zoom_in", false);
        b.toggle("unlimited_zoom_out", false);
        b.toggle("differentiate_by_address", true);
        b.range("max_loaded_regions", 16.0, 256.0, 16.0, 64.0);
        b.choice(
            "selection_mode",
            [
                format!("{OPT}.selection.single"),
                format!("{OPT}.selection.manual"),
                format!("{OPT}.selection.world_spawn"),
            ],
            0,
        );
    });

    builder.group("waypoints", |b| {
        b.toggle("enabled", true);
        b.toggle("deathpoints", true);
        b.toggle("keep_old_deathpoints", true);
        b.toggle("delete_reached_deathpoints", true);
        b.toggle("all_sets", false);
        b.toggle("show_disabled", false);
        b.toggle("show_coords", true);
        b.range("distance_world", 16.0, 2048.0, 16.0, 256.0);
        b.toggle("distance_label", true);
        b.toggle("name_label", true);
        b.range("world_icon_scale", 0.5, 2.0, 0.1, 1.0);
        b.toggle("temporary_global", true);
        b.toggle("world_waypoints", true);
        b.toggle("cross_dimension_scale", true);
        b.toggle("world_edge_arrows", false);
        b.range("look_at_angle", 0.0, 45.0, 1.0, 10.0);
        b.toggle("world_clamp_depth", true);
        b.range("minimap_icon_scale", 0.5, 2.0, 0.1, 1.0);
        b.range("minimap_opacity", 10.0, 100.0, 5.0, 90.0);
        b.range("convert_km_at", 0.0, 20000.0, 1000.0, 10000.0);
        b.range("distance_precision", 0.0, 3.0, 1.0, 1.0);
        b.range("opacity_in_world", 10.0, 100.0, 5.0, 80.0);
        b.choice(
            "chat_sharing",
            [
                format!("{OPT}.chat_sharing.off"),
                format!("{OPT}.chat_sharing.ask"),
                format!("{OPT}.chat_sharing.auto"),
            ],
            1,
        );
    });

    builder.group("radar", |b| {
        b.toggle("players", true);
        b.toggle("hostile", true);
        b.toggle("friendly", true);
        b.toggle("items", false);
        b.toggle("other", false);
        b.toggle("names", false);
        b.toggle("hide_invisible", true);
        b.choice(
            "player_icons",
            [
                format!("{OPT}.radar_icons.off"),
                format!("{OPT}.radar_icons.list"),
                format!("{OPT}.radar_icons.always"),
            ],
            2,
        );
        b.choice(
            "mob_icons",
            [
                format!("{OPT}.radar_icons.off"),
                format!("{OPT}.radar_icons.list"),
                format!("{OPT}.radar_icons.always"),
            ],
            2,
        );
        b.range("icon_scale", 0.5, 2.0, 0.1, 1.0);
        b.toggle("entity_models_3d", false);
        b.toggle("item_icons", true);
        b.toggle("smooth_dots", true);
        b.choice(
            "dots_style",
            [format!("{OPT}.dots.default"), format!("{OPT}.dots.legacy")],
            0,
        );
        b.choice(
            "main_entity",
            [
                format!("{OPT}.main_entity.crosshair"),
                format!("{OPT}.main_entity.dot"),
                format!("{OPT}.main_entity.arrow"),
            ],
            2,
        );
        b.range("main_dot_size", 1.0, 4.0, 1.0, 2.0);
        b.range("name_scale", 0.5, 2.0, 0.1, 1.0);
        b.color("players_color", 0xFFFFFF);
        b.color("hostile_color", 0xFFFF55);
        b.color("friendly_color", 0xFFFF55);
        b.color("items_color", 0xFF0000);
        b.color("other_color", 0xFF55FF);
        b.toggle("height_fade", true);
        b.range("height_limit", 5.0, 80.0, 1.0, 20.0);
        b.range("start_fading_at", 0.0, 64.0, 1.0, 0.0);
    });

    builder.group("overlays", |b| {
        b.range("light_min", 0.0, 15.0, 1.0, 0.0);
        b.range("light_max", 0.0, 15.0, 1.0, 7.0);
        b.color("light_color", 0xFFD32A);
    });

    for built in builder.build() {
        let key = built.spec.key.clone();
        if let Err(error) = reg.register_setting(built.spec) {
            eprintln!("wayfinder: setting {key} not registered: {error}");
            continue;
        }
        if let Some(category) = built.category {
            let _ = reg.categorize_setting(&key, &category);
        }
    }
}

/// A typed snapshot of every setting, read once per tick or frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    // minimap
    pub minimap_enabled: bool,
    pub minimap_size: f32,
    pub minimap_circle: bool,
    pub minimap_corner: u8,
    pub minimap_offset: [f32; 2],
    pub minimap_north_locked: bool,
    pub minimap_zoom: f32,
    pub minimap_arrow_scale: f32,
    pub minimap_arrow_opacity: f32,
    pub minimap_further_zoomout: bool,
    pub minimap_cave_zoom: f32,
    pub minimap_enlarged_zoom: f32,
    pub minimap_compass_location: u8,
    pub minimap_compass_scale: f32,
    pub minimap_compass_shadow_color: u32,
    pub minimap_compass_north_shadow_color: u32,
    pub minimap_compass_over_everything: bool,
    pub minimap_arrow_color: u8,
    pub minimap_opacity: f32,
    pub minimap_lighting: bool,
    pub minimap_frame_style: u8,
    pub minimap_frame_color: u32,
    pub minimap_coords: bool,
    pub minimap_biome: bool,
    pub minimap_light_level: bool,
    pub minimap_clock: bool,
    pub minimap_angles: bool,
    pub minimap_waypoints: bool,
    pub minimap_radar: bool,
    pub minimap_grid: bool,
    pub minimap_slime: bool,
    pub minimap_light_overlay: u8,
    pub minimap_enlarge_centered: bool,
    pub minimap_toggled_enlarged: bool,
    pub minimap_item_only: bool,
    pub minimap_hide_under_f3: bool,
    pub minimap_hide_under_screen: bool,
    pub minimap_undiscovered_opacity: f32,
    pub minimap_info_bg_opacity: f32,
    pub minimap_info_bg_color: u32,
    pub minimap_anti_aliasing: bool,
    pub minimap_far_terrain: bool,
    pub minimap_info_alignment: u8,
    // map
    pub terrain_depth: bool,
    pub terrain_slopes: u8,
    pub vanilla_colors: bool,
    pub biome_colors_in_vanilla: bool,
    pub map_lighting: bool,
    pub cave_mode_allowed: bool,
    pub default_cave_mode: u8,
    pub cave_mode_depth: u8,
    pub legible_cave_maps: bool,
    pub cave_mode_toggle_timer: f64,
    pub footsteps: bool,
    pub map_coords: bool,
    pub biome_on_hover: bool,
    pub zoom_buttons: bool,
    pub map_display_zoom: bool,
    pub map_display_cave_start: bool,
    pub map_opening_animation: bool,
    pub map_display_distances: bool,
    pub map_tracked_players: bool,
    pub map_minimum_local_waypoint_zoom: f32,
    pub map_display_minimap_radar: bool,
    pub map_render_waypoints: bool,
    pub map_arrow_color: u8,
    pub map_chunk_grid: bool,
    pub waypoint_background: bool,
    pub waypoint_scale: f32,
    pub map_slime: bool,
    pub map_light_overlay: bool,
    pub map_item_only: bool,
    pub skip_world_render: bool,
    pub map_far_terrain: bool,
    pub map_far_terrain_opacity: f32,
    pub unlimited_zoom_in: bool,
    pub unlimited_zoom_out: bool,
    pub differentiate_by_address: bool,
    pub max_loaded_regions: usize,
    pub selection_mode: u8,
    // waypoints
    pub waypoints_enabled: bool,
    pub deathpoints: bool,
    pub keep_old_deathpoints: bool,
    pub delete_reached_deathpoints: bool,
    pub waypoints_all_sets: bool,
    pub show_disabled_waypoints: bool,
    pub waypoint_coords: bool,
    pub waypoint_distance_world: f32,
    pub waypoint_distance_label: bool,
    pub waypoint_name_label: bool,
    pub waypoint_world_scale: f32,
    pub temporary_waypoints_global: bool,
    pub world_waypoints: bool,
    pub waypoint_cross_dimension_scale: bool,
    pub waypoint_world_edge_arrows: bool,
    pub waypoint_look_at_angle: f32,
    pub waypoint_world_clamp_depth: bool,
    pub waypoint_minimap_scale: f32,
    pub waypoint_minimap_opacity: f32,
    pub waypoint_convert_km_at: f32,
    pub waypoint_distance_precision: usize,
    pub waypoint_opacity_in_world: f32,
    /// How chat waypoint shares are handled: 0 ignore, 1 ask, 2 auto-add.
    pub chat_waypoint_mode: u8,
    // radar
    pub radar_players: bool,
    pub radar_hostile: bool,
    pub radar_friendly: bool,
    pub radar_items: bool,
    pub radar_other: bool,
    pub radar_names: bool,
    pub radar_hide_invisible: bool,
    pub radar_player_icons: u8,
    pub radar_mob_icons: u8,
    pub radar_icon_scale: f32,
    pub radar_entity_models_3d: bool,
    pub radar_item_icons: bool,
    pub radar_smooth_dots: bool,
    pub radar_dots_style: u8,
    pub radar_main_entity: u8,
    pub radar_main_dot_size: u8,
    pub radar_name_scale: f32,
    pub radar_players_color: u32,
    pub radar_hostile_color: u32,
    pub radar_friendly_color: u32,
    pub radar_items_color: u32,
    pub radar_other_color: u32,
    pub radar_height_fade: bool,
    pub radar_height_limit: f32,
    pub radar_start_fading_at: f32,
    // overlays
    pub light_overlay_min: u8,
    pub light_overlay_max: u8,
    pub light_overlay_color: u32,
}

impl Settings {
    pub fn load(host: &dyn ClientHost) -> Self {
        let b = |key: &str, default: bool| host.setting_bool(key).unwrap_or(default);
        let c = |key: &str, default: u32| host.setting_choice(key).unwrap_or(default);
        let r = |key: &str, default: f64| host.setting_f64(key).unwrap_or(default);
        let col = |key: &str, default: u32| host.setting_color(key).unwrap_or(default);
        let size = match c("minimap.size", 0) {
            0 => 0.0,
            1 => 96.0,
            2 => 128.0,
            3 => 192.0,
            _ => 256.0,
        };
        Self {
            minimap_enabled: b("minimap.enabled", true),
            minimap_size: size,
            minimap_circle: c("minimap.shape", 0) == 1,
            minimap_corner: c("minimap.corner", 1) as u8,
            minimap_offset: [
                r("minimap.offset_x", 0.0) as f32,
                r("minimap.offset_y", 0.0) as f32,
            ],
            minimap_north_locked: b("minimap.north_locked", false),
            minimap_zoom: r("minimap.zoom", 1.0) as f32,
            minimap_arrow_scale: r("minimap.arrow_scale", 1.5) as f32,
            minimap_arrow_opacity: (r("minimap.arrow_opacity", 100.0) as f32 / 100.0)
                .clamp(0.1, 1.0),
            minimap_further_zoomout: b("minimap.further_zoomout", false),
            minimap_cave_zoom: r("minimap.cave_zoom", 2.0).clamp(1.0, 4.0) as f32,
            minimap_enlarged_zoom: r("minimap.enlarged_zoom", 0.0).clamp(0.0, 6.0) as f32,
            minimap_compass_location: c("minimap.compass_location", 1).min(2) as u8,
            minimap_compass_scale: r("minimap.compass_scale", 1.0).clamp(0.5, 2.0) as f32,
            minimap_compass_shadow_color: col("minimap.compass_shadow_color", 0x5555FF),
            minimap_compass_north_shadow_color: col("minimap.compass_north_shadow_color", 0x5555FF),
            minimap_compass_over_everything: b("minimap.compass_over_everything", true),
            minimap_arrow_color: c("minimap.arrow_color", 0).min(7) as u8,
            minimap_opacity: r("minimap.opacity", 1.0) as f32,
            minimap_lighting: b("minimap.lighting", true),
            minimap_frame_style: c("minimap.frame", 0).min(3) as u8,
            minimap_frame_color: col("minimap.frame_color", 0x5555FF),
            minimap_coords: b("minimap.coords", true),
            minimap_biome: b("minimap.biome", false),
            minimap_light_level: b("minimap.light_level", false),
            minimap_clock: b("minimap.clock", false),
            minimap_angles: b("minimap.angles", false),
            minimap_waypoints: b("minimap.waypoints", true),
            minimap_radar: b("minimap.radar", true),
            minimap_grid: b("minimap.grid", false),
            minimap_slime: b("minimap.slime_chunks", false),
            minimap_light_overlay: c("minimap.light_overlay", 0).min(3) as u8,
            minimap_enlarge_centered: b("minimap.enlarge_centered", false),
            minimap_toggled_enlarged: b("minimap.toggled_enlarged", false),
            minimap_item_only: b("minimap.item_only", false),
            minimap_hide_under_f3: b("minimap.hide_under_f3", true),
            minimap_hide_under_screen: b("minimap.hide_under_screen", true),
            minimap_undiscovered_opacity: (r("minimap.undiscovered_opacity", 50.0) as f32 / 100.0)
                .clamp(0.0, 1.0),
            minimap_info_bg_opacity: (r("minimap.info_bg_opacity", 40.0) as f32 / 100.0)
                .clamp(0.0, 1.0),
            minimap_info_bg_color: col("minimap.info_bg_color", 0x000000),
            minimap_anti_aliasing: b("minimap.anti_aliasing", true),
            minimap_far_terrain: b("minimap.far_terrain", false),
            minimap_info_alignment: c("minimap.info_alignment", 0).min(2) as u8,
            terrain_depth: b("map.terrain_depth", true),
            terrain_slopes: c("map.terrain_slopes", 2).min(3) as u8,
            vanilla_colors: c("map.colors", 0) == 1,
            biome_colors_in_vanilla: b("map.biome_colors_in_vanilla", false),
            map_lighting: b("map.lighting", true),
            cave_mode_allowed: b("map.cave_mode_allowed", true),
            default_cave_mode: c("map.default_cave_mode", 1).min(2) as u8,
            cave_mode_depth: r("map.cave_mode_depth", 30.0).round().clamp(4.0, 64.0) as u8,
            legible_cave_maps: b("map.legible_cave_maps", false),
            cave_mode_toggle_timer: r("map.cave_mode_toggle_timer", 1.0),
            footsteps: b("map.footsteps", true),
            map_coords: b("map.coordinates", true),
            biome_on_hover: b("map.biome_on_hover", true),
            zoom_buttons: b("map.zoom_buttons", true),
            map_display_zoom: b("map.display_zoom", true),
            map_display_cave_start: b("map.display_cave_mode_start", true),
            map_opening_animation: b("map.opening_animation", true),
            map_display_distances: b("map.display_map_distances", true),
            map_tracked_players: b("map.tracked_players", true),
            map_minimum_local_waypoint_zoom: r("map.minimum_local_waypoint_zoom", 0.0)
                .clamp(0.0, 3.0) as f32,
            map_display_minimap_radar: b("map.display_minimap_radar", true),
            map_render_waypoints: b("map.render_waypoints", true),
            map_arrow_color: c("map.arrow_color", 0).min(8) as u8,
            map_chunk_grid: b("map.chunk_grid", false),
            waypoint_background: b("map.waypoint_background", true),
            waypoint_scale: r("map.waypoint_scale", 1.0) as f32,
            map_slime: b("map.slime_chunks", false),
            map_light_overlay: b("map.light_overlay", false),
            map_item_only: b("map.map_item_only", false),
            skip_world_render: b("map.skip_world_render", true),
            map_far_terrain: b("map.far_terrain", false),
            map_far_terrain_opacity: (r("map.far_terrain_opacity", 75.0) as f32 / 100.0)
                .clamp(0.2, 1.0),
            unlimited_zoom_in: b("map.unlimited_zoom_in", false),
            unlimited_zoom_out: b("map.unlimited_zoom_out", false),
            differentiate_by_address: b("map.differentiate_by_address", true),
            max_loaded_regions: r("map.max_loaded_regions", 64.0).round().clamp(16.0, 256.0)
                as usize,
            selection_mode: c("map.selection_mode", 0).min(2) as u8,
            waypoints_enabled: b("waypoints.enabled", true),
            deathpoints: b("waypoints.deathpoints", true),
            keep_old_deathpoints: b("waypoints.keep_old_deathpoints", true),
            delete_reached_deathpoints: b("waypoints.delete_reached_deathpoints", true),
            waypoints_all_sets: b("waypoints.all_sets", false),
            show_disabled_waypoints: b("waypoints.show_disabled", false),
            waypoint_coords: b("waypoints.show_coords", true),
            waypoint_distance_world: r("waypoints.distance_world", 256.0) as f32,
            waypoint_distance_label: b("waypoints.distance_label", true),
            waypoint_name_label: b("waypoints.name_label", true),
            waypoint_world_scale: r("waypoints.world_icon_scale", 1.0) as f32,
            temporary_waypoints_global: b("waypoints.temporary_global", true),
            world_waypoints: b("waypoints.world_waypoints", true),
            waypoint_cross_dimension_scale: b("waypoints.cross_dimension_scale", true),
            waypoint_world_edge_arrows: b("waypoints.world_edge_arrows", false),
            waypoint_look_at_angle: r("waypoints.look_at_angle", 10.0).clamp(0.0, 45.0) as f32,
            waypoint_world_clamp_depth: b("waypoints.world_clamp_depth", true),
            waypoint_minimap_scale: r("waypoints.minimap_icon_scale", 1.0).clamp(0.5, 2.0) as f32,
            waypoint_minimap_opacity: (r("waypoints.minimap_opacity", 90.0) as f32 / 100.0)
                .clamp(0.1, 1.0),
            waypoint_convert_km_at: r("waypoints.convert_km_at", 10000.0).clamp(0.0, 20000.0)
                as f32,
            waypoint_distance_precision: r("waypoints.distance_precision", 1.0)
                .round()
                .clamp(0.0, 3.0) as usize,
            waypoint_opacity_in_world: (r("waypoints.opacity_in_world", 80.0) as f32 / 100.0)
                .clamp(0.1, 1.0),
            chat_waypoint_mode: c("waypoints.chat_sharing", 1).min(2) as u8,
            radar_players: b("radar.players", true),
            radar_hostile: b("radar.hostile", true),
            radar_friendly: b("radar.friendly", true),
            radar_items: b("radar.items", false),
            radar_other: b("radar.other", false),
            radar_names: b("radar.names", false),
            radar_hide_invisible: b("radar.hide_invisible", true),
            radar_player_icons: c("radar.player_icons", 2).min(2) as u8,
            radar_mob_icons: c("radar.mob_icons", 2).min(2) as u8,
            radar_icon_scale: r("radar.icon_scale", 1.0).clamp(0.5, 2.0) as f32,
            radar_entity_models_3d: b("radar.entity_models_3d", false),
            radar_item_icons: b("radar.item_icons", true),
            radar_smooth_dots: b("radar.smooth_dots", true),
            radar_dots_style: c("radar.dots_style", 0).min(1) as u8,
            radar_main_entity: c("radar.main_entity", 2).min(2) as u8,
            radar_main_dot_size: r("radar.main_dot_size", 2.0).round().clamp(1.0, 4.0) as u8,
            radar_name_scale: r("radar.name_scale", 1.0).clamp(0.5, 2.0) as f32,
            radar_players_color: col("radar.players_color", 0xFFFFFF),
            radar_hostile_color: col("radar.hostile_color", 0xFFFF55),
            radar_friendly_color: col("radar.friendly_color", 0xFFFF55),
            radar_items_color: col("radar.items_color", 0xFF0000),
            radar_other_color: col("radar.other_color", 0xFF55FF),
            radar_height_fade: b("radar.height_fade", true),
            radar_height_limit: r("radar.height_limit", 20.0).round().clamp(5.0, 80.0) as f32,
            radar_start_fading_at: r("radar.start_fading_at", 0.0).round().clamp(0.0, 64.0) as f32,
            light_overlay_min: r("overlays.light_min", 0.0).round().clamp(0.0, 15.0) as u8,
            light_overlay_max: r("overlays.light_max", 7.0).round().clamp(0.0, 15.0) as u8,
            light_overlay_color: col("overlays.light_color", 0xFFD32A),
        }
    }

    #[cfg(test)]
    pub fn cave_mode_type(&self, config_type: u8) -> u8 {
        if !self.cave_mode_allowed {
            0
        } else {
            config_type.min(2)
        }
    }
}

/// The typed settings snapshot's defaults, used before settings are registered (tests).
impl Default for Settings {
    fn default() -> Self {
        Self {
            minimap_enabled: true,
            minimap_size: 0.0,
            minimap_circle: false,
            minimap_corner: 1,
            minimap_offset: [0.0, 0.0],
            minimap_north_locked: false,
            minimap_zoom: 1.0,
            minimap_arrow_scale: 1.5,
            minimap_arrow_opacity: 1.0,
            minimap_further_zoomout: false,
            minimap_cave_zoom: 2.0,
            minimap_enlarged_zoom: 0.0,
            minimap_compass_location: 1,
            minimap_compass_scale: 1.0,
            minimap_compass_shadow_color: 0x5555FF,
            minimap_compass_north_shadow_color: 0x5555FF,
            minimap_compass_over_everything: true,
            minimap_arrow_color: 0,
            minimap_opacity: 1.0,
            minimap_lighting: true,
            minimap_frame_style: 0,
            minimap_frame_color: 0x5555FF,
            minimap_coords: true,
            minimap_biome: false,
            minimap_light_level: false,
            minimap_clock: false,
            minimap_angles: false,
            minimap_waypoints: true,
            minimap_radar: true,
            minimap_grid: false,
            minimap_slime: false,
            minimap_light_overlay: 0,
            minimap_enlarge_centered: false,
            minimap_toggled_enlarged: false,
            minimap_item_only: false,
            minimap_hide_under_f3: true,
            minimap_hide_under_screen: true,
            minimap_undiscovered_opacity: 0.5,
            minimap_info_bg_opacity: 0.4,
            minimap_info_bg_color: 0,
            minimap_anti_aliasing: true,
            minimap_far_terrain: false,
            minimap_info_alignment: 0,
            terrain_depth: true,
            terrain_slopes: 2,
            vanilla_colors: false,
            biome_colors_in_vanilla: false,
            map_lighting: true,
            cave_mode_allowed: true,
            default_cave_mode: 1,
            cave_mode_depth: 30,
            legible_cave_maps: false,
            cave_mode_toggle_timer: 1.0,
            footsteps: true,
            map_coords: true,
            biome_on_hover: true,
            zoom_buttons: true,
            map_display_zoom: true,
            map_display_cave_start: true,
            map_opening_animation: true,
            map_display_distances: true,
            map_tracked_players: true,
            map_minimum_local_waypoint_zoom: 0.0,
            map_display_minimap_radar: true,
            map_render_waypoints: true,
            map_arrow_color: 0,
            map_chunk_grid: false,
            waypoint_background: true,
            waypoint_scale: 1.0,
            map_slime: false,
            map_light_overlay: false,
            map_item_only: false,
            skip_world_render: true,
            map_far_terrain: false,
            map_far_terrain_opacity: 0.75,
            unlimited_zoom_in: false,
            unlimited_zoom_out: false,
            differentiate_by_address: true,
            max_loaded_regions: 64,
            selection_mode: 0,
            waypoints_enabled: true,
            deathpoints: true,
            keep_old_deathpoints: true,
            delete_reached_deathpoints: true,
            waypoints_all_sets: false,
            show_disabled_waypoints: false,
            waypoint_coords: true,
            waypoint_distance_world: 256.0,
            waypoint_distance_label: true,
            waypoint_name_label: true,
            waypoint_world_scale: 1.0,
            temporary_waypoints_global: true,
            world_waypoints: true,
            waypoint_cross_dimension_scale: true,
            waypoint_world_edge_arrows: false,
            waypoint_look_at_angle: 10.0,
            waypoint_world_clamp_depth: true,
            waypoint_minimap_scale: 1.0,
            waypoint_minimap_opacity: 0.9,
            waypoint_convert_km_at: 10000.0,
            waypoint_distance_precision: 1,
            waypoint_opacity_in_world: 0.8,
            chat_waypoint_mode: 1,
            radar_players: true,
            radar_hostile: true,
            radar_friendly: true,
            radar_items: false,
            radar_other: false,
            radar_names: false,
            radar_hide_invisible: true,
            radar_player_icons: 2,
            radar_mob_icons: 2,
            radar_icon_scale: 1.0,
            radar_entity_models_3d: false,
            radar_item_icons: true,
            radar_smooth_dots: true,
            radar_dots_style: 0,
            radar_main_entity: 2,
            radar_main_dot_size: 2,
            radar_name_scale: 1.0,
            radar_players_color: 0xFFFFFF,
            radar_hostile_color: 0xFFFF55,
            radar_friendly_color: 0xFFFF55,
            radar_items_color: 0xFF0000,
            radar_other_color: 0xFF55FF,
            radar_height_fade: true,
            radar_height_limit: 20.0,
            radar_start_fading_at: 0.0,
            light_overlay_min: 0,
            light_overlay_max: 7,
            light_overlay_color: 0xFFD32A,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cave_mode_prefers_config_and_respects_allowed() {
        let mut s = Settings::default();
        assert_eq!(
            s.default_cave_mode, 1,
            "world maps default to automatic cave mode"
        );
        assert_eq!(s.cave_mode_type(0), 0);
        assert_eq!(s.cave_mode_type(2), 2);
        s.cave_mode_allowed = false;
        assert_eq!(s.cave_mode_type(2), 0);
    }

    #[test]
    fn settings_builder_registers_without_errors() {
        // The builder produces valid specs; check every spec passes its own validation.
        let mut builder = SettingSpecBuilder::new(MOD_ID);
        builder.group("g", |b| {
            b.toggle("a", true);
            b.range("b", 0.0, 1.0, 0.5, 0.5);
        });
        for built in builder.build() {
            built.spec.check().unwrap();
        }
    }
}
