//! Stellarsky's one player-facing setting, declared through PlutoLib's
//! settings API: whether the dynamic sky — the bright twinkling stars and
//! the Sagittarius A* darkening this mod registers as a sky layer — is
//! drawn. The static texture sky is not part of the setting and always
//! stays.
//!
//! The layer is data the registry holds, so the setting cannot be read at
//! draw time the way a renderer reads one; it is applied by re-registering
//! the layer (re-registering replaces it). That happens three times over:
//! at registration, where the declared default answers; when the game
//! reports the player flipping the toggle, through the CHANGED event; and
//! as the player logs in, from the crate root's login hook — the bridge
//! seeds the settings mirror from the game's store at login, in dependency
//! order after PlutoLib's own hook, so the value the player left last
//! session is only readable from then on.

use crate::stars;
use pluto_lib::{Setting, Settings, SettingsEvents, SkyLayer, SkyRegistry, VanillaStars};
use std::sync::OnceLock;

static DYNAMIC_STARS: OnceLock<Setting<bool>> = OnceLock::new();

/// Declare the toggle (on until the player says otherwise) and the listener
/// that keeps the registered layer in step with it.
pub fn register() {
    let settings = Settings::new("stellarsky");
    let _ = DYNAMIC_STARS.set(settings.register_bool("dynamic_stars", true).done());
    SettingsEvents::CHANGED.register(|change| {
        if change.mod_id == "stellarsky" && change.key == "dynamic_stars" {
            let _ = apply();
        }
    });
}

/// The setting's current value: the game's, as the bridge mirrors it, or
/// the declared default before the bridge has reported one.
pub fn dynamic_stars() -> bool {
    DYNAMIC_STARS.get().map_or(true, |handle| Settings::new("stellarsky").get(handle))
}

/// The layer the world wears while the dynamic stars are off: no stars and
/// no darkening — and the vanilla stars still hidden, because the static
/// texture already paints the faint field they would double.
fn hidden_layer() -> SkyLayer {
    SkyLayer {
        meridian_ra_hours: stars::MERIDIAN_RA_HOURS,
        stars: Vec::new(),
        darkenings: Vec::new(),
        vanilla_stars: VanillaStars::Hide,
    }
}

/// (Re)register the Overworld's dynamic layer to match the setting's
/// current value.
pub fn apply() -> Result<(), String> {
    SkyRegistry::register(0, if dynamic_stars() { stars::layer() } else { hidden_layer() })
}
