//! Smooth GUI for Horizon: the mod API wiring of the screen animation.
//!
//! The logic core (upstream's config model and the SmoothGui statics)
//! lives in `config.rs` and `runtime.rs`, ported 1:1 (MIT (c) Ezzenix).
//! The hooks register the original's config fields as settings, same
//! defaults and ranges, and answer `/smoothgui`. The screen callbacks
//! (onRender, onScreenChanged, and the graphics push/pop) have no surface
//! in the client mod API yet; they are wired the day that lands, and the
//! seams stay recorded in the README.

use mod_api::{
    self, ClientHost, Command, CommandEvent, Flow, RegistrationContext, RegisterClientCommandsEvent,
    Registrar, SettingSpec,
};

mod config;
mod runtime;

#[derive(Default)]
struct Mod;

/// The mod's id: its settings' namespace and its command.
const MOD_ID: &str = "smoothgui";

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    /// Register the original's config fields as settings, same defaults and
    /// ranges (`@Hidden` set fields stay config-only).
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let _ = registrar.register_setting(SettingSpec::toggle(
            "enable_animation",
            "setting.smoothgui.enable_animation",
            true,
        ));
        let _ = registrar.register_setting(SettingSpec::range(
            "animation_time",
            "setting.smoothgui.animation_time",
            10.0,
            1000.0,
            1.0,
            220.0,
        ));
        let _ = registrar.register_setting(SettingSpec::range(
            "animation_scale",
            "setting.smoothgui.animation_scale",
            0.5,
            3.0,
            0.1,
            1.0,
        ));
        let _ = registrar.register_setting(SettingSpec::choice(
            "animation_style",
            "setting.smoothgui.animation_style",
            [
                "setting.smoothgui.animation_style.flat",
                "setting.smoothgui.animation_style.sine",
                "setting.smoothgui.animation_style.quad",
                "setting.smoothgui.animation_style.cubic",
                "setting.smoothgui.animation_style.quart",
                "setting.smoothgui.animation_style.quint",
                "setting.smoothgui.animation_style.expo",
                "setting.smoothgui.animation_style.circ",
                "setting.smoothgui.animation_style.back",
                "setting.smoothgui.animation_style.elastic",
            ],
            8,
        ));
        let _ = registrar.register_setting(SettingSpec::choice(
            "animation_direction",
            "setting.smoothgui.animation_direction",
            [
                "setting.smoothgui.animation_direction.up",
                "setting.smoothgui.animation_direction.down",
            ],
            1,
        ));
        let _ = registrar.register_setting(SettingSpec::toggle(
            "modify_background",
            "setting.smoothgui.modify_background",
            true,
        ));
        let _ = registrar.register_setting(SettingSpec::range(
            "background_opacity",
            "setting.smoothgui.background_opacity",
            0.0,
            1.0,
            0.01,
            0.65,
        ));
        let _ = registrar.register_setting(SettingSpec::range(
            "background_fade_time",
            "setting.smoothgui.background_fade_time",
            0.0,
            800.0,
            1.0,
            150.0,
        ));
        let _ = registrar.register_setting(SettingSpec::toggle(
            "always_blur_background",
            "setting.smoothgui.always_blur_background",
            false,
        ));
        let _ = registrar.register_setting(SettingSpec::toggle(
            "repeat_same_screen",
            "setting.smoothgui.repeat_same_screen",
            false,
        ));
        let _ = registrar.register_setting(SettingSpec::toggle(
            "default_only_inventories",
            "setting.smoothgui.default_only_inventories",
            false,
        ));
        let _ = registrar.register_setting(SettingSpec::toggle(
            "config_mode",
            "setting.smoothgui.config_mode",
            false,
        ));
        let _ = registrar.register_setting(SettingSpec::toggle(
            "smooth_hotbar",
            "setting.smoothgui.smooth_hotbar",
            true,
        ));
        let _ = registrar.register_setting(SettingSpec::range(
            "hotbar_speed",
            "setting.smoothgui.hotbar_speed",
            5.0,
            50.0,
            1.0,
            35.0,
        ));
    }

    /// `/smoothgui` and its `sg` short form, answered locally and consumed.
    fn register_client_commands(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent,
    ) {
        event
            .commands
            .push(Command::new("smoothgui <status|style|direction|time|scale|opacity>"));
        event
            .commands
            .push(Command::new("sg <status|style|direction|time|scale|opacity>"));
    }

    /// `/smoothgui`: read and write the live config, persisting through the
    /// settings surface (the original's config file).
    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent) -> Flow {
        // The engine strips the leading slash before dispatch, so the
        // command arrives bare; both forms match.
        let raw = event.command.trim();
        let bare = raw.strip_prefix('/').unwrap_or(raw);
        let body = bare
            .strip_prefix("smoothgui")
            .or_else(|| bare.strip_prefix("sg"));
        let Some(body) = body else {
            return Flow::Continue;
        };
        let words: Vec<&str> = body.split_whitespace().collect();
        let head = words.first().copied().unwrap_or("status");
        let arg = words.get(1).copied();
        let reply: String = match head {
            "status" => runtime::summary(&read_config(host)),
            "style" => match arg.map(|w| w.to_uppercase()) {
                Some(name) => {
                    let mut cfg = read_config(host);
                    if let Some(style) = config::EasingStyle::ALL.iter().find(|s| s.name() == name) {
                        cfg.animation_style = *style;
                        write_config(host, &cfg);
                    }
                    runtime::summary(&read_config(host))
                }
                None => format!("usage: /smoothgui style <{}>", config::EasingStyle::ALL.iter().map(|s| s.name()).collect::<Vec<_>>().join("|").to_lowercase()),
            },
            "direction" => match arg {
                Some("up") | Some("UP") => {
                    let mut cfg = read_config(host);
                    cfg.animation_direction = config::AnimationDirection::Up;
                    write_config(host, &cfg);
                    runtime::summary(&read_config(host))
                }
                Some("down") | Some("DOWN") => {
                    let mut cfg = read_config(host);
                    cfg.animation_direction = config::AnimationDirection::Down;
                    write_config(host, &cfg);
                    runtime::summary(&read_config(host))
                }
                _ => "usage: /smoothgui direction <up|down>".to_owned(),
            },
            "time" => match arg.and_then(|w| w.parse::<i64>().ok()) {
                Some(value) if (10..=1000).contains(&value) => {
                    let mut cfg = read_config(host);
                    cfg.animation_time = value;
                    write_config(host, &cfg);
                    runtime::summary(&read_config(host))
                }
                _ => "usage: /smoothgui time <10 to 1000>".to_owned(),
            },
            "scale" => match arg.and_then(|w| w.parse::<f64>().ok()) {
                Some(value) if (0.5..=3.0).contains(&value) => {
                    let mut cfg = read_config(host);
                    cfg.animation_scale = value;
                    write_config(host, &cfg);
                    runtime::summary(&read_config(host))
                }
                _ => "usage: /smoothgui scale <0.5 to 3>".to_owned(),
            },
            "opacity" => match arg.and_then(|w| w.parse::<f64>().ok()) {
                Some(value) if (0.0..=1.0).contains(&value) => {
                    let mut cfg = read_config(host);
                    cfg.background_opacity = value;
                    write_config(host, &cfg);
                    runtime::summary(&read_config(host))
                }
                _ => "usage: /smoothgui opacity <0 to 1>".to_owned(),
            },
            _ => "usage: /smoothgui <status|style|direction|time|scale|opacity>".to_owned(),
        };
        let _ = host.chat_line(mod_api::Text::literal(reply));
        Flow::Cancel
    }
}

/// Write one setting back (the command's changes persist like the
/// original's config file did).
fn write_config(host: &mut dyn ClientHost, cfg: &config::ModConfig) {
    runtime::set_config(cfg.clone());
    host.set_setting(MOD_ID, "enable_animation", &cfg.enable_animation.to_string());
    host.set_setting(MOD_ID, "animation_time", &cfg.animation_time.to_string());
    host.set_setting(MOD_ID, "animation_scale", &cfg.animation_scale.to_string());
    host.set_setting(MOD_ID, "animation_style", &cfg.animation_style.index().to_string());
    host.set_setting(MOD_ID, "animation_direction", &cfg.animation_direction.index().to_string());
    host.set_setting(MOD_ID, "modify_background", &cfg.modify_background.to_string());
    host.set_setting(MOD_ID, "background_opacity", &cfg.background_opacity.to_string());
    host.set_setting(MOD_ID, "background_fade_time", &cfg.background_fade_time.to_string());
    host.set_setting(MOD_ID, "always_blur_background", &cfg.always_blur_background.to_string());
    host.set_setting(MOD_ID, "repeat_same_screen", &cfg.repeat_same_screen.to_string());
    host.set_setting(MOD_ID, "default_only_inventories", &cfg.default_only_inventories.to_string());
    host.set_setting(MOD_ID, "config_mode", &cfg.config_mode.to_string());
    host.set_setting(MOD_ID, "smooth_hotbar", &cfg.smooth_hotbar.to_string());
    host.set_setting(MOD_ID, "hotbar_speed", &cfg.hotbar_speed.to_string());
}

/// The settings read into the config shape, defaults filling any gap.
fn read_config(host: &dyn ClientHost) -> config::ModConfig {
    let mut cfg = config::ModConfig::default();
    if let Some(value) = host.setting_bool("enable_animation") {
        cfg.enable_animation = value;
    }
    if let Some(value) = host.setting_f64("animation_time") {
        cfg.animation_time = value as i64;
    }
    if let Some(value) = host.setting_f64("animation_scale") {
        cfg.animation_scale = value;
    }
    if let Some(index) = host.setting_choice("animation_style") {
        if let Some(style) = config::EasingStyle::from_index(index as usize) {
            cfg.animation_style = style;
        }
    }
    if let Some(index) = host.setting_choice("animation_direction") {
        if let Some(direction) = config::AnimationDirection::from_index(index as usize) {
            cfg.animation_direction = direction;
        }
    }
    if let Some(value) = host.setting_bool("modify_background") {
        cfg.modify_background = value;
    }
    if let Some(value) = host.setting_f64("background_opacity") {
        cfg.background_opacity = value;
    }
    if let Some(value) = host.setting_f64("background_fade_time") {
        cfg.background_fade_time = value as i64;
    }
    if let Some(value) = host.setting_bool("always_blur_background") {
        cfg.always_blur_background = value;
    }
    if let Some(value) = host.setting_bool("repeat_same_screen") {
        cfg.repeat_same_screen = value;
    }
    if let Some(value) = host.setting_bool("default_only_inventories") {
        cfg.default_only_inventories = value;
    }
    if let Some(value) = host.setting_bool("config_mode") {
        cfg.config_mode = value;
    }
    if let Some(value) = host.setting_bool("smooth_hotbar") {
        cfg.smooth_hotbar = value;
    }
    if let Some(value) = host.setting_f64("hotbar_speed") {
        cfg.hotbar_speed = value as i64;
    }
    cfg
}
