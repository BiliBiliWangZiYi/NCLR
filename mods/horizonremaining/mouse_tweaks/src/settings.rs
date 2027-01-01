//! Settings and keybind registration for the `mouse_tweaks` client mod.

use mod_api::{ClientHost, KeyConflictContext, KeyRegistration, Registrar, SettingSpec};

pub const MOD_ID: &str = "mouse_tweaks";
pub const KEY_MOUSE_TWEAKS: &str = "mouse_tweaks";
pub const KEY_MOUSE_TWEAKS_WHEEL: &str = "mouse_tweaks_wheel";
pub const KEY_SORT: &str = "sort";
pub const KEYBIND_SORT: &str = "sort";

/// Effective runtime preferences for `mouse_tweaks`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub mouse_tweaks: bool,
    pub mouse_tweaks_wheel: bool,
    pub sort: bool,
}

/// Everything starts off: these change what mouse clicks do in inventories, which some servers may
/// not allow, so the player turns them on (Mods → Mouse Tweaks).
impl Default for Preferences {
    fn default() -> Self {
        Self {
            mouse_tweaks: false,
            mouse_tweaks_wheel: false,
            sort: false,
        }
    }
}

/// Register the mod's settings and keybind during `register`.
pub fn register(reg: &mut dyn Registrar) {
    let mut mt = SettingSpec::toggle(KEY_MOUSE_TWEAKS, "mouse_tweaks.mouse_tweaks", false);
    mt.tooltip = Some("mouse_tweaks.mouse_tweaks.tooltip".into());
    let _ = reg.register_setting(mt);

    let mut wheel = SettingSpec::toggle(
        KEY_MOUSE_TWEAKS_WHEEL,
        "mouse_tweaks.mouse_tweaks_wheel",
        false,
    );
    wheel.tooltip = Some("mouse_tweaks.mouse_tweaks_wheel.tooltip".into());
    let _ = reg.register_setting(wheel);

    let mut sort = SettingSpec::toggle(KEY_SORT, "mouse_tweaks.sort", false);
    sort.tooltip = Some("mouse_tweaks.sort.tooltip".into());
    let _ = reg.register_setting(sort);

    let mut sort_key =
        KeyRegistration::new(KEYBIND_SORT, "key.keyboard.unknown").context(KeyConflictContext::Gui);
    sort_key.label = "mouse_tweaks.sort_key".into();
    sort_key.category = "mouse_tweaks.header".into();
    reg.register_key_mapping(sort_key);
}

/// Read the active preferences from the host's mod settings (falling back to defaults when unset).
pub fn read_preferences(host: &dyn ClientHost) -> Preferences {
    let read_bool = |key: &str, default: bool| -> bool {
        match host.setting(MOD_ID, key).as_deref() {
            Some("true") => true,
            Some("false") => false,
            _ => default,
        }
    };
    Preferences {
        mouse_tweaks: read_bool(KEY_MOUSE_TWEAKS, false),
        mouse_tweaks_wheel: read_bool(KEY_MOUSE_TWEAKS_WHEEL, false),
        sort: read_bool(KEY_SORT, false),
    }
}
