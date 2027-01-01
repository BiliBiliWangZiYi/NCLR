// SPDX-License-Identifier: GPL-3.0-only
use crate::settings::Settings;

pub enum Control {
    Toggle(fn(Settings) -> bool),
    Range { max: f64, step: f64, read: fn(Settings) -> f64 },
}

pub struct Field {
    pub key: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub control: Control,
}

impl Field {
    // The pinned native slider prints whole numbers. Expose smaller values
    // in explicit units and keep the original units in smoothscroll.json.
    pub fn display_units(&self) -> (f64, &'static str) {
        match self.key {
            "touchpad_stop_threshold" | "touchpad_start_threshold" => (1000.0, " (thousandths)"),
            "touchpad_wheel_threshold" => (100.0, " (hundredths)"),
            "touchpad_time_threshold_seconds" => (1000.0, " (ms)"),
            _ => (1.0, ""),
        }
    }

    pub fn host_raw(&self, settings: Settings) -> String {
        let (units, _) = self.display_units();
        match self.control {
            Control::Range { read, .. } if units != 1.0 => (read(settings) * units).round().to_string(),
            _ => self.raw(settings),
        }
    }

    pub fn raw(&self, settings: Settings) -> String {
        match self.control {
            Control::Toggle(read) => read(settings).to_string(),
            Control::Range { read, .. } => read(settings).to_string(),
        }
    }
}

pub const FIELDS: &[Field] = &[
    Field { key: "hotbar_smoothness_percent", group: "Hotbar", name: "Smoothness",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.hotbar.smoothness_percent) } },
    Field { key: "hotbar_rollover", group: "Hotbar", name: "Rollover",
        control: Control::Toggle(|s| s.hotbar.rollover) },
    Field { key: "hotbar_static_selector", group: "Hotbar", name: "Static Selector",
        control: Control::Toggle(|s| s.hotbar.static_selector) },
    Field { key: "chat_smoothness_percent", group: "Chat", name: "Smoothness",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.chat.smoothness_percent) } },
    Field { key: "chat_opening_smoothness_percent", group: "Chat", name: "Opening Smoothness",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.chat.opening_smoothness_percent) } },
    Field { key: "chat_pixels_per_notch", group: "Chat", name: "Scrolling Speed",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.chat.pixels_per_notch) } },
    Field { key: "suggestions_smoothness_percent", group: "Chat", name: "Suggestion Smoothness",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.suggestions.smoothness_percent) } },
    Field { key: "suggestions_pixels_per_notch", group: "Chat", name: "Suggestion Speed",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.suggestions.pixels_per_notch) } },
    Field { key: "creative_smoothness_percent", group: "Creative Screen", name: "Smoothness",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.creative.smoothness_percent) } },
    Field { key: "creative_pixels_per_notch", group: "Creative Screen", name: "Speed",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.creative.pixels_per_notch) } },
    Field { key: "resource_pack_compatibility", group: "Creative Screen", name: "RP Compatibility Mode",
        control: Control::Toggle(|s| s.resource_pack_compatibility) },
    Field { key: "entry_list_smoothness_percent", group: "Entry List", name: "Smoothness",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.entry_list.smoothness_percent) } },
    Field { key: "entry_list_pixels_per_notch", group: "Entry List", name: "Speed",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| s.entry_list.pixels_per_notch } },
    Field { key: "text_input_smoothness_percent", group: "Text Input Field", name: "Smoothness",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.text_input.smoothness_percent) } },
    Field { key: "text_input_pixels_per_notch", group: "Text Input Field", name: "Speed",
        control: Control::Range { max: 300.0, step: 1.0, read: |s| f64::from(s.text_input.pixels_per_notch) } },
    Field { key: "text_input_cursor_margin_percent", group: "Text Input Field", name: "Cursor Margin",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.text_input.cursor_margin_percent) } },
    Field { key: "text_input_custom_cursor_update", group: "Text Input Field", name: "Custom Cursor Update",
        control: Control::Toggle(|s| s.text_input.custom_cursor_update) },
    Field { key: "touchpad_deceleration_percent", group: "Touchpad", name: "Inertia Deceleration",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.touchpad.deceleration_percent) } },
    Field { key: "touchpad_stop_threshold", group: "Touchpad", name: "Inertia Stop Threshold",
        control: Control::Range { max: 0.5, step: 0.001, read: |s| f64::from(s.touchpad.stop_threshold) } },
    Field { key: "touchpad_start_threshold", group: "Touchpad", name: "Inertia Start Threshold",
        control: Control::Range { max: 1.0, step: 0.001, read: |s| f64::from(s.touchpad.start_threshold) } },
    Field { key: "touchpad_wheel_threshold", group: "Touchpad", name: "Touchpad Threshold",
        control: Control::Range { max: 5.0, step: 0.01, read: |s| f64::from(s.touchpad.wheel_threshold) } },
    Field { key: "touchpad_time_threshold_seconds", group: "Touchpad", name: "Touchpad Time Threshold",
        control: Control::Range { max: 0.25, step: 0.001, read: |s| f64::from(s.touchpad.time_threshold_seconds) } },
    Field { key: "touchpad_expect_merged", group: "Touchpad", name: "Expect Merged Scroll Values",
        control: Control::Toggle(|s| s.touchpad.expect_merged) },
    Field { key: "universal_enabled", group: "Universal", name: "Enabled",
        control: Control::Toggle(|s| s.universal.enabled) },
    Field { key: "universal_graphics", group: "Universal", name: "Horizon Graphics",
        control: Control::Toggle(|s| s.universal.graphics) },
    Field { key: "universal_controller", group: "Universal", name: "Controller Menus",
        control: Control::Toggle(|s| s.universal.controller) },
    Field { key: "universal_shaders", group: "Universal", name: "Shader Settings",
        control: Control::Toggle(|s| s.universal.shaders) },
    Field { key: "universal_extras", group: "Universal", name: "Horizon Extras",
        control: Control::Toggle(|s| s.universal.extras) },
    Field { key: "universal_mods", group: "Universal", name: "Mod Interfaces",
        control: Control::Toggle(|s| s.universal.mods) },
    Field { key: "universal_controller_input", group: "Universal", name: "Controller Scrolling",
        control: Control::Toggle(|s| s.universal.controller_input) },
    Field { key: "universal_smoothness_percent", group: "Universal", name: "Smoothness",
        control: Control::Range { max: 100.0, step: 1.0, read: |s| f64::from(s.universal.smoothness_percent) } },
    Field { key: "universal_speed_percent", group: "Universal", name: "Animation Speed",
        control: Control::Range { max: 300.0, step: 1.0, read: |s| f64::from(s.universal.speed_percent) } },
    Field { key: "mask_debug", group: "Misc", name: "Enable mask debug",
        control: Control::Toggle(|s| s.mask_debug) },
];
