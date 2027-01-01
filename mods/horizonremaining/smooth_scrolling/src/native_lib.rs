// SPDX-License-Identifier: GPL-3.0-only
//! Horizon native package entry point.

#![deny(unsafe_code)]

#[path = "lib.rs"]
mod core_logic;

pub use core_logic::{chat, config_ui, creative, entry_list, horizon_chat, horizon_hotbar, horizon_lists, hotbar, setting_controls, settings, suggestions, text_input, touchpad, universal_scroll};
use core_logic::frame_retention;
#[cfg(test)]
use core_logic::retention_per_tick;

pub const ICON_PNG: &[u8] = include_bytes!("../icon.png");

#[derive(Default)]
struct SmoothScrolling;

#[mod_api::horizon_mod]
impl mod_api::Hooks for SmoothScrolling {
    fn register(&self, registrar: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        use setting_controls::{Control, FIELDS};
        let defaults = settings::Settings::default();
        for field in FIELDS {
            let (units, suffix) = field.display_units();
            let label = format!("{} / {}{}", field.group, field.name, suffix);
            let spec = match field.control {
                Control::Toggle(read) => mod_api::SettingSpec::toggle(field.key, label, read(defaults)),
                Control::Range { max, step, read } =>
                    mod_api::SettingSpec::range(field.key, label, 0.0, max * units, step * units, (read(defaults) * units).round()),
            };
            registrar.register_setting(spec).expect("invalid Smooth Scrolling setting declaration");
        }
    }
}
