//! `client/gui/ConfigGui.java` (opened from ModMenu by `integrations/ReacharoundModMenu.java`):
//! the same Cloth Config screen, on `src/cloth`.

use std::cell::RefCell;

use crate::config::reacharound_config::ReacharoundConfig;
use cloth::host::{self, ModScreen};
use cloth::{BooleanToggle, ClothScreen, ConfigBuilder, Selector, TextField};
use mod_api::{ClientHost, Text};

type Cfg = ReacharoundConfig;

thread_local!(pub static SCREEN: RefCell<ModScreen> = const { RefCell::new(ModScreen::new(crate::ID)) });

fn tr(key: &str) -> Text {
    Text::translate(key, vec![])
}

/// A selector over byte values whose names are `<key>.<name>`; values outside the list show the
/// first name, as the Java `switch`'s default does.
fn selector(
    label: &str,
    names: &'static [&'static str],
    value: i8,
    default: i8,
    set: fn(&mut Cfg, i8),
) -> Selector<i8> {
    let values: Vec<i8> = (0..names.len() as i8).collect();
    let prefix = label.to_owned();
    Selector::new(tr(label), values, value, move |v| {
        let name = names.get(*v as usize).unwrap_or(&names[0]);
        tr(&format!("{prefix}.{name}"))
    })
    .set_default_value(default)
    .set_save_consumer(move |v| crate::config_mut(|c| set(c, v)))
}

fn toggle(label: &str, value: bool, default: bool, set: fn(&mut Cfg, bool)) -> BooleanToggle {
    BooleanToggle::new(tr(label), value)
        .set_default_value(default)
        .set_save_consumer(move |v| crate::config_mut(|c| set(c, v)))
}

fn alpha_color(label: &str, value: i32, default: u32, set: fn(&mut Cfg, i32)) -> TextField {
    TextField::alpha_color(tr(label), value)
        .set_default_color(default as i32)
        .save_color(move |v| crate::config_mut(|c| set(c, v)))
}

fn string(label: &str, value: &str, default: &str, set: fn(&mut Cfg, String)) -> TextField {
    TextField::string(tr(label), value)
        .set_default_str(default)
        .save_str(move |v| crate::config_mut(|c| set(c, v)))
}

fn float(label: &str, value: f32, default: f32, set: fn(&mut Cfg, f32)) -> TextField {
    TextField::float(tr(label), value)
        .set_default_float(default)
        .save_float(move |v| crate::config_mut(|c| set(c, v)))
}

const INTERPOLATIONS: &[&str] = &["none", "linear", "quadratic", "cubic"];

/// `getConfigScreen(parent, isTransparent)`.
pub fn get_config_screen(config: &Cfg, is_transparent: bool) -> ClothScreen {
    let mut builder = ConfigBuilder::create(tr("reacharound.config"));
    builder.set_saving_runnable(|host| crate::save_config(&*host));
    let options = builder.get_or_create_category(tr("reacharound.config.options"));
    let indicator2d = builder.get_or_create_category(tr("reacharound.config.indicator2d"));
    let indicator3d = builder.get_or_create_category(tr("reacharound.config.indicator3d"));
    let animation = builder.get_or_create_category(tr("reacharound.config.animation"));

    let c = builder.category(options);
    c.add_entry(toggle("reacharound.config.indicator.enabled", config.enabled, false, |c, v| c.enabled = v));
    c.add_entry(toggle("reacharound.config.indicator.offhand", config.offhand, true, |c, v| c.offhand = v));
    c.add_entry(toggle("reacharound.config.indicator.render2d", config.render2d, false, |c, v| c.render2d = v));
    c.add_entry(toggle("reacharound.config.indicator.render3d", config.render3d, true, |c, v| c.render3d = v));
    c.add_entry(selector(
        "reacharound.config.indicator.axis",
        &["both", "horizontal", "vertical"],
        config.axis,
        0,
        |c, v| c.axis = v,
    ));

    let c = builder.category(indicator2d);
    c.add_entry(selector(
        "reacharound.config.indicator.style2d",
        &["default", "quark", "custom"],
        config.indicator_2d_style,
        0,
        |c, v| c.indicator_2d_style = v,
    ));
    c.add_entry(string("reacharound.config.indicator.vertical", &config.indicator_vertical, "|   |", |c, v| {
        c.indicator_vertical = v
    }));
    c.add_entry(string("reacharound.config.indicator.horizontal", &config.indicator_horizontal, "{   }", |c, v| {
        c.indicator_horizontal = v
    }));
    c.add_entry(alpha_color("reacharound.config.indicator.color", config.indicator_color_2d, 0xffffffff, |c, v| {
        c.indicator_color_2d = v
    }));
    c.add_entry(alpha_color(
        "reacharound.config.indicator.colorObstructed",
        config.indicator_color_2d_obstructed,
        0xffff5555,
        |c, v| c.indicator_color_2d_obstructed = v,
    ));
    c.add_entry(float("reacharound.config.indicator.offsetX", config.indicator_offset_x, 0.0, |c, v| {
        c.indicator_offset_x = v
    }));
    c.add_entry(float("reacharound.config.indicator.offsetY", config.indicator_offset_y, 0.0, |c, v| {
        c.indicator_offset_y = v
    }));

    let c = builder.category(indicator3d);
    c.add_entry(alpha_color(
        "reacharound.config.indicator.colorOutline",
        config.indicator_color_3d_outline,
        0xaa000000,
        |c, v| c.indicator_color_3d_outline = v,
    ));
    c.add_entry(alpha_color(
        "reacharound.config.indicator.colorSolid",
        config.indicator_color_3d_solid,
        0x44000000,
        |c, v| c.indicator_color_3d_solid = v,
    ));
    c.add_entry(alpha_color(
        "reacharound.config.indicator.colorOutlineObstructed",
        config.indicator_color_3d_obstructed_outline,
        0xaaff5555,
        |c, v| c.indicator_color_3d_obstructed_outline = v,
    ));
    c.add_entry(alpha_color(
        "reacharound.config.indicator.colorSolidObstructed",
        config.indicator_color_3d_obstructed_solid,
        0x44ff5555,
        |c, v| c.indicator_color_3d_obstructed_solid = v,
    ));
    c.add_entry(selector(
        "reacharound.config.indicator.style3d",
        &["both", "outline", "solid"],
        config.indicator_3d_style,
        0,
        |c, v| c.indicator_3d_style = v,
    ));
    c.add_entry(
        float("reacharound.config.indicator.thickness3d", config.indicator_3d_thickness, 4.0, |c, v| {
            c.indicator_3d_thickness = v
        })
        .set_float_range(0.0, 8.0),
    );

    let c = builder.category(animation);
    c.add_entry(
        TextField::int(tr("reacharound.config.animation.duration"), config.indicator_animation_duration)
            .set_default_int(5)
            .save_int(|v| crate::config_mut(|c| c.indicator_animation_duration = v)),
    );
    c.add_entry(selector(
        "reacharound.config.animation.interpolation",
        INTERPOLATIONS,
        config.indicator_animation_interpolation,
        2,
        |c, v| c.indicator_animation_interpolation = v,
    ));
    // The names of both interpolation selectors are under `...interpolation`.
    c.add_entry(
        Selector::new(
            tr("reacharound.config.animation.fadeInterpolation"),
            vec![0_i8, 1, 2, 3],
            config.indicator_animation_fade_interpolation,
            |v| {
                let name = INTERPOLATIONS.get(*v as usize).unwrap_or(&INTERPOLATIONS[0]);
                tr(&format!("reacharound.config.animation.interpolation.{name}"))
            },
        )
        .set_default_value(2)
        .set_save_consumer(|v| crate::config_mut(|c| c.indicator_animation_fade_interpolation = v)),
    );

    builder.set_transparent_background(is_transparent);
    builder.build()
}

/// What `ReacharoundModMenu` does when the screen is asked for: `level != null` makes it
/// transparent.
pub fn open(host: &dyn ClientHost) -> ClothScreen {
    crate::ensure_config(host);
    get_config_screen(&crate::config(), host.local_player().is_some())
}

pub fn render(host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
    host::render(&SCREEN, host, event, open);
}

pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut ClothScreen)) -> mod_api::Flow {
    host::input(&SCREEN, host, open, f)
}
