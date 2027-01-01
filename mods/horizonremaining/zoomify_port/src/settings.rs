//! `config/ZoomifySettings.kt`, `Presets.kt`, `SpyglassBehaviour.kt` and `ZoomKeyBehaviour.kt`
//! (Zoomify 2.17.2 by isXander, LGPL-3.0-or-later): `config/zoomify.json`.

use std::sync::Mutex;

use mod_api::serde_json::{self, Value};

use crate::zoom::Transition;

const PATH: &str = "config/zoomify.json";

macro_rules! named_enum {
    ($name:ident { $($variant:ident => $text:literal),+ }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($variant),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            /// `getSerializedName`, also the end of the lang key.
            pub fn name(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }
        }
    };
}

named_enum!(KeyBehaviour { Hold => "hold", Toggle => "toggle" });
named_enum!(SpyglassBehaviour {
    Combine => "combine",
    Override => "override",
    OnlyZoomWhileHolding => "only_zoom_while_holding",
    OnlyZoomWhileCarrying => "only_zoom_while_carrying"
});
named_enum!(OverlayVisibility { Never => "never", Holding => "holding", Carrying => "carrying", Always => "always" });
named_enum!(SoundBehaviour { Never => "never", Always => "always", OnlySpyglass => "only_spyglass", WithOverlay => "with_overlay" });

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub initial_zoom: i32,
    pub zoom_in_time: f64,
    pub zoom_out_time: f64,
    pub zoom_in_transition: Transition,
    pub zoom_out_transition: Transition,
    pub affect_hand_fov: bool,
    pub retain_zoom_steps: bool,
    pub scroll_zoom: bool,
    pub scroll_step_count: i32,
    pub zoom_per_step: i32,
    pub scroll_zoom_smoothness: i32,
    pub zoom_key_behaviour: KeyBehaviour,
    /// `_keybindScrolling`. The value the keys follow (`keybindScrolling`) is never read from the file in the
    /// Java mod, so it is always false there and the scroll keys are never registered.
    pub keybind_scrolling: bool,
    pub relative_sensitivity: i32,
    pub relative_view_bobbing: bool,
    pub cinematic_camera: i32,
    pub spyglass_behaviour: SpyglassBehaviour,
    pub spyglass_overlay_visibility: OverlayVisibility,
    pub spyglass_sound_behaviour: SoundBehaviour,
    pub secondary_zoom_amount: i32,
    pub secondary_zoom_in_time: f64,
    pub secondary_zoom_out_time: f64,
    pub secondary_hide_hud_on_zoom: bool,
    /// `_firstLaunch`.
    pub first_launch: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            initial_zoom: 4,
            zoom_in_time: 1.0,
            zoom_out_time: 0.5,
            zoom_in_transition: Transition::EaseOutExp,
            zoom_out_transition: Transition::EaseOutExp,
            affect_hand_fov: true,
            retain_zoom_steps: false,
            scroll_zoom: true,
            scroll_step_count: 10,
            zoom_per_step: 150,
            scroll_zoom_smoothness: 70,
            zoom_key_behaviour: KeyBehaviour::Hold,
            keybind_scrolling: false,
            relative_sensitivity: 100,
            relative_view_bobbing: true,
            cinematic_camera: 0,
            spyglass_behaviour: SpyglassBehaviour::Combine,
            spyglass_overlay_visibility: OverlayVisibility::Holding,
            spyglass_sound_behaviour: SoundBehaviour::WithOverlay,
            secondary_zoom_amount: 4,
            secondary_zoom_in_time: 10.0,
            secondary_zoom_out_time: 1.0,
            secondary_hide_hud_on_zoom: true,
            first_launch: true,
        }
    }
}

/// `Presets`: the lang key after `zoomify.gui.preset.`, and the button's id.
pub const PRESETS: [(&str, &str); 3] = [("default", "default"), ("optifine", "optifine"), ("ok_zoomer", "okzoomer")];

impl Settings {
    pub fn apply_preset(&mut self, preset: &str) {
        // `Default` sets every entry to its default, `_firstLaunch` included.
        *self = Settings::default();
        match preset {
            "optifine" => {
                self.zoom_in_transition = Transition::Instant;
                self.zoom_out_transition = Transition::Instant;
                self.scroll_zoom = false;
                self.relative_sensitivity = 0;
                self.relative_view_bobbing = false;
                self.cinematic_camera = 100;
            }
            "ok_zoomer" => {
                self.zoom_in_time = 0.25;
                self.zoom_out_time = 0.25;
                self.relative_sensitivity = 50;
                self.relative_view_bobbing = false;
                self.scroll_zoom_smoothness = 25;
            }
            _ => {}
        }
    }

    /// The file as the codec config writes it: the entries in their declared order.
    pub fn to_json(&self) -> String {
        let q = |s: &str| format!("\"{s}\"");
        let d = |v: f64| format!("{v:?}");
        let entries: [(&str, String); 24] = [
            ("initialZoom", self.initial_zoom.to_string()),
            ("zoomInTime", d(self.zoom_in_time)),
            ("zoomOutTime", d(self.zoom_out_time)),
            ("zoomInTransition", q(self.zoom_in_transition.name())),
            ("zoomOutTransition", q(self.zoom_out_transition.name())),
            ("affectHandFov", self.affect_hand_fov.to_string()),
            ("retainZoomSteps", self.retain_zoom_steps.to_string()),
            ("scrollZoom", self.scroll_zoom.to_string()),
            ("scrollStepCount", self.scroll_step_count.to_string()),
            ("zoomPerStep", self.zoom_per_step.to_string()),
            ("scrollZoomSmoothness", self.scroll_zoom_smoothness.to_string()),
            ("zoomKeyBehaviour", q(self.zoom_key_behaviour.name())),
            ("_keybindScrolling", self.keybind_scrolling.to_string()),
            ("relativeSensitivity", self.relative_sensitivity.to_string()),
            ("relativeViewBobbing", self.relative_view_bobbing.to_string()),
            ("cinematicCamera", self.cinematic_camera.to_string()),
            ("spyglassBehaviour", q(self.spyglass_behaviour.name())),
            ("spyglassOverlayVisibility", q(self.spyglass_overlay_visibility.name())),
            ("spyglassSoundBehaviour", q(self.spyglass_sound_behaviour.name())),
            ("secondaryZoomAmount", self.secondary_zoom_amount.to_string()),
            ("secondaryZoomInTime", d(self.secondary_zoom_in_time)),
            ("secondaryZoomOutTime", d(self.secondary_zoom_out_time)),
            ("secondaryHideHUDOnZoom", self.secondary_hide_hud_on_zoom.to_string()),
            ("_firstLaunch", self.first_launch.to_string()),
        ];
        let body: Vec<String> = entries.iter().map(|(k, v)| format!("  \"{k}\": {v}")).collect();
        format!("{{\n{}\n}}", body.join(",\n"))
    }

    /// Each entry the file holds and that decodes replaces the default.
    pub fn read_json(&mut self, text: &str) -> bool {
        let Ok(Value::Object(m)) = serde_json::from_str::<Value>(text) else { return false };
        let int = |k: &str, out: &mut i32| {
            if let Some(v) = m.get(k).and_then(Value::as_f64) {
                *out = v as i32;
            }
        };
        let double = |k: &str, out: &mut f64| {
            if let Some(v) = m.get(k).and_then(Value::as_f64) {
                *out = v;
            }
        };
        let flag = |k: &str, out: &mut bool| {
            if let Some(v) = m.get(k).and_then(Value::as_bool) {
                *out = v;
            }
        };
        let text_of = |k: &str| m.get(k).and_then(Value::as_str).map(str::to_owned);
        let transition = |k: &str, out: &mut Transition| {
            if let Some(v) = text_of(k).and_then(|n| Transition::ALL.into_iter().find(|t| t.name() == n)) {
                *out = v;
            }
        };
        int("initialZoom", &mut self.initial_zoom);
        double("zoomInTime", &mut self.zoom_in_time);
        double("zoomOutTime", &mut self.zoom_out_time);
        transition("zoomInTransition", &mut self.zoom_in_transition);
        transition("zoomOutTransition", &mut self.zoom_out_transition);
        flag("affectHandFov", &mut self.affect_hand_fov);
        flag("retainZoomSteps", &mut self.retain_zoom_steps);
        flag("scrollZoom", &mut self.scroll_zoom);
        int("scrollStepCount", &mut self.scroll_step_count);
        int("zoomPerStep", &mut self.zoom_per_step);
        int("scrollZoomSmoothness", &mut self.scroll_zoom_smoothness);
        if let Some(v) = text_of("zoomKeyBehaviour").and_then(|n| KeyBehaviour::ALL.iter().copied().find(|x| x.name() == n)) {
            self.zoom_key_behaviour = v;
        }
        flag("_keybindScrolling", &mut self.keybind_scrolling);
        int("relativeSensitivity", &mut self.relative_sensitivity);
        flag("relativeViewBobbing", &mut self.relative_view_bobbing);
        int("cinematicCamera", &mut self.cinematic_camera);
        if let Some(v) = text_of("spyglassBehaviour").and_then(|n| SpyglassBehaviour::ALL.iter().copied().find(|x| x.name() == n)) {
            self.spyglass_behaviour = v;
        }
        if let Some(v) = text_of("spyglassOverlayVisibility").and_then(|n| OverlayVisibility::ALL.iter().copied().find(|x| x.name() == n)) {
            self.spyglass_overlay_visibility = v;
        }
        if let Some(v) = text_of("spyglassSoundBehaviour").and_then(|n| SoundBehaviour::ALL.iter().copied().find(|x| x.name() == n)) {
            self.spyglass_sound_behaviour = v;
        }
        int("secondaryZoomAmount", &mut self.secondary_zoom_amount);
        double("secondaryZoomInTime", &mut self.secondary_zoom_in_time);
        double("secondaryZoomOutTime", &mut self.secondary_zoom_out_time);
        flag("secondaryHideHUDOnZoom", &mut self.secondary_hide_hud_on_zoom);
        flag("_firstLaunch", &mut self.first_launch);
        true
    }
}

static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);

pub fn get() -> Settings {
    *SETTINGS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Settings::default)
}

pub fn update(f: impl FnOnce(&mut Settings)) {
    f(SETTINGS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Settings::default));
}

/// `saveToFile`.
pub fn save() {
    let _ = std::fs::create_dir_all("config");
    if let Err(e) = std::fs::write(PATH, get().to_json()) {
        eprintln!("[zoomify] could not save {PATH}: {e}");
    }
}

/// The companion object's `init`.
pub fn load() {
    let mut s = Settings::default();
    let read = std::fs::read_to_string(PATH).ok().is_some_and(|t| s.read_json(&t));
    let first = s.first_launch;
    // `_keybindScrolling.value = keybindScrolling` at the end of `init`.
    let file_keybind = s.keybind_scrolling;
    s.first_launch = false;
    update(|x| *x = s);
    if !read || first {
        let mut on_disk = s;
        on_disk.keybind_scrolling = file_keybind;
        update(|x| *x = on_disk);
        save();
    }
    update(|x| x.keybind_scrolling = false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_in_declared_order() {
        let mut s = Settings { first_launch: false, secondary_zoom_in_time: 10.0, ..Settings::default() };
        s.zoom_key_behaviour = KeyBehaviour::Toggle;
        let text = s.to_json();
        assert!(text.starts_with("{\n  \"initialZoom\": 4,\n  \"zoomInTime\": 1.0,"));
        assert!(text.ends_with("\"_firstLaunch\": false\n}"));
        let mut back = Settings::default();
        assert!(back.read_json(&text));
        assert_eq!(back, s);
    }

    #[test]
    fn presets() {
        let mut s = Settings { initial_zoom: 9, ..Settings::default() };
        s.apply_preset("optifine");
        assert_eq!((s.initial_zoom, s.cinematic_camera, s.scroll_zoom), (4, 100, false));
        s.apply_preset("ok_zoomer");
        assert_eq!((s.zoom_in_time, s.scroll_zoom_smoothness, s.scroll_zoom), (0.25, 25, true));
    }
}
