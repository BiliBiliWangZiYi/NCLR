//! Registered key bindings and the keys the mod handles inside its own screen.

use mod_api::{ClientHost, KeyConflictContext, KeyRegistration, Registrar};

use crate::MOD_ID;

pub const OPEN_MAP: &str = "open_map";
pub const WAYPOINTS_MENU: &str = "waypoints_menu";
pub const NEW_WAYPOINT: &str = "new_waypoint";
pub const SETTINGS: &str = "settings";
pub const ZOOM_IN: &str = "zoom_in";
pub const ZOOM_OUT: &str = "zoom_out";
pub const ENLARGE_MINIMAP: &str = "enlarge_minimap";
pub const TOGGLE_MINIMAP: &str = "toggle_minimap";
pub const TOGGLE_WAYPOINTS: &str = "toggle_waypoints";
pub const TOGGLE_RADAR: &str = "toggle_radar";
pub const TOGGLE_CAVE_MODE: &str = "toggle_cave_mode";
pub const SWITCH_WAYPOINT_SET: &str = "switch_waypoint_set";
pub const TEMPORARY_WAYPOINT: &str = "temporary_waypoint";
pub const EXPORT_MAP: &str = "export_map";
pub const TOGGLE_GRID: &str = "toggle_grid";
pub const TOGGLE_SLIME: &str = "toggle_slime";
pub const LIGHT_OVERLAY: &str = "light_overlay";

const CATEGORY: &str = "wayfinder.key.category";

pub fn register(reg: &mut dyn Registrar) {
    let mappings: [(&str, &str, &str); 17] = [
        (OPEN_MAP, "key.keyboard.m", "wayfinder.key.open_map"),
        (
            WAYPOINTS_MENU,
            "key.keyboard.u",
            "wayfinder.key.waypoints_menu",
        ),
        (NEW_WAYPOINT, "key.keyboard.b", "wayfinder.key.new_waypoint"),
        (SETTINGS, "key.keyboard.y", "wayfinder.key.settings"),
        (ZOOM_IN, "key.keyboard.i", "wayfinder.key.zoom_in"),
        (ZOOM_OUT, "key.keyboard.o", "wayfinder.key.zoom_out"),
        (
            ENLARGE_MINIMAP,
            "key.keyboard.z",
            "wayfinder.key.enlarge_minimap",
        ),
        (
            TOGGLE_MINIMAP,
            "key.keyboard.unknown",
            "wayfinder.key.toggle_minimap",
        ),
        (
            TOGGLE_WAYPOINTS,
            "key.keyboard.unknown",
            "wayfinder.key.toggle_waypoints",
        ),
        (
            TOGGLE_RADAR,
            "key.keyboard.unknown",
            "wayfinder.key.toggle_radar",
        ),
        (
            TOGGLE_CAVE_MODE,
            "key.keyboard.unknown",
            "wayfinder.key.toggle_cave_mode",
        ),
        (
            SWITCH_WAYPOINT_SET,
            "key.keyboard.unknown",
            "wayfinder.key.switch_waypoint_set",
        ),
        (
            TEMPORARY_WAYPOINT,
            "key.keyboard.n",
            "wayfinder.key.temporary_waypoint",
        ),
        (
            EXPORT_MAP,
            "key.keyboard.unknown",
            "wayfinder.key.export_map",
        ),
        (
            TOGGLE_GRID,
            "key.keyboard.unknown",
            "wayfinder.key.toggle_grid",
        ),
        (
            TOGGLE_SLIME,
            "key.keyboard.unknown",
            "wayfinder.key.toggle_slime",
        ),
        (
            LIGHT_OVERLAY,
            "key.keyboard.unknown",
            "wayfinder.key.light_overlay",
        ),
    ];
    for (id, key, label) in mappings {
        reg.register_key_mapping(
            KeyRegistration::new(id, key)
                .label(label)
                .category(CATEGORY)
                .context(KeyConflictContext::InGame),
        );
    }
}

/// Whether a gameplay mapping was clicked since the last call (no screen open).
pub fn clicked(host: &mut dyn ClientHost, id: &str) -> bool {
    host.consume_click(MOD_ID, id)
}
