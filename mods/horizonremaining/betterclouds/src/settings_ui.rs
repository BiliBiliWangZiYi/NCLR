// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Minimal Options > Mods anchor so Horizon displays the Config button for Better Clouds.
//!
//! Clicking Config is intercepted by `src/mixins/open_config.rs` and opens our custom
//! settings screen (`Screen::Mod`). The anchor setting is intentionally inert and never
//! read as a config value (in particular, it is not a second source of `enabled`).

use mod_api::{Registrar, SettingSpec};

/// Key of the inert Options > Mods anchor setting.
pub const ANCHOR_KEY: &str = "custom_screen_anchor";

/// Returns the single inert setting registered with Horizon so the Config button appears.
pub fn setting_specs() -> Vec<SettingSpec> {
    vec![SettingSpec::toggle(
        ANCHOR_KEY,
        "betterclouds.config.title",
        false,
    )]
}

/// Registers the Options > Mods anchor with Horizon.
pub fn register_settings(registrar: &mut dyn Registrar) {
    for spec in setting_specs() {
        let _ = registrar.register_setting(spec);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_is_inert_and_not_enabled() {
        let specs = setting_specs();
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].key, ANCHOR_KEY);
        assert_ne!(specs[0].key, "enabled");
    }
}
