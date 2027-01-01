//! Exact 1:1 Rust translation of First-person Model
//! (tr7zw/FirstPersonModel, MIT).
//!
//! Upstream package dev.tr7zw.firstperson, @6b5859f (Merge pull request #667,
//! fix/fishing-redirect-mixinextras). Translation by sparticle. Carries the
//! upstream MIT license and credit.
//!
//! Module map (upstream -> here):
//!   versionless/FirstPersonBase.java      -> first_person_base
//!   versionless/Constants.java            -> constants
//!   versionless/config/*                  -> config
//!   versionless/mixinbase/ModelPartBase   -> mixinbase
//!   InventoryUtil.java                    -> inventory_util
//!   KeybindHolder.java                    -> keybind_holder
//!   LogicHandler.java                     -> logic_handler
//!   FirstPersonModelCore.java             -> first_person_model_core
//!   FirstPersonBootstrap.java, FirstPersonModelMod.java -> bootstrap
//!   access/*                              -> access
//!   api/*                                 -> api
//!   modsupport/*                          -> modsupport
//!   mixins/*                              -> mixins (engine-side handlers)
//! Host seams for Minecraft / platform types live in seams. Upstream is a
//! multiloader preprocessor source (//? if fabric / forge / >= 1.21.x); this
//! port carries the fabric, >= 1.21.5 variant paths, which is the branch
//! Horizon's 26.3 tree corresponds to.
//!
//! The mod API wires the original's config as settings so Horizon's
//! Options > Mods page holds it, same defaults, and drives the core from
//! the client hooks: the tick start runs the core's late init and the
//! toggle keybind, and the own player's render bookkeeping (the
//! rendering-player flag the WorldRendererMixin carries, with its camera
//! change follow-up) runs from the player render hooks. The first-person
//! body render itself waits on the mod API: render_player_pre does not
//! fire for this window's own player in plain first person, and no
//! surface carries the camera-attached model draw the injected body is,
//! so the engine-side handlers stay out of reach until one lands (tracked
//! on horizon-rust/horizon, linked from the PR).

pub mod seams;
pub use seams::RUNTIME;
pub mod constants;
pub mod config;
pub mod mixinbase;
pub mod inventory_util;
pub mod keybind_holder;
pub mod access;
pub mod api;
pub mod logic_handler;
pub mod mixins;
pub mod first_person_base;
pub mod first_person_model_core;
pub mod bootstrap;
pub mod modsupport;

use mod_api::{self, ClientHost, RegistrationContext, Registrar, SettingSpec};

use crate::config::{FirstPersonSettings, VanillaHands};
use crate::first_person_model_core::FirstPersonModelCore;

#[cfg(test)]
mod tests;

/// Upstream mod id.
pub const MOD_ID: &str = "firstperson";

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    /// The original's config fields registered as settings, same defaults.
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let cfg = FirstPersonSettings::default();
        let _ = registrar.register_setting(SettingSpec::toggle(
            "enabled_by_default",
            "setting.first_person_model.enabled_by_default",
            cfg.enabled_by_default,
        ));
        // The offsets: upstream stores unbounded integers; the range kind
        // carries them with a wide slider.
        for (key, label, value) in [
            ("x_offset", "setting.first_person_model.x_offset", cfg.x_offset),
            ("sneak_x_offset", "setting.first_person_model.sneak_x_offset", cfg.sneak_x_offset),
            ("sit_x_offset", "setting.first_person_model.sit_x_offset", cfg.sit_x_offset),
        ] {
            let _ = registrar.register_setting(SettingSpec::range(
                key,
                label,
                -1000.0,
                1000.0,
                1.0,
                value as f64,
            ));
        }
        let _ = registrar.register_setting(SettingSpec::toggle(
            "render_stuck_features",
            "setting.first_person_model.render_stuck_features",
            cfg.render_stuck_features,
        ));
        let _ = registrar.register_setting(SettingSpec::choice(
            "vanilla_hands_mode",
            "setting.first_person_model.vanilla_hands_mode",
            ["Off", "All", "AllDouble", "Items"],
            vanilla_hands_index(cfg.vanilla_hands_mode),
        ));
        let _ = registrar.register_setting(SettingSpec::toggle(
            "dynamic_mode",
            "setting.first_person_model.dynamic_mode",
            cfg.dynamic_mode,
        ));
        let _ = registrar.register_setting(SettingSpec::toggle(
            "vanilla_hands_skip_swimming",
            "setting.first_person_model.vanilla_hands_skip_swimming",
            cfg.vanilla_hands_skip_swimming,
        ));
        // auto_vanilla_hands, auto_toggle_mod_items and hidden_layers stay
        // compiled-in: the pinned mod API has no string-list setting kind,
        // as with Blur+'s screen lists.
    }

    /// The client tick start: the core's late init and toggle keybind, then
    /// the host's settings read back into the core's config.
    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientTickPreEvent) {
        let core = FirstPersonModelCore::instance();
        core.on_tick();
        apply_settings(host, &core);
    }

    /// The own player's render bookkeeping, left uncanceled: upstream never
    /// cancels the vanilla render, it adds its own in first person.
    fn render_player_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut mod_api::RenderPlayerPreEvent<'_>,
    ) -> mod_api::Flow {
        if event.who.local {
            FirstPersonModelCore::instance().set_rendering_player(true);
        }
        mod_api::Flow::Continue
    }

    fn render_player_post(
        &self,
        _host: &dyn ClientHost,
        event: &mut mod_api::RenderPlayerPostEvent<'_>,
    ) {
        if event.who.local {
            FirstPersonModelCore::instance().set_rendering_player(false);
        }
    }
}

/// The VanillaHands mode's index into the choice's options, in enum order.
fn vanilla_hands_index(mode: VanillaHands) -> usize {
    match mode {
        VanillaHands::Off => 0,
        VanillaHands::All => 1,
        VanillaHands::AllDouble => 2,
        VanillaHands::Items => 3,
    }
}

/// The mode at a choice index, in enum order.
fn vanilla_hands_from_index(i: usize) -> VanillaHands {
    match i {
        1 => VanillaHands::All,
        2 => VanillaHands::AllDouble,
        3 => VanillaHands::Items,
        _ => VanillaHands::Off,
    }
}

/// The host's settings read back into the core's config, through the host's
/// typed readers. The unregistered fields (the compiled-in sets) keep their
/// current values.
fn apply_settings(host: &dyn ClientHost, core: &FirstPersonModelCore) {
    let mut cfg = core.config();
    let bool_or = |k: &str, d: bool| host.setting_bool(k).unwrap_or(d);
    cfg.enabled_by_default = bool_or("enabled_by_default", cfg.enabled_by_default);
    cfg.render_stuck_features = bool_or("render_stuck_features", cfg.render_stuck_features);
    cfg.dynamic_mode = bool_or("dynamic_mode", cfg.dynamic_mode);
    cfg.vanilla_hands_skip_swimming =
        bool_or("vanilla_hands_skip_swimming", cfg.vanilla_hands_skip_swimming);
    let f64_or = |k: &str, d: f64| host.setting_f64(k).unwrap_or(d);
    cfg.x_offset = f64_or("x_offset", cfg.x_offset as f64) as i32;
    cfg.sneak_x_offset = f64_or("sneak_x_offset", cfg.sneak_x_offset as f64) as i32;
    cfg.sit_x_offset = f64_or("sit_x_offset", cfg.sit_x_offset as f64) as i32;
    if let Some(i) = host.setting_choice("vanilla_hands_mode") {
        cfg.vanilla_hands_mode = vanilla_hands_from_index(i as usize);
    }
    *core.base.config.borrow_mut() = Some(cfg);
}
