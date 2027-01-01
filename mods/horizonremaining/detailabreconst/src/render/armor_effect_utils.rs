//! `com.redlimerl.detailab.render.ArmorEffectUtils`.

use std::sync::Mutex;

use mod_api::ItemStack;

use crate::config::config_enum_type::{EffectSpeed, ProtectionEffect};
use crate::detail_armor_bar::{self, get_config};
use crate::java_awt_color::Color;
use crate::mc;

static CACHE: Mutex<(i64, i32)> = Mutex::new((-1, 30));

pub fn get_animation_speed() -> i32 {
    let current_tick = detail_armor_bar::get_ticks();
    let mut cache = CACHE.lock().unwrap();
    if current_tick != cache.0 {
        cache.0 = current_tick;
        cache.1 = match get_config().get_options().effect_speed() {
            EffectSpeed::VerySlow => 45,
            EffectSpeed::Slow => 37,
            EffectSpeed::Fast => 23,
            EffectSpeed::VeryFast => 15,
            _ => 30,
        };
    }
    cache.1
}

pub fn get_animation_speed_multiplier() -> f32 {
    match get_config().get_options().effect_speed() {
        EffectSpeed::VerySlow => 0.5,
        EffectSpeed::Slow => 0.75,
        EffectSpeed::Fast => 1.25,
        EffectSpeed::VeryFast => 1.5,
        _ => 1.0,
    }
}

pub fn get_effect_alpha(aura_alpha: i32, peak_outline_alpha: f32) -> i32 {
    match get_config().get_options().effect_type() {
        ProtectionEffect::Aura => aura_alpha,
        ProtectionEffect::Outline => get_pulsing_alpha(detail_armor_bar::get_ticks(), get_animation_speed(), peak_outline_alpha, false),
        ProtectionEffect::Static => java_round(peak_outline_alpha * 255.0),
        ProtectionEffect::None => 0,
    }
}

pub fn get_pulsing_alpha(time: i64, speed: i32, peak_alpha: f32, visible_first_half: bool) -> i32 {
    let speed64 = speed as i64;
    let phase = time % (speed64 * 4);
    let hidden_window = if visible_first_half { phase >= speed64 * 2 } else { phase < speed64 * 2 };
    if hidden_window {
        return 0;
    }
    let progress = (time % speed64) as f32 / (speed as f32 - 1.0);
    if time % (speed64 * 2) < speed64 {
        return java_round(lerp(progress, 0.0, peak_alpha) * 255.0);
    }
    java_round(lerp(progress, peak_alpha, 0.0) * 255.0)
}

/// `Mth.lerp`.
fn lerp(delta: f32, start: f32, end: f32) -> f32 {
    start + delta * (end - start)
}

/// `Math.round(float)`.
pub fn java_round(v: f32) -> i32 {
    (v + 0.5).floor() as i32
}

pub fn with_alpha(color: Color, alpha: i32) -> Color {
    Color::rgba(color.get_red(), color.get_green(), color.get_blue(), alpha)
}

pub fn apply_effect_alpha(base_color: Color, aura_alpha: i32, peak_outline_alpha: f32) -> Color {
    with_alpha(base_color, get_effect_alpha(aura_alpha, peak_outline_alpha))
}

pub fn get_protection_levels(item_stack: Option<&ItemStack>) -> [i32; 5] {
    let mut levels = [0; 5];
    if item_stack.is_none() {
        return levels;
    }
    for (key, level) in mc::enchantments_for_crafting(item_stack) {
        let level = level as i32;
        match key.as_str() {
            "minecraft:protection" => levels[0] = level,
            "minecraft:projectile_protection" => levels[1] = level,
            "minecraft:blast_protection" => levels[2] = level,
            "minecraft:fire_protection" => levels[3] = level,
            "minecraft:thorns" => levels[4] = level,
            _ => {}
        }
    }
    levels
}
