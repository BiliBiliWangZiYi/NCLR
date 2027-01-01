//! Exact 1:1 translation of Auth Me (upstream Java, MIT),
//! master @78db0f5 (2026-09-19, v9.3.0+26.3). The Minecraft/Fabric APIs and
//! Mojang authlib types that do not exist on Horizon are host seams with the
//! same shapes and semantics.
//!
//! The mod API wires what the pinned SDK (api 0.2, f00125f61f) reaches:
//! - the original's config fields the Settings page can hold as settings
//!   (the auth button position and draggable flag, the Microsoft OAuth
//!   callback port), same defaults as the annotated statics;
//! - `client_setup` runs the fabric entrypoint 1:1 with
//!   AuthMeFabric.onInitialize (the old `config/authme.json5` migration,
//!   then `AuthMe#init()`), then syncs the settings into the live config
//!   cells the screens and mixins read.
//!
//! Gaps, tracked: the five auth screens and the draggable auth button on
//! the multiplayer screen are host seams waiting on a screen-widget hook in
//! the mod API (the original's JoinMultiplayerScreen mixin and the
//! resourcefulconfig config screen); the port carries them 1:1 in
//! `screens`/`widget`/`mixins`, and the Microsoft token chain's HTTP is a
//! host seam until the carrier exposes an outbound HTTP hook.

use mod_api::{ClientSetupEvent, ClientHost, RegistrationContext, Registrar, SettingSpec};

pub mod auth_me;
pub mod config;
pub mod md5;
pub mod microsoft_utils;
pub mod session_utils;
pub mod gui;
pub mod screens;
pub mod widget;
pub mod mixins;
pub mod fabric_entry;
#[cfg(test)]
pub mod tests;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    /// The original's config fields as settings, same defaults as the
    /// annotated statics (resourcefulconfig's schema on upstream).
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let cfg = auth_me::config();
        let _ = registrar.register_setting(SettingSpec::toggle(
            "auth_button_draggable",
            "setting.authme.auth_button_draggable",
            cfg.auth_button.draggable,
        ));
        let _ = registrar.register_setting(SettingSpec::range(
            "auth_button_x",
            "setting.authme.auth_button_x",
            0.0,
            512.0,
            1.0,
            cfg.auth_button.x as f64,
        ));
        let _ = registrar.register_setting(SettingSpec::range(
            "auth_button_y",
            "setting.authme.auth_button_y",
            0.0,
            512.0,
            1.0,
            cfg.auth_button.y as f64,
        ));
        let _ = registrar.register_setting(SettingSpec::range(
            "microsoft_port",
            "setting.authme.microsoft_port",
            1.0,
            65535.0,
            1.0,
            cfg.login_methods.microsoft.port as f64,
        ));
    }

    /// 1:1 of AuthMeFabric.onInitialize: migrate the old config file, then
    /// cascade into AuthMe#init(). After init, the settings the carrier
    /// holds are synced into the live config cells the mixins and screens
    /// read (upstream's mutable statics).
    fn client_setup(&self, host: &mut dyn ClientHost, _event: &mut ClientSetupEvent) {
        fabric_entry::on_initialize(&config::fabric_loader_get_config_dir());
        // The pinned SDK marks setting_bool/setting_f64 WorldOnly and client_setup
        // runs in the Setup phase, where only the bare `setting` operation is
        // allowed, so the four settings are read through `Host::setting` (a
        // toggle's stored value is its bool's string form, a range's its f64's)
        // and default when unreadable.
        let draggable = host
            .setting("authme", "auth_button_draggable")
            .and_then(|v| v.parse::<bool>().ok())
            .unwrap_or(true);
        let x = host
            .setting("authme", "auth_button_x")
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(6.0) as i32;
        let y = host
            .setting("authme", "auth_button_y")
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(6.0) as i32;
        let port = host
            .setting("authme", "microsoft_port")
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(25585.0) as u16;
        config::set_auth_button_draggable(draggable);
        config::set_auth_button_position(x, y);
        config::set_microsoft_port(port);
    }
}
