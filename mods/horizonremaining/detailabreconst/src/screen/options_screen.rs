//! `screen/OptionsScreen.java` on EclipseUI, with the host of the screen Horizon asks for: the
//! Config button of Options > Mods (`ModMenuConfigImpl`) and `key.detailab.open_config`.
//! `screen/TextInputScreen.java` is not translated: nothing in the mod opens it.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use eclipseui::{Category, ColorPicker, ConfigScreen, Dropdown, OptionRow, Slider, Toggle};
use mod_api::{ClientHost, Flow, Text};

use crate::config::config_enum_type::{Animation, EffectSpeed, HudPosition, ProtectionEffect};
use crate::config::detail_armor_bar_config::Options;
use crate::detail_armor_bar::CONFIG;
use crate::loaders::platform;

/// The mod id Horizon keys the screen by.
pub const MOD_SCREEN: &str = "detailabreconst";

const DEFAULT_EFFECT_ALPHA: u32 = 0x5000_0000;

fn option(key: &str) -> Text {
    Text::translate(format!("option.detailarmorbar.{key}"), vec![])
}

fn context(key: &str) -> Text {
    Text::translate(format!("context.detailarmorbar.{key}"), vec![])
}

fn read<T>(f: impl FnOnce(&Options) -> T) -> T {
    f(CONFIG.lock().unwrap_or_else(|e| e.into_inner()).get_options())
}

fn write(f: impl FnOnce(&mut Options)) {
    f(CONFIG.lock().unwrap_or_else(|e| e.into_inner()).get_options_mut())
}

fn to_opaque_argb(argb: i32) -> i32 {
    (0xFF00_0000 | (argb as u32 & 0x00FF_FFFF)) as i32
}

fn with_stored_alpha(current: i32, rgb: i32) -> i32 {
    let mut alpha = current as u32 & 0xFF00_0000;
    if alpha == 0 {
        alpha = DEFAULT_EFFECT_ALPHA;
    }
    (alpha | (rgb as u32 & 0x00FF_FFFF)) as i32
}

macro_rules! toggle {
    ($key:literal, $field:ident) => {
        Toggle::new(
            option(concat!("toggle.", $key)),
            context(concat!("toggle.", $key)),
            || read(|o| o.$field),
            |v| write(|o| o.$field = v),
            Options::DEFAULT.$field,
        )
    };
}

/// A dropdown over one of the config's enums, by ordinal.
fn dropdown<T: Copy + PartialEq + 'static>(
    key: &'static str,
    values: &'static [(&'static str, T)],
    get: fn(&Options) -> T,
    set: fn(&mut Options, T),
) -> OptionRow {
    let labels = values.iter().map(|(name, _)| option(&format!("{key}.{}", name.to_ascii_lowercase()))).collect();
    let ordinal = move |v: T| values.iter().position(|&(_, x)| x == v).unwrap_or(0);
    Dropdown::new(
        option(key),
        context(key),
        labels,
        move || ordinal(read(get)),
        move |i| write(|o| set(o, values[i].1)),
        ordinal(get(&Options::DEFAULT)),
    )
}

fn color(key: &'static str, get: fn(&Options) -> i32, set: fn(&mut Options, i32), presets: &[u32]) -> OptionRow {
    ColorPicker::new(
        option(key),
        context(key),
        move || to_opaque_argb(read(get)),
        move |v| write(|o| set(o, with_stored_alpha(get(o), v))),
        to_opaque_argb(get(&Options::DEFAULT)),
        presets,
    )
}

fn offset(name: &str, key: &str, get: fn(&Options) -> i32, set: fn(&mut Options, i32)) -> OptionRow {
    Slider::new(
        Text::literal(name),
        context(key),
        [-200.0, 200.0, 1.0],
        move || read(get) as f64,
        move |v| write(|o| set(o, v as i32)),
        get(&Options::DEFAULT) as f64,
        " px",
    )
}

/// `create(parent)`.
pub fn create() -> ConfigScreen {
    const CYAN: u32 = 0xFF99FFFF;
    const PURPLE: u32 = 0xFF7033AD;
    const YELLOW: u32 = 0xFFFFFF00;
    const ORANGE: u32 = 0xFFD23800;
    const WHITE: u32 = 0xFFFFFFFF;
    const GREEN: u32 = 0xFF00FF00;
    const BLUE: u32 = 0xFF0000FF;
    const RED: u32 = 0xFFFF0000;
    ConfigScreen::new(Text::translate("options.title", vec![]), || {
        CONFIG.lock().unwrap_or_else(|e| e.into_inner()).save(&platform::get_config_dir())
    })
    .category(
        Category::new(option("title.features"))
            .option(toggle!("enchantments", toggle_enchants))
            .option(toggle!("thorns", toggle_thorns))
            .option(toggle!("durability", toggle_durability))
            .option(toggle!("mending", toggle_mending))
            .option(toggle!("armor_types", toggle_armor_types))
            .option(toggle!("item_types", toggle_item_bar))
            .option(toggle!("empty_bar", toggle_empty_bar))
            .option(toggle!("stack_armor_bars", toggle_stack_armor_bars))
            .option(toggle!("align_enchantments", toggle_align_enchantments))
            .option(toggle!("uniform_color", toggle_uniform_color))
            .option(toggle!("armor_trims", toggle_armor_trims))
            .option(toggle!("durability_overlay", toggle_durability_overlay))
            .option(toggle!("inventory_overlay", toggle_inventory_overlay)),
    )
    .category(
        Category::new(option("title.animation"))
            .option(dropdown("effects.effect_type", &ProtectionEffect::NAMES, |o| o.effect_type(), |o, v| o.effect_type = Some(v)))
            .option(dropdown("effects.effect_speed", &EffectSpeed::NAMES, |o| o.effect_speed(), |o, v| o.effect_speed = Some(v)))
            .option(dropdown_thorn(&Animation::NAMES))
            .option(color(
                "effects.uniform_color",
                |o| o.get_uniform_color_argb(),
                |o, v| o.uniform_color_argb = Some(v),
                &[CYAN, PURPLE, YELLOW, ORANGE, WHITE, GREEN, BLUE, RED],
            ))
            .option(color(
                "effects.protection_generic_color",
                |o| o.get_protection_color_generic_argb(),
                |o, v| o.protection_color_generic_argb = Some(v),
                &[CYAN, PURPLE, YELLOW, ORANGE, WHITE, GREEN, BLUE, RED],
            ))
            .option(color(
                "effects.protection_projectile_color",
                |o| o.get_protection_color_projectile_argb(),
                |o, v| o.protection_color_projectile_argb = Some(v),
                &[PURPLE, CYAN, YELLOW, ORANGE, WHITE, GREEN, BLUE, RED],
            ))
            .option(color(
                "effects.protection_blast_color",
                |o| o.get_protection_color_blast_argb(),
                |o, v| o.protection_color_blast_argb = Some(v),
                &[YELLOW, CYAN, PURPLE, ORANGE, WHITE, GREEN, BLUE, RED],
            ))
            .option(color(
                "effects.protection_fire_color",
                |o| o.get_protection_color_fire_argb(),
                |o, v| o.protection_color_fire_argb = Some(v),
                &[ORANGE, CYAN, PURPLE, YELLOW, WHITE, GREEN, BLUE, RED],
            )),
    )
    .category(
        Category::new(option("title.positioning"))
            .option(offset("X Offset", "positioning.offset_x", |o| o.armor_bar_offset_x, |o, v| o.armor_bar_offset_x = v))
            .option(offset("Y Offset", "positioning.offset_y", |o| o.armor_bar_offset_y, |o, v| o.armor_bar_offset_y = v)),
    )
    .category(
        Category::new(option("title.durability"))
            .option(toggle!("durability_notifications", toggle_durability_notifications))
            .option(toggle!("repeated_notifications", toggle_repeated_durability_notifications))
            .option(toggle!("sound_notification", toggle_durability_sound_notification))
            .option(toggle!("toast_notification", toggle_durability_toast_notification))
            .option(toggle!("visual_effect", toggle_durability_visual_effect))
            .option(toggle!("threshold_50", toggle_threshold50))
            .option(toggle!("threshold_25", toggle_threshold25))
            .option(toggle!("threshold_10", toggle_threshold10))
            .option(toggle!("threshold_5", toggle_threshold5))
            .option(dropdown(
                "durability_hud.position",
                &HudPosition::NAMES,
                |o| o.durability_hud_position(),
                |o, v| o.durability_hud_position = Some(v),
            ))
            .option(offset("HUD X Offset", "durability_hud.offset_x", |o| o.durability_hud_offset_x, |o, v| o.durability_hud_offset_x = v))
            .option(offset("HUD Y Offset", "durability_hud.offset_y", |o| o.durability_hud_offset_y, |o, v| o.durability_hud_offset_y = v))
            .option(Slider::new(
                Text::literal("HUD Scale"),
                context("durability_hud.scale"),
                [0.5, 2.0, 0.25],
                || read(|o| o.durability_hud_scale as f64),
                |v| write(|o| o.durability_hud_scale = v as f32),
                Options::DEFAULT.durability_hud_scale as f64,
                "x",
            )),
    )
    .category(
        Category::new(option("title.etc"))
            .option(toggle!("vanilla_texture", toggle_vanilla_texture))
            .option(toggle!("compatible_heart_mod", toggle_compatible_heart_mod))
            .option(toggle!("inverse_slot", toggle_inverse_slot))
            .option(toggle!("inverse_overflow_icon", toggle_inverse_overflow_icon))
            .option(toggle!("hide_bar_without_armor", toggle_hide_bar_without_armor)),
    )
}

/// The thorns dropdown's keys are `effects.thorn.*`.
fn dropdown_thorn(values: &'static [(&'static str, Animation)]) -> OptionRow {
    dropdown("effects.thorn", values, |o| o.effect_thorn(), |o, v| o.effect_thorn = Some(v))
}

thread_local!(static SCREEN: RefCell<Option<ConfigScreen>> = const { RefCell::new(None) });
/// The screen was opened from the mod's entry in Options > Mods, and closes back to it.
static OPENED_FROM_MODS: AtomicBool = AtomicBool::new(false);

pub fn opened_from_mods_page() {
    OPENED_FROM_MODS.store(true, Ordering::Release);
}

pub fn take_opened_from_mods_page() -> bool {
    OPENED_FROM_MODS.swap(false, Ordering::AcqRel)
}

/// Runs `f` on the open screen, which is made when first asked for.
pub fn with_screen<R>(host: &dyn ClientHost, f: impl FnOnce(&mut ConfigScreen) -> R) -> Option<R> {
    if host.mod_screen().as_deref() != Some(MOD_SCREEN) {
        return None;
    }
    SCREEN.with_borrow_mut(|screen| Some(f(screen.get_or_insert_with(create))))
}

/// Hands the screen an input. The game never acts on it itself while the screen is open.
pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut ConfigScreen)) -> Flow {
    match with_screen(host, f) {
        Some(()) => Flow::Cancel,
        None => Flow::Continue,
    }
}

pub fn close_if_done(host: &mut dyn ClientHost) {
    if SCREEN.with_borrow(|s| s.as_ref().is_some_and(ConfigScreen::is_closed)) {
        SCREEN.set(None);
        host.mod_screen_close(MOD_SCREEN);
    }
}

/// The game closed the mod's screen: the next one starts anew.
pub fn closed() {
    OPENED_FROM_MODS.store(false, Ordering::Release);
    let _ = SCREEN.try_with(|s| s.try_borrow_mut().map(|mut s| s.take()));
}
