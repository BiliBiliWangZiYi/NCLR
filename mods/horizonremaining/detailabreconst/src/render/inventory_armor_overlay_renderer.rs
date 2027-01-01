//! `com.redlimerl.detailab.render.InventoryArmorOverlayRenderer`: protection type overlays on
//! armor items in the inventory.

use mod_api::{DrawContext, GuiDraw, ItemStack};

use super::armor_effect_utils;
use crate::config::config_enum_type::ProtectionEffect;
use crate::detail_armor_bar::get_config;
use crate::java_awt_color::Color;

/// The protection color for the item based on its enchantments; none without protection.
fn get_protection_color(levels: &[i32; 5]) -> Option<Color> {
    let (generic, projectile, explosive, fire) = (levels[0], levels[1], levels[2], levels[3]);
    if generic == 0 && projectile == 0 && explosive == 0 && fire == 0 {
        return None;
    }
    let alpha = armor_effect_utils::get_effect_alpha(120, 0.75);
    let config = get_config();
    let options = config.get_options();
    if options.effect_type() == ProtectionEffect::None {
        return None;
    }
    if options.toggle_uniform_color {
        return Some(armor_effect_utils::with_alpha(options.get_uniform_color(), alpha));
    }
    let base_color = if generic > 0 {
        Some(options.get_protection_color_generic())
    } else if projectile > 0 {
        Some(options.get_protection_color_projectile())
    } else if explosive > 0 {
        Some(options.get_protection_color_blast())
    } else if fire > 0 {
        Some(options.get_protection_color_fire())
    } else {
        None
    };
    base_color.map(|c| armor_effect_utils::with_alpha(c, alpha))
}

fn get_thorns_color(levels: &[i32; 5]) -> Option<Color> {
    let thorns = levels[4];
    if thorns == 0 {
        return None;
    }
    if get_config().get_options().effect_type() == ProtectionEffect::None {
        return None;
    }
    let alpha = armor_effect_utils::get_effect_alpha(120, 0.75);
    Some(Color::rgba(255, 255, 255, alpha))
}

/// Checks if the item is an armor piece that should have overlays rendered.
#[allow(dead_code)]
pub fn should_render_overlay(item_stack: Option<&ItemStack>) -> bool {
    if !get_config().get_options().toggle_inventory_overlay {
        return false;
    }
    if item_stack.is_none() {
        return false;
    }
    let levels = armor_effect_utils::get_protection_levels(item_stack);
    get_protection_color(&levels).is_some() || get_thorns_color(&levels).is_some()
}

/// Renders the protection type overlay on an armor item in inventory, after the item.
pub fn render_overlay(context: &mut dyn DrawContext, item_stack: &ItemStack, x: i32, y: i32) {
    let config = get_config();
    let options = config.get_options();
    if !options.toggle_inventory_overlay {
        return;
    }
    let levels = armor_effect_utils::get_protection_levels(Some(item_stack));
    let mut draws = Vec::new();
    if options.toggle_enchants {
        if let Some(protection_color) = get_protection_color(&levels).filter(|c| c.get_alpha() > 0) {
            render_protection_overlay(&mut draws, x, y, protection_color, options.effect_type());
        }
    }
    if options.toggle_thorns {
        if let Some(thorns_color) = get_thorns_color(&levels).filter(|c| c.get_alpha() > 0) {
            render_thorns_overlay(&mut draws, x, y, thorns_color);
        }
    }
    if !draws.is_empty() {
        let _ = context.gui_paint(&draws);
    }
}

/// `context.fill(x0, y0, x1, y1, argb)`.
fn fill(draws: &mut Vec<GuiDraw>, x0: i32, y0: i32, x1: i32, y1: i32, argb: i32) {
    draws.push(GuiDraw::Fill { x0, y0, x1, y1, color: argb as u32 });
}

/// Renders a colored border/overlay for protection enchantments.
fn render_protection_overlay(context: &mut Vec<GuiDraw>, x: i32, y: i32, color: Color, effect_type: ProtectionEffect) {
    let alpha = color.get_alpha();
    let argb = (alpha << 24) | (color.get_red() << 16) | (color.get_green() << 8) | color.get_blue();
    fill(context, x, y, x + 16, y + 1, argb);
    fill(context, x, y + 15, x + 16, y + 16, argb);
    fill(context, x, y, x + 1, y + 16, argb);
    fill(context, x + 15, y, x + 16, y + 16, argb);
    if effect_type == ProtectionEffect::Aura {
        let inner_alpha = alpha / 2;
        let inner_argb = (inner_alpha << 24) | (color.get_red() << 16) | (color.get_green() << 8) | color.get_blue();
        fill(context, x + 1, y + 1, x + 15, y + 2, inner_argb);
        fill(context, x + 1, y + 14, x + 15, y + 15, inner_argb);
        fill(context, x + 1, y + 1, x + 2, y + 15, inner_argb);
        fill(context, x + 14, y + 1, x + 15, y + 15, inner_argb);
    }
}

fn render_thorns_overlay(context: &mut Vec<GuiDraw>, x: i32, y: i32, color: Color) {
    let alpha = color.get_alpha();
    let argb = (alpha << 24) | (color.get_red() << 16) | (color.get_green() << 8) | color.get_blue();
    fill(context, x + 13, y + 1, x + 15, y + 2, argb);
    fill(context, x + 14, y + 2, x + 15, y + 3, argb);
}
