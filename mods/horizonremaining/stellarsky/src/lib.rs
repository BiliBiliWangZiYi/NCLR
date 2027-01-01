//! Stellarsky for Horizon: a real night sky over the game. The bright end
//! cannot be a texture, because a texture cannot twinkle and cannot darken
//! what another layer drew, so this native half registers it as a dynamic
//! sky layer through PlutoLib's public sky surface: the 523 stars of
//! magnitude 4 and brighter, each with its spectral colour and its own
//! scintillation, the dark patch of Sagittarius A* over the galactic
//! centre, and no vanilla stars — this field replaces them. The faint end —
//! stars of magnitude 4 to 7 and the Milky Way — is a texture, and it
//! registers through the same surface as textured layers (static_sky), so
//! the whole sky is data this native half hands to PlutoLib and no resource
//! pack is needed for it. Nothing here injects, exactly as Tinkers'
//! Construct and Pipes hand PlutoLib their declarations.
//!
//! Entry point, and how it is shaped on the new mod API: the loader's
//! entry is the one marked `impl mod_api::Hooks` at the crate root — the
//! `#[mod_api::horizon_mod]` macro generates the `hooks()` factory, and a
//! hand-written factory must not be supplied (modding book, "Writing
//! hooks"). The `register()` list therefore runs inside the `register`
//! hook, the registration-phase moment PlutoLib's own new-API entry uses
//! the same way; mods run in dependency order, so PlutoLib's registration
//! precedes this one. The `register()` bodies are shared with the Sunrise
//! edition unchanged — only this entry block is converted, per the
//! single-source rule for the consumer trees (the Sunrise edition is the
//! authored source; this edition is produced from it by copy plus the
//! manifest, directory and entry conversions).
mod settings;
mod stars;
mod stars_table;
mod static_sky;

use mod_api::RegistrationContext;

/// Stellarsky's loader entry on the new mod API. The type carries no
/// state: the sky layers are registered through PlutoLib's public sky
/// registries from the `register` hook, and the mod subscribes to no
/// game hook of its own beyond the settings and login notices below.
#[derive(Default)]
pub struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn register(&self, registrar: &mut dyn mod_api::Registrar, cx: &RegistrationContext) {
        // The registrations go into PlutoLib's own registries, not the game's
        // registrar; PlutoLib consumes them from its side of the bridge. The
        // setting is the one exception: settings are owner-bound (the game
        // delivers them, and their change notices, to the mod that registered
        // them), so after declaring it into the pure registry this hook hands
        // it to the game under Stellarsky's own name through PlutoLib's
        // bridge entry.
        let _ = cx;
        settings::register();
        pluto_lib::register_declared(registrar, "stellarsky");
        // The registries validate each layer whole before taking it, and the
        // crate's tests pin that these exact layers pass; a refusal would leave
        // that half of the sky to whatever else draws it.
        let _ = crate::register();
        let _ = static_sky::register();
    }

    fn setting_changed(&self, host: &mut dyn mod_api::ClientHost, event: &mut mod_api::SettingChangedEvent<'_>) {
        // Delivered to Stellarsky because the setting is Stellarsky's;
        // PlutoLib's bridge keeps the shared mirror (and the CHANGED event,
        // which re-registers the layer) current from the notice.
        pluto_lib::setting_changed(host, event);
    }

    fn client_player_logging_in(&self, host: &mut dyn mod_api::ClientHost, event: &mut mod_api::ClientPlayerLoggingInEvent) {
        let _ = (host, event);
        // PlutoLib's own login hook seeds the settings mirror from the
        // game's store first (mods run in dependency order), so the value
        // the player left last session is readable only from here on; the
        // registration-time layer wore the declared default until now.
        let _ = settings::apply();
    }
}

/// Register the Overworld's dynamic sky layer (world 0, the world PlutoLib's
/// sky transport serves), as the dynamic-stars setting currently reads.
/// Re-registering replaces the layer.
pub fn register() -> Result<(), String> {
    settings::apply()
}
