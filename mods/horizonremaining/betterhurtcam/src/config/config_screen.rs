//! `ConfigScreen.java`: the four widgets of ukulib's `AbstractConfigScreen`.

use crate::better_hurt_cam::{config, get_manager};
use crate::config::hurt_cam_type::HurtCamType;
use crate::ukulib::java::{format_2f, parse_double};
use crate::ukulib::screen::{ConfigScreen, Widget};
use mod_api::{ClientHost, Text};

/// `getWidgets(config)`.
pub fn create(host: &dyn ClientHost) -> ConfigScreen {
    let c = config(host);
    let on_off = || vec![Text::translate("options.on", vec![]), Text::translate("options.off", vec![])];
    let types = HurtCamType::VALUES.iter().map(|t| Text::translate(t.get_translation_key(), vec![])).collect();
    ConfigScreen::new(
        "BetterHurtCam Config",
        vec![
            Widget::cycle("betterhurtcam.option.enabled", on_off(), usize::from(!c.is_enabled()), |host, i| {
                get_manager(|m| m.get_config(host).set_enabled(i == 0));
            }),
            Widget::input("betterhurtcam.option.strength", &format_2f(c.get_multiplier()), convert, |host, v| {
                get_manager(|m| m.get_config(host).set_multiplier(v));
            }),
            Widget::cycle("betterhurtcam.option.heartBlink", on_off(), usize::from(!c.is_heart_blink()), |host, i| {
                get_manager(|m| m.get_config(host).set_heart_blink(i == 0));
            }),
            Widget::cycle("betterhurtcam.option.type", types, c.get_type().ordinal(), |host, i| {
                if let Some(t) = HurtCamType::VALUES.get(i).copied() {
                    get_manager(|m| m.get_config(host).set_type(t));
                }
            }),
        ],
    )
}

fn convert(value: &str) -> Option<f64> {
    parse_double(&value.replace(',', "."))
}
