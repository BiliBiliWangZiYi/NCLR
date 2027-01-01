// SPDX-License-Identifier: GPL-3.0-only
//! Settings schema shared with Smooth Scrolling's `smoothscroll.json`.
use crate::{chat::ChatSettings, creative::CreativeSettings, entry_list::EntryListSettings,
    hotbar::HotbarSettings, suggestions::SuggestionSettings, text_input::TextInputSettings,
    touchpad::TouchpadSettings, universal_scroll::UniversalSettings};
use std::cell::Cell;

pub const FORMAT: f32 = 2.7;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Settings {
    pub hotbar: HotbarSettings,
    pub chat: ChatSettings,
    pub suggestions: SuggestionSettings,
    pub creative: CreativeSettings,
    pub resource_pack_compatibility: bool,
    pub entry_list: EntryListSettings,
    pub text_input: TextInputSettings,
    pub touchpad: TouchpadSettings,
    pub universal: UniversalSettings,
    pub mask_debug: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnsupportedFormat(pub f32);

thread_local! {
    static LIVE: Cell<Settings> = Cell::new(Settings::default());
}

pub fn current() -> Settings {
    LIVE.get()
}

pub fn publish(settings: Settings) {
    LIVE.set(settings);
}

impl Settings {
    /// Read the same case-sensitive paths and typed values as Java. An empty
    /// group selects a root key. Keep the reader outside this crate so the
    /// native adapter can use the pinned SDK's JSON parser.
    pub fn from_values(
        number: impl Fn(&str, &str) -> Option<f32>,
        boolean: impl Fn(&str, &str) -> Option<bool>,
    ) -> Result<Self, UnsupportedFormat> {
        let num = |group, key| number(group, key).filter(|value| value.is_finite());
        let format = num("", "Format").unwrap_or(FORMAT);
        if format > FORMAT { return Err(UnsupportedFormat(format)); }
        let mut out = Self::default();
        let read = |group, key, default, max: f32| {
            num(group, key).unwrap_or(default).clamp(0.0, max)
        };
        let flag = |group, key, default| boolean(group, key).unwrap_or(default);
        let legacy = num("", "cfgVersion");
        let ease = |group, key, old_key, flat_key, default| {
            let original = num(group, key);
            let flat = legacy.and_then(|version| {
                let mut value = num("", flat_key)?;
                if version < 1.6 && value >= 1.0 && flat_key != "chatOpeningSpeed" {
                    value = 1.0 / value;
                }
                if version < 1.9 && flat_key == "entryListSpeed" && value == 0.334 {
                    value = 0.5;
                }
                Some(value)
            });
            let value = if format < 2.4 && group != "Text Input Field" {
                num(group, old_key).map(|value| value * 100.0).or(flat).or(original)
            } else {
                flat.or(original)
            };
            let value = value.unwrap_or(default);
            if format < 2.41 && key == "Suggestion Smoothness" && value == 5000.0 {
                50.0
            } else { value.clamp(0.0, 100.0) }
        };

        out.hotbar.smoothness_percent = ease("Hotbar", "Smoothness", "Smoothness", "hotbarSpeed", out.hotbar.smoothness_percent);
        out.hotbar.rollover = flag("Hotbar", "Rollover", out.hotbar.rollover);
        out.hotbar.static_selector = flag("Hotbar", "Static Selector", out.hotbar.static_selector);
        out.chat.smoothness_percent = ease("Chat", "Smoothness", "Smoothness", "chatSpeed", out.chat.smoothness_percent);
        out.chat.opening_smoothness_percent = ease("Chat", "Opening Smoothness", "Opening Speed", "chatOpeningSpeed", out.chat.opening_smoothness_percent);
        out.chat.pixels_per_notch = read("Chat", "Scrolling Speed", out.chat.pixels_per_notch, 100.0);
        out.suggestions.smoothness_percent = ease("Chat", "Suggestion Smoothness", "Suggestion Smoothness", "", out.suggestions.smoothness_percent);
        out.suggestions.pixels_per_notch = read("Chat", "Suggestion Speed", out.suggestions.pixels_per_notch, 100.0);
        out.creative.smoothness_percent = ease("Creative Screen", "Smoothness", "Smoothness", "creativeScreenSpeed", out.creative.smoothness_percent);
        out.creative.pixels_per_notch = read("Creative Screen", "Speed", out.creative.pixels_per_notch, 100.0);
        out.resource_pack_compatibility = flag("Creative Screen", "RP Compatibility Mode", false);
        out.entry_list.smoothness_percent = ease("Entry List", "Smoothness", "Smoothness", "entryListSpeed", out.entry_list.smoothness_percent);
        out.entry_list.pixels_per_notch = f64::from(read("Entry List", "Speed", out.entry_list.pixels_per_notch as f32, 100.0));
        out.text_input.smoothness_percent = read("Text Input Field", "Smoothness", out.text_input.smoothness_percent, 100.0);
        out.text_input.pixels_per_notch = read("Text Input Field", "Speed", out.text_input.pixels_per_notch, 300.0);
        out.text_input.cursor_margin_percent = read("Text Input Field", "Cursor Margin", out.text_input.cursor_margin_percent, 100.0);
        out.text_input.custom_cursor_update = flag("Text Input Field", "Custom Cursor Update", out.text_input.custom_cursor_update);
        out.touchpad.deceleration_percent = read("Touchpad", "Inertia Deceleration", out.touchpad.deceleration_percent, 100.0);
        out.touchpad.stop_threshold = read("Touchpad", "Inertia Stop Threshold", out.touchpad.stop_threshold, 0.5);
        out.touchpad.start_threshold = read("Touchpad", "Inertia Start Threshold", out.touchpad.start_threshold, 1.0);
        out.touchpad.wheel_threshold = read("Touchpad", "Touchpad Threshold", out.touchpad.wheel_threshold, 5.0);
        out.touchpad.time_threshold_seconds = read("Touchpad", "Touchpad Time Threshold", out.touchpad.time_threshold_seconds, 0.25);
        out.touchpad.expect_merged = flag("Touchpad", "Expect Merged Scroll Values", out.touchpad.expect_merged);
        out.universal.enabled = flag("Universal", "Enabled", out.universal.enabled);
        out.universal.graphics = flag("Universal", "Horizon Graphics", out.universal.graphics);
        out.universal.controller = flag("Universal", "Controller Menus", out.universal.controller);
        out.universal.shaders = flag("Universal", "Shader Settings", out.universal.shaders);
        out.universal.extras = flag("Universal", "Horizon Extras", out.universal.extras);
        out.universal.mods = flag("Universal", "Mod Interfaces", out.universal.mods);
        out.universal.controller_input = flag("Universal", "Controller Scrolling", out.universal.controller_input);
        out.universal.smoothness_percent = read("Universal", "Smoothness", out.universal.smoothness_percent, 100.0);
        out.universal.speed_percent = read("Universal", "Animation Speed", out.universal.speed_percent, 300.0);
        out.mask_debug = flag("Misc", "Enable mask debug", false);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predecessor_fraction_units_migrate_only_the_provided_values() {
        let config = Settings::from_values(|group, key| match (group, key) {
            ("", "Format") => Some(2.3),
            ("Hotbar", "Smoothness") => Some(0.3),
            ("Chat", "Opening Speed") => Some(0.2),
            ("Chat", "Suggestion Smoothness") => Some(50.0),
            _ => None,
        }, |_, _| None).unwrap();
        assert_eq!(config.hotbar.smoothness_percent, 30.000002);
        assert_eq!(config.chat.opening_smoothness_percent, 20.0);
        assert_eq!(config.suggestions.smoothness_percent, 50.0);
        assert_eq!(config.creative, CreativeSettings::default());
    }

    #[test]
    fn future_formats_are_rejected_and_nonfinite_values_use_defaults() {
        assert_eq!(Settings::from_values(|_, _| Some(2.8), |_, _| None), Err(UnsupportedFormat(2.8)));
        let config = Settings::from_values(|group, key| match (group, key) {
            ("Hotbar", "Smoothness") => Some(f32::INFINITY),
            ("Creative Screen", "Speed") => Some(500.0),
            _ => None,
        }, |group, key| (group == "Hotbar" && key == "Rollover").then_some(false)).unwrap();
        assert_eq!(config.hotbar.smoothness_percent, 20.0);
        assert!(!config.hotbar.rollover);
        assert_eq!(config.creative.pixels_per_notch, 100.0);
        assert_eq!(config.universal, UniversalSettings::default());
    }

    #[test]
    fn universal_group_parses_and_clamps_preserving_format_2_7_compatibility() {
        let config = Settings::from_values(|group, key| match (group, key) {
            ("", "Format") => Some(2.7),
            ("Universal", "Smoothness") => Some(65.0),
            ("Universal", "Animation Speed") => Some(450.0),
            _ => None,
        }, |group, key| match (group, key) {
            ("Universal", "Horizon Graphics") => Some(false),
            ("Universal", "Controller Scrolling") => Some(false),
            _ => None,
        }).unwrap();
        assert!(config.universal.enabled);
        assert!(!config.universal.graphics);
        assert!(config.universal.shaders);
        assert!(!config.universal.controller_input);
        assert_eq!(config.universal.smoothness_percent, 65.0);
        assert_eq!(config.universal.speed_percent, 300.0);
    }
}
