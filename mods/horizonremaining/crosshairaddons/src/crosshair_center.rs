//! `CrosshairCenter.java`. Centered Crosshair (the other mod) is not a Horizon mod, so the
//! "defer to it" branches are never taken.

use crate::config::crosshair_addons_config as config;

const CROSSHAIR_SIZE: i32 = 15;

pub fn defer_to_other_mod() -> bool {
    false
}

pub fn enabled() -> bool {
    let c = config::get();
    c.mod_enabled && c.center_crosshair && !defer_to_other_mod()
}

pub fn move_attack_indicator_only() -> bool {
    let c = config::get();
    c.mod_enabled && defer_to_other_mod()
}

pub fn icons_shifted() -> bool {
    let c = config::get();
    c.mod_enabled && (defer_to_other_mod() || c.center_crosshair)
}

/// `offsetX()` / `offsetY()`: how far the true screen centre is from vanilla's, in GUI pixels.
/// `window` is the framebuffer size in pixels, `gui` the GUI-scaled size, `scale` the GUI scale.
pub fn offset(screen_pixels: u32, gui_size: i32, gui_scale: f64) -> f32 {
    let vanilla_start = ((gui_size - CROSSHAIR_SIZE) / 2) as f64;
    let centered_start = (screen_pixels as f64 - CROSSHAIR_SIZE as f64 * gui_scale) / 2.0;
    let rounded = (centered_start - vanilla_start * gui_scale + 0.5).floor();
    (rounded / gui_scale) as f32
}
