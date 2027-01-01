/*
 * Port of Remove Reloading Screen (rrls) to Rust for Horizon.
 *
 * Copyright 2023 - 2026 dima_dencep (upstream, OSL-3.0); Rust translation 2026 sparticle.
 *
 * Licensed under the Open Software License, Version 3.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *     https://spdx.org/licenses/OSL-3.0.txt
 *
 * Exact 1:1 translation of the upstream Java. Where an upstream file binds
 * to a Minecraft/Fabric API Horizon does not expose, the same shape is kept
 * and the host side is a seam (see README).
 */

//! Exact 1:1 translation of Remove Reloading Screen (rrls), upstream Java by
//! dima_dencep, https://github.com/dima-dencep/rrls @576a474 (OSL-3.0). The
//! Minecraft/Fabric APIs that do not exist on Horizon are host seams with the
//! same shapes and semantics; the resource-reload seam is tracked under
//! horizon-rust/horizon #15868. Rust port by sparticle, upstream by dima_dencep.
//!
//! Upstream package layout maps to the modules below:
//!
//! - `rrls`     <- Rrls.java (the reload bookkeeping and shared state)
//! - `config`   <- config/ (RrlsConfig and its enums)
//! - `utils`    <- utils/ (overlay helper, texture and atlas reload
//!   queues, GUI graphics, easing and rainbow)
//! - `services` <- services/
//! - `screens`  <- screens/
//! - `mixins`   <- the translated mixin logic
//!
//! The mod API carries the registrations: 15 of the 17 config fields register
//! as settings on the mod's Options > Mods page with upstream labels, the
//! config loads from `config/rrls.json` on first tick and saves on changes,
//! and `setting_changed` writes each change through to the shared store. What
//! the mod API does not expose yet stays behind the seams and is documented
//! in the manifest: the resource-reload lifecycle and screen replacement,
//! the HUD overlay draw, and the resource-pack status channel.

pub mod rrls;
pub mod config;
pub mod utils;
pub mod services;
pub mod screens;
pub mod mixins;

use mod_api::{self, ClientHost, RegistrationContext, Registrar, SettingSpec};

use crate::config::{DoubleLoad, HideType, RrlsConfig, Type as OverlayType};
use crate::utils::ease::Ease;

#[derive(Default)]
struct Mod;

/// The choice order each settings choice maps back onto the config enum.
const HIDE_ORDER: [HideType; 4] = [
    HideType::All,
    HideType::Loading,
    HideType::Reloading,
    HideType::None,
];
const TYPE_ORDER: [OverlayType; 4] = [
    OverlayType::Progress,
    OverlayType::Text,
    OverlayType::TextWithBackground,
    OverlayType::None,
];
const DOUBLE_LOAD_ORDER: [DoubleLoad; 3] = [
    DoubleLoad::ForceLoad,
    DoubleLoad::Load,
    DoubleLoad::None,
];
const EASE_COUNT: usize = 34;
const EASE_ORDER: [Ease; EASE_COUNT] = [
    Ease::Linear,
    Ease::Constant,
    Ease::InSine,
    Ease::OutSine,
    Ease::InOutSine,
    Ease::InCubic,
    Ease::OutCubic,
    Ease::InOutCubic,
    Ease::InQuad,
    Ease::OutQuad,
    Ease::InOutQuad,
    Ease::InQuart,
    Ease::OutQuart,
    Ease::InOutQuart,
    Ease::InQuint,
    Ease::OutQuint,
    Ease::InOutQuint,
    Ease::InExpo,
    Ease::OutExpo,
    Ease::InOutExpo,
    Ease::InCirc,
    Ease::OutCirc,
    Ease::InOutCirc,
    Ease::InBack,
    Ease::OutBack,
    Ease::InOutBack,
    Ease::InElastic,
    Ease::OutElastic,
    Ease::InOutElastic,
    Ease::InBounce,
    Ease::OutBounce,
    Ease::InOutBounce,
    Ease::CatmullRom,
    Ease::Step
];
const EASE_LABELS: [&str; EASE_COUNT] = [
    "Linear",
        "Constant",
        "InSine",
        "OutSine",
        "InOutSine",
        "InCubic",
        "OutCubic",
        "InOutCubic",
        "InQuad",
        "OutQuad",
        "InOutQuad",
        "InQuart",
        "OutQuart",
        "InOutQuart",
        "InQuint",
        "OutQuint",
        "InOutQuint",
        "InExpo",
        "OutExpo",
        "InOutExpo",
        "InCirc",
        "OutCirc",
        "InOutCirc",
        "InBack",
        "OutBack",
        "InOutBack",
        "InElastic",
        "OutElastic",
        "InOutElastic",
        "InBounce",
        "OutBounce",
        "InOutBounce",
        "CatmullRom",
        "Step"
];

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    /// The config fields registered as settings, same labels, defaults and
    /// options as the upstream config screen (`rrls.configuration.*`). Two
    /// fields stay file-held: `reload_text` (a string) and `easing_arg` (an
    /// optional number), for which the settings API has no field kind yet.
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let cfg = RrlsConfig::default();

        let _ = registrar.register_setting(SettingSpec::choice(
            "hide_type",
            "rrls.configuration.hideOverlays",
            [
                "rrls.configuration.hide.all",
                "rrls.configuration.hide.loading",
                "rrls.configuration.hide.reloading",
                "rrls.configuration.hide_doubleload.none",
            ],
            HIDE_ORDER.iter().position(|v| *v == cfg.hide_type).unwrap_or(0),
        ));
        let _ = registrar.register_setting(
            SettingSpec::toggle("block_overlay", "rrls.configuration.blockOverlay", cfg.block_overlay)
                .tooltip("rrls.configuration.blockOverlay.tooltip"),
        );
        let _ = registrar.register_setting(SettingSpec::toggle(
            "mini_render",
            "rrls.configuration.miniRender",
            cfg.mini_render,
        ));
        let _ = registrar.register_setting(
            SettingSpec::toggle("enable_scissor", "rrls.configuration.enableScissor", cfg.enable_scissor)
                .tooltip("rrls.configuration.enableScissor.tooltip"),
        );
        let _ = registrar.register_setting(SettingSpec::choice(
            "type",
            "rrls.configuration.type",
            [
                "rrls.configuration.type.progress",
                "rrls.configuration.type.text",
                "rrls.configuration.type.textbg",
                "rrls.configuration.type.none",
            ],
            TYPE_ORDER.iter().position(|v| *v == cfg.r#type).unwrap_or(0),
        ));
        let _ = registrar.register_setting(
            SettingSpec::toggle("rgb_progress", "rrls.configuration.rgbProgress", cfg.rgb_progress)
                .tooltip("rrls.configuration.rgbProgress.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::toggle(
                "interpolate_progress",
                "rrls.configuration.interpolateProgress",
                cfg.interpolate_progress,
            )
            .tooltip("rrls.configuration.interpolateProgress.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::toggle(
                "interpolate_at_end",
                "rrls.configuration.interpolateAtEnd",
                cfg.interpolate_at_end,
            )
            .tooltip("rrls.configuration.interpolateAtEnd.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::choice("easing", "rrls.configuration.ease", EASE_LABELS, EASE_ORDER.iter().position(|v| *v == cfg.easing).unwrap_or(0))
                .tooltip("rrls.configuration.ease.tooltip"),
        );
        let _ = registrar.register_setting(SettingSpec::toggle(
            "reset_resources",
            "rrls.configuration.resetResources",
            cfg.reset_resources,
        ));
        let _ = registrar.register_setting(
            SettingSpec::toggle("re_init_screen", "rrls.configuration.reInitScreen", cfg.re_init_screen)
                .tooltip("rrls.configuration.reInitScreen.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::toggle(
                "early_pack_status_send",
                "rrls.configuration.earlyPackStatusSend",
                cfg.early_pack_status_send,
            )
            .tooltip("rrls.configuration.earlyPackStatusSend.tooltip"),
        );
        let _ = registrar.register_setting(SettingSpec::choice(
            "double_load",
            "rrls.configuration.doubleLoad",
            [
                "rrls.configuration.doubleload.force",
                "rrls.configuration.doubleload.load",
                "rrls.configuration.hide_doubleload.none",
            ],
            DOUBLE_LOAD_ORDER.iter().position(|v| *v == cfg.double_load).unwrap_or(2),
        ));
        let _ = registrar.register_setting(SettingSpec::toggle(
            "skip_forge_overlay",
            "rrls.configuration.skipForgeOverlay",
            cfg.skip_forge_overlay,
        ));
        let _ = registrar.register_setting(
            SettingSpec::range(
                "animation_speed",
                "rrls.configuration.animationSpeed",
                0.1,
                10.0,
                0.1,
                cfg.animation_speed as f64,
            )
            .tooltip("rrls.configuration.animationSpeed.tooltip"),
        );
    }

    /// Writes the changed setting through to the shared config store, then
    /// saves `config/rrls.json`. The new value is already kept by the game,
    /// so the host's setting readers supply it.
    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut mod_api::SettingChangedEvent<'_>) {
        if event.mod_id != crate::rrls::MOD_ID {
            return;
        }
        {
            let mut cfg = crate::utils::overlay_helper::config().write().expect("rrls config");
            match event.key {
                "hide_type" => {
                    if let Some(i) = host.setting_choice(event.key) {
                        if let Some(v) = HIDE_ORDER.get(i as usize) {
                            cfg.hide_type = *v;
                        }
                    }
                }
                "block_overlay" => {
                    if let Some(v) = host.setting_bool(event.key) {
                        cfg.block_overlay = v;
                    }
                }
                "mini_render" => {
                    if let Some(v) = host.setting_bool(event.key) {
                        cfg.mini_render = v;
                    }
                }
                "enable_scissor" => {
                    if let Some(v) = host.setting_bool(event.key) {
                        cfg.enable_scissor = v;
                    }
                }
                "type" => {
                    if let Some(i) = host.setting_choice(event.key) {
                        if let Some(v) = TYPE_ORDER.get(i as usize) {
                            cfg.r#type = *v;
                        }
                    }
                }
                "rgb_progress" => {
                    if let Some(v) = host.setting_bool(event.key) {
                        cfg.rgb_progress = v;
                    }
                }
                "interpolate_progress" => {
                    if let Some(v) = host.setting_bool(event.key) {
                        cfg.interpolate_progress = v;
                    }
                }
                "interpolate_at_end" => {
                    if let Some(v) = host.setting_bool(event.key) {
                        cfg.interpolate_at_end = v;
                    }
                }
                "easing" => {
                    if let Some(i) = host.setting_choice(event.key) {
                        if let Some(v) = EASE_ORDER.get(i as usize) {
                            cfg.easing = *v;
                        }
                    }
                }
                "reset_resources" => {
                    if let Some(v) = host.setting_bool(event.key) {
                        cfg.reset_resources = v;
                    }
                }
                "re_init_screen" => {
                    if let Some(v) = host.setting_bool(event.key) {
                        cfg.re_init_screen = v;
                    }
                }
                "early_pack_status_send" => {
                    if let Some(v) = host.setting_bool(event.key) {
                        cfg.early_pack_status_send = v;
                    }
                }
                "double_load" => {
                    if let Some(i) = host.setting_choice(event.key) {
                        if let Some(v) = DOUBLE_LOAD_ORDER.get(i as usize) {
                            cfg.double_load = *v;
                        }
                    }
                }
                "skip_forge_overlay" => {
                    if let Some(v) = host.setting_bool(event.key) {
                        cfg.skip_forge_overlay = v;
                    }
                }
                "animation_speed" => {
                    if let Some(v) = host.setting_f64(event.key) {
                        cfg.animation_speed = v as f32;
                    }
                }
                _ => {}
            }
        }
        save_config_file();
    }

    /// First tick: load `config/rrls.json` into the shared store.
    fn client_tick_pre(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::ClientTickPreEvent) {
        use std::sync::Once;
        static ONCE: Once = Once::new();
        ONCE.call_once(load_config_file);
    }
}

// ---------------------------------------------------------------------------
// The config file: `config/rrls.json`.
// ---------------------------------------------------------------------------

/// Host seam for the game's config directory: the mod API does not expose it,
/// so the launcher's working directory is used (`config/rrls.json`).
pub fn config_path() -> std::path::PathBuf {
    std::path::PathBuf::from("config").join("rrls.json")
}

/// Reads `config/rrls.json` into the shared store; a missing file saves the
/// defaults, a malformed one is dropped and defaults saved (the upstream
/// config load failing open).
pub fn load_config_file() {
    let text = match std::fs::read_to_string(config_path()) {
        Ok(text) => text,
        Err(_) => {
            save_config_file();
            return;
        }
    };
    match serde_json::from_str::<RrlsConfig>(&text) {
        Ok(loaded) => {
            *crate::utils::overlay_helper::config().write().expect("rrls config") = loaded;
        }
        Err(_) => save_config_file(),
    }
}

/// Writes the shared store to `config/rrls.json`.
pub fn save_config_file() {
    let json = match serde_json::to_string_pretty(
        &crate::utils::overlay_helper::config().read().expect("rrls config").clone(),
    ) {
        Ok(json) => json,
        Err(_) => return,
    };
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, json);
}
