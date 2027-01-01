//! `event/InputHandler.java` and the hotkey callbacks of `config/Callbacks.java`.
use mod_api::ClientHost;

use crate::flags::{self, message};
use crate::malilib::options::{Keys, Kind, Opt};
use crate::options::*;
use crate::{State, malilib};

#[derive(Default)]
pub struct Input {
    pub keys: Keys,
    /// Whether a screen was open at the last tick.
    pub screen_before: bool,
    /// `KeyCallbackAdjustable.valueChanged`: a scroll changed a value while the key was held.
    value_changed: bool,
}

pub const ON: &str = "\u{a7}aON\u{a7}r";
pub const OFF: &str = "\u{a7}cOFF\u{a7}r";

pub fn green(v: impl std::fmt::Display) -> String {
    format!("\u{a7}a{v}\u{a7}r")
}

pub fn status(on: bool) -> &'static str {
    if on { ON } else { OFF }
}

static PRESSED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Whether `name` (a Horizon input name) completes one of the hotkeys: Horizon's emote wheel
/// asks no `key_mapping_pre`.
pub fn takes_key(name: &str) -> bool {
    let pressed = PRESSED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let toggles = canceling_options();
    flags::with(|c| malilib::options::takes(toggles, c, &pressed, &crate::malilib::hotkeys::key_name(name)))
}

/// Every option with a keybind (`addKeysToMap`).
fn hotkey_options() -> impl Iterator<Item = &'static Opt> {
    TWEAKS.iter().chain(&HOTKEYS).chain(&GENERIC).chain(&DISABLE).filter(|o| o.has_hotkey())
}

/// Hotkeys the Java gives no callback: only read while held (`isKeybindHeld`), so
/// `KeybindMulti.triggerKeyAction` never cancels their key. Left Shift and Left Control are two of
/// them, which are also sneak and sprint.
const NO_CALLBACK: [&str; 11] = [
    "accurateBlockPlacementInto",
    "accurateBlockPlacementReverse",
    "areaSelectionOffset",
    "elytraCamera",
    "flexibleBlockPlacementAdjacent",
    "flexibleBlockPlacementOffset",
    "flexibleBlockPlacementRotation",
    "hotbarSwapBase",
    "inventoryPreview",
    "placementYMirror",
    "playerInventoryPeek",
];

/// The keybinds whose key a press can cancel.
fn canceling_options() -> impl Iterator<Item = &'static Opt> {
    hotkey_options().filter(|o| !NO_CALLBACK.contains(&o.name))
}

impl Input {
    pub fn cancels(&self, label: &str) -> bool {
        flags::with(|c| malilib::options::cancels(canceling_options(), c, &self.keys.pressed, label, false))
    }

    /// `Hotkeys.X.getKeybind().isKeybindHeld()`.
    pub fn held(&self, name: &str) -> bool {
        let o = flags::opt(name);
        flags::with(|c| {
            let keys = o.keys(c);
            !keys.is_empty() && self.keys.held(keys)
        })
    }
}

impl State {
    /// A key or mouse button going down or up.
    pub(crate) fn input(&mut self, host: &dyn ClientHost, name: String, down: bool) {
        // As the screen was before this key: the game has already acted on it, and MaLiLib looks
        // at the screen before the game does.
        let screen_open = self.keys.screen_before || self.screen.is_some();
        let fired = flags::with(|c| self.keys.keys.input(c, hotkey_options(), name, down, screen_open));
        *PRESSED.lock().unwrap_or_else(|e| e.into_inner()) = self.keys.keys.pressed.clone();
        for o in fired {
            self.fire(host, o, down);
        }
    }

    /// The hotkey's callback.
    fn fire(&mut self, host: &dyn ClientHost, o: &'static Opt, down: bool) {
        if let Kind::Hotkey { .. } = o.kind {
            self.hotkey(host, o.name, down);
            return;
        }
        if let Some(i) = TWEAKS.iter().position(|t| std::ptr::eq(t, o)) {
            self.toggle_tweak(i, down);
            return;
        }
        // `KeyCallbackToggleBooleanConfigWithMessage`.
        let on = flags::with(|c| {
            let on = !o.bool(c);
            o.set_bool(c, on);
            c.save_if_dirty();
            on
        });
        flags::refresh();
        message(format!("Toggled {} {}", o.pretty, status(on)));
    }

    fn toggle_tweak(&mut self, i: usize, down: bool) {
        let o = &TWEAKS[i];
        // `KeyCallbackAdjustable`: the press starts "adjust mode", the release toggles.
        let both = flags::with(|c| o.settings(c).activate_on == 2);
        if both && down {
            return;
        }
        if std::mem::take(&mut self.keys.value_changed) && both {
            return;
        }
        let on = !flags::tweak(i);
        flags::set_tweak(i, on);
        let state = status(on);
        let plain = || format!("Toggled {} {state}", o.pretty);
        message(match i {
            tw::FAST_BLOCK_PLACEMENT if on => {
                let mode = flags::string("placementRestrictionMode").to_uppercase();
                format!("Toggled Fast Placement mode {state}, mode: {}", green(mode))
            }
            tw::AFTER_CLICKER if on => format!("Toggled After Clicker tweak {state}, clicks: {}", green(flags::int("afterClickerClickCount"))),
            tw::FLY_SPEED if on => format!(
                "Toggled Fly Speed tweak {state}, preset: {}, speed: {}",
                green(flags::int("flySpeedPreset") + 1),
                green(format!("{:.3}", flags::double(active_fly_speed())))
            ),
            tw::PLACEMENT_LIMIT if on => format!("Toggled Placement Limit tweak {state}, limit: {}", green(flags::int("placementLimit"))),
            tw::HOTBAR_SLOT_CYCLE if on => format!("Toggled Hotbar Slot Cycle tweak {state}, max slot: {}", green(flags::int("hotbarSlotCycleMax"))),
            tw::HOTBAR_SLOT_RANDOMIZER if on => {
                format!("Toggled Hotbar Slot Randomizer tweak {state}, max slot: {}", green(flags::int("hotbarSlotRandomizerMax")))
            }
            tw::PLACEMENT_GRID if on => format!("Toggled Placement Grid tweak {state}, grid interval: {}", green(flags::int("placementGridSize"))),
            tw::BREAKING_GRID if on => format!("Toggled Breaking Grid tweak {state}, grid interval: {}", green(flags::int("breakingGridSize"))),
            tw::SNAP_AIM if on => {
                let yaw = green(java_double(flags::double("snapAimYawStep")));
                let pitch = green(java_double(flags::double("snapAimPitchStep")));
                match &*flags::string("snapAimMode") {
                    "yaw" => format!("Toggled Yaw Snap Aim {state}, with yaw step size {yaw} degrees"),
                    "pitch" => format!("Toggled Pitch Snap Aim {state}, with pitch step size {pitch} degrees"),
                    _ => format!("Toggled Yaw & Pitch Snap Aim {state}, with yaw step {yaw}, pitch step {pitch}"),
                }
            }
            tw::ZOOM if on => format!("Toggled Camera Zoom {state}, FOV: {}", green(format!("{:.1}", flags::double("zoomFov")))),
            _ => plain(),
        });
    }

    /// `KeyCallbackHotkeysGeneric`.
    fn hotkey(&mut self, _host: &dyn ClientHost, name: &str, down: bool) {
        if !down && name != "zoomActivate" && name != "swapSpyglassAndActivate" {
            return;
        }
        match name {
            "openConfigGui" => self.want_open = self.screen.is_none(),
            "openCameraPresetEditorGui" => self.want_presets = self.screen.is_none() && self.presets.is_none(),
            "swapElytraChestplate" | "toolPick" | "freeCameraPresetAdd" | "freeCameraPresetCycle"
            | "freeCameraPresetDelete" | "freeCameraPresetDeleteAll" | "areaSelectionAddToList"
            | "areaSelectionRemoveFromList" | "inventoryPreviewToggleScreen" => self.actions.push(name.to_string()),
            "swapSpyglassAndActivate" if flags::tweak(tw::SPYGLASS_USES_TWEAK_ZOOM) => {
                self.actions.push(if down { "spyglassSwap" } else { "spyglassReturn" }.to_string());
            }
            "skipWorldRendering" => {
                let on = !crate::SKIP_WORLD.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
                message(format!("Toggled Skip World Rendering {}", status(on)));
            }
            "writeMapsAsImages" => crate::maps::ask_export(),
            "copySignText" => crate::flags::request("copySignText"),
            "toggleGrabCursor" => crate::flags::request("toggleGrabCursor"),
            "sitDownNearbyPets" => crate::flags::request("sitDownNearbyPets"),
            "standUpNearbyPets" => crate::flags::request("standUpNearbyPets"),
            "hotbarScroll" if flags::tweak(tw::HOTBAR_SCROLL) => self.actions.push(name.to_string()),
            "hotbarSwap1" | "hotbarSwap2" | "hotbarSwap3" if flags::tweak(tw::HOTBAR_SWAP) => {
                self.actions.push(name.to_string());
            }
            "flyPreset1" => set_fly_preset(0),
            "flyPreset2" => set_fly_preset(1),
            "flyPreset3" => set_fly_preset(2),
            "flyPreset4" => set_fly_preset(3),
            "flyIncrement1" => add_fly_speed(flags::double("flySpeedIncrement1")),
            "flyIncrement2" => add_fly_speed(flags::double("flySpeedIncrement2")),
            "toggleAccuratePlacementProtocol" => {
                let on = !flags::bool("accuratePlacementProtocol");
                flags::set("accuratePlacementProtocol", if on { "true" } else { "false" });
                message(format!("Toggled {} {}", flags::opt("accuratePlacementProtocol").pretty, status(on)));
            }
            _ => {
                if let Some(mode) = name.strip_prefix("breakingRestrictionMode") {
                    flags::set("breakingRestrictionMode", &mode.to_lowercase());
                    message(format!("Set Breaking Restriction mode to {}", green(mode.to_uppercase())));
                } else if let Some(mode) = name.strip_prefix("placementRestrictionMode") {
                    flags::set("placementRestrictionMode", &mode.to_lowercase());
                    message(format!("Set Placement Restriction mode to {}", green(mode.to_uppercase())));
                }
            }
        }
    }

    /// `InputHandler.onMouseScroll`: a value adjusted while its key is held. True when used.
    pub(crate) fn scroll(&mut self, amount: f64, ctrl: bool, scoping: bool) -> bool {
        if amount == 0.0 {
            return false;
        }
        let held = |i: usize, s: &State| s.keys.held(TWEAKS[i].name);
        let step = if amount > 0.0 { 1 } else { -1 };
        let int = |name: &str, text: &str| {
            flags::set(name, &(flags::int(name) + step).to_string());
            message(format!("{text} {}", green(flags::int(name))));
        };
        if flags::tweak(tw::HOTBAR_SCROLL) && self.keys.held("hotbarScroll") {
            let row = flags::int("hotbarScrollCurrentRow") + if amount < 0.0 { 1 } else { -1 };
            let row = if row < 0 { 2 } else if row > 2 { 0 } else { row };
            flags::set("hotbarScrollCurrentRow", &row.to_string());
            return true;
        }
        if held(tw::FLY_SPEED, self) {
            add_fly_speed(if amount > 0.0 { 0.005 } else { -0.005 });
        } else if held(tw::AFTER_CLICKER, self) {
            int("afterClickerClickCount", "Set After Clicker count to");
        } else if held(tw::PLACEMENT_LIMIT, self) {
            int("placementLimit", "Set Placement Limit to");
        } else if held(tw::HOTBAR_SLOT_CYCLE, self) {
            int("hotbarSlotCycleMax", "Set Hotbar Slot Cycle max slot to");
        } else if held(tw::HOTBAR_SLOT_RANDOMIZER, self) {
            int("hotbarSlotRandomizerMax", "Set Hotbar Slot Randomizer max slot to");
        } else if held(tw::BREAKING_GRID, self) {
            int("breakingGridSize", "Set Breaking Grid size to");
        } else if held(tw::PLACEMENT_GRID, self) {
            int("placementGridSize", "Set Placement Grid size to");
        } else if held(tw::SNAP_AIM, self) {
            let pitch = &*flags::string("snapAimMode") == "pitch";
            let name = if pitch { "snapAimPitchStep" } else { "snapAimYawStep" };
            flags::set(name, &java_double(flags::double(name) * if amount > 0.0 { 2.0 } else { 0.5 }));
            let which = if pitch { "pitch" } else { "yaw" };
            message(format!("Set Snap Aim {which} step to {}", green(java_double(flags::double(name)))));
        } else if held(tw::ZOOM, self) || (flags::tweak(tw::ZOOM) && self.keys.held("zoomActivate")) {
            let diff = flags::double(if ctrl { "zoomFovDifferenceCtrl" } else { "zoomFovDifference" });
            let fov = flags::double("zoomFov") + if amount < 0.0 { diff } else { -diff };
            let fov = fov.clamp(flags::double("zoomMinimumFov"), flags::double("zoomMaximumFov").max(flags::double("zoomMinimumFov")));
            flags::set("zoomFov", &fov.to_string());
            message(format!("Set Camera Zoom FOV to {}", green(format!("{:.1}", flags::double("zoomFov")))));
            // Only the toggle key's own release is then not a toggle.
            if !held(tw::ZOOM, self) {
                return true;
            }
        } else if flags::tweak(tw::SPYGLASS_USES_TWEAK_ZOOM) && !held(tw::ZOOM, self) && scoping {
            // Through a spyglass the FOV has no limits, and no key's release is skipped.
            let diff = flags::double(if ctrl { "zoomFovDifferenceCtrl" } else { "zoomFovDifference" });
            flags::set("zoomFov", &(flags::double("zoomFov") + if amount < 0.0 { diff } else { -diff }).to_string());
            message(format!("Set Camera Zoom FOV to {}", green(format!("{:.1}", flags::double("zoomFov")))));
            return true;
        } else {
            return false;
        }
        self.keys.value_changed = true;
        true
    }
}

/// `Configs.getActiveFlySpeedConfig`.
pub fn active_fly_speed() -> &'static str {
    ["flySpeedPreset1", "flySpeedPreset2", "flySpeedPreset3", "flySpeedPreset4"][flags::int("flySpeedPreset").clamp(0, 3) as usize]
}

fn set_fly_preset(preset: i64) {
    flags::set("flySpeedPreset", &preset.to_string());
    message(format!(
        "Switched to fly speed preset {} (speed: {})",
        green(preset + 1),
        green(format!("{:.3}", flags::double(active_fly_speed())))
    ));
}

fn add_fly_speed(by: f64) {
    let name = active_fly_speed();
    flags::set(name, &(flags::double(name) + by).to_string());
    message(format!(
        "Set fly speed of preset {} to {}",
        green(flags::int("flySpeedPreset") + 1),
        green(format!("{:.3}", flags::double(name)))
    ));
}

/// `String.valueOf(double)`.
pub fn java_double(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e7 { format!("{v:.1}") } else { v.to_string() }
}
