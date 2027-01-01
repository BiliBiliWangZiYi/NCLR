// SPDX-License-Identifier: MIT
//! Horizon native package entry point.

#![deny(unsafe_code)]

#[path = "lib.rs"]
mod core_logic;

pub use core_logic::{config_schema, drag, ease, hotbar, settings, slots, tween, window};

/// Packaged 256x256 PNG mod icon, attached to Horizon's Mods screen entry (`list_native_mods`).
pub const ICON_PNG: &[u8] = include_bytes!("../icon.png");
pub const DONATION_URL: &str = "https://www.donationalerts.com/r/sivorytks";

#[derive(Default)]
struct GuiTween;

fn spec_for(entry: config_schema::Entry) -> mod_api::SettingSpec {
    let spec = match entry.kind {
        config_schema::EntryKind::Toggle { default } => {
            mod_api::SettingSpec::toggle(entry.key, entry.label, default)
        }
        config_schema::EntryKind::Range {
            min,
            max,
            step,
            default,
            ..
        } => mod_api::SettingSpec::range(
            entry.key,
            entry.label,
            f64::from(min),
            f64::from(max),
            f64::from(step),
            f64::from(default),
        ),
        config_schema::EntryKind::Ease { default } => {
            let options: Vec<&'static str> =
                ease::Ease::ALL.into_iter().map(ease::Ease::name).collect();
            mod_api::SettingSpec::choice(entry.key, entry.label, options, default as usize)
        }
        config_schema::EntryKind::Style => {
            let options: Vec<&'static str> = settings::StylePreset::ALL
                .into_iter()
                .map(settings::StylePreset::name)
                .collect();
            mod_api::SettingSpec::choice(entry.key, entry.label, options, 0)
        }
        config_schema::EntryKind::ResetAll => {
            mod_api::SettingSpec::toggle(entry.key, entry.label, false)
        }
    };
    spec.tooltip(entry.tooltip)
}

#[mod_api::horizon_mod]
impl mod_api::Hooks for GuiTween {
    fn register(&self, registrar: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        for entry in config_schema::entries() {
            registrar
                .register_setting(spec_for(entry))
                .expect("invalid GUI Tween setting declaration");
        }
    }
}
