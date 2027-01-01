//! `com.redlimerl.detailab.compat.ModCompatibility`: Overflowing Bars detection. Overflowing Bars
//! is a Java mod; a Horizon game never loads it, so these read false, as the Java mod does
//! without it. (Reading its config by reflection has no counterpart and is not needed.)

use std::sync::Mutex;

use mod_api::ClientHost;

use crate::loaders::platform;

static OVERFLOWING_BARS_LOADED: Mutex<Option<bool>> = Mutex::new(None);
static OVERFLOWING_BARS_ARMOR_LAYER_ENABLED: Mutex<Option<bool>> = Mutex::new(None);

pub fn is_overflowing_bars_loaded(host: &dyn ClientHost) -> bool {
    let mut loaded = OVERFLOWING_BARS_LOADED.lock().unwrap();
    *loaded.get_or_insert_with(|| platform::is_mod_loaded(host, "overflowingbars"))
}

pub fn is_overflowing_bars_armor_layer_active(host: &dyn ClientHost) -> bool {
    if !is_overflowing_bars_loaded(host) {
        return false;
    }
    let mut enabled = OVERFLOWING_BARS_ARMOR_LAYER_ENABLED.lock().unwrap();
    if let Some(enabled) = *enabled {
        return enabled;
    }
    eprintln!("[DetailArmorBar] Could not read OverflowingBars armor layer config, assuming disabled");
    *enabled = Some(false);
    false
}

pub fn reset_cache() {
    *OVERFLOWING_BARS_ARMOR_LAYER_ENABLED.lock().unwrap() = None;
}
