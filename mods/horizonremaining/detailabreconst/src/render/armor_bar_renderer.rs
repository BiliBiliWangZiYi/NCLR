//! `com.redlimerl.detailab.render.ArmorBarRenderer`.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use mod_api::{ClientHost, DrawContext, EquipmentSlot, ItemStack};

use super::armor_bar_utils;
use super::armor_effect_utils;
use super::armor_trim_handler::{self, TrimMaterial};
use super::in_game_drawer::{self, GuiGraphicsExtractor};
use crate::api::detail_armor_bar_api;
use crate::api::render::custom_armor_bar::{self, CustomArmorBar};
use crate::config::config_enum_type::{Animation, DurabilityThreshold, EffectSpeed, HudPosition, ProtectionEffect};
use crate::detail_armor_bar::{self, get_config, gui_armor_bar};
use crate::events::durability_notification_handler;
use crate::java_awt_color::Color;
use crate::mc::{self, Player};

/// `Tuple<ItemStack, CustomArmorBar>`.
type Tuple = (Option<ItemStack>, Arc<CustomArmorBar>);

#[derive(Clone, Copy, Default)]
struct LevelData {
    level: i32,
    count: i32,
}

pub static LAST_THORNS: Mutex<i64> = Mutex::new(0);
pub static LAST_MENDING: Mutex<i64> = Mutex::new(0);

/// The renderer's own fields (`INSTANCE`).
pub struct ArmorBarRenderer {
    pending_durability_flash: bool,
    active_durability_start_tick: i64,
    next_durability_can_start_tick: i64,
    /// `hud.getGuiTicks()` for the frame being drawn.
    gui_ticks: i32,
    /// `client.getWindow().getGuiScaledWidth()` for the frame being drawn.
    gui_scaled_width: i32,
    /// `renderDurabilityHUD` was asked for this frame (drawn by `render_durability_hud`).
    pub durability_hud_requested: bool,
}

pub static INSTANCE: LazyLock<Mutex<ArmorBarRenderer>> = LazyLock::new(|| {
    Mutex::new(ArmorBarRenderer {
        pending_durability_flash: false,
        active_durability_start_tick: -1,
        next_durability_can_start_tick: -1,
        gui_ticks: 0,
        gui_scaled_width: 0,
        durability_hud_requested: false,
    })
});

fn get_protect_color(g: i32, p: i32, e: i32, f: i32, a: i32) -> Color {
    let alpha = armor_effect_utils::get_effect_alpha(80, 0.65);
    let config = get_config();
    let options = config.get_options();
    if g > 0 {
        return armor_effect_utils::with_alpha(options.get_protection_color_generic(), alpha);
    }
    if p > 0 {
        return armor_effect_utils::with_alpha(options.get_protection_color_projectile(), alpha);
    }
    if e > 0 {
        return armor_effect_utils::with_alpha(options.get_protection_color_blast(), alpha);
    }
    if f > 0 {
        return armor_effect_utils::with_alpha(options.get_protection_color_fire(), alpha);
    }
    if a > 0 {
        return Color::rgba(255, 255, 255, alpha);
    }
    Color::WHITE
}

fn get_protect_color_arr(s: &[i32; 5]) -> Color {
    get_protect_color(s[0], s[1], s[2], s[3], s[4])
}

fn get_animated_uniform_color(base_color: Color) -> Color {
    armor_effect_utils::apply_effect_alpha(base_color, 80, 0.65)
}

fn get_thorn_color() -> Color {
    let config = get_config();
    if config.get_options().effect_thorn() == Animation::Static {
        return Color::WHITE;
    }
    let current_time = detail_armor_bar::get_ticks();
    let last_thorns = *LAST_THORNS.lock().unwrap();
    let time_since_last_hit = current_time - last_thorns;
    let total_duration: i64 = match config.get_options().effect_speed() {
        EffectSpeed::VerySlow => 20,
        EffectSpeed::Slow => 16,
        EffectSpeed::Fast => 8,
        EffectSpeed::VeryFast => 4,
        _ => 12,
    };
    let phase1_duration = total_duration / 2;
    let phase2_duration = phase1_duration + (total_duration / 4);
    if last_thorns == 0 || time_since_last_hit > total_duration {
        return Color::WHITE;
    }
    if time_since_last_hit < phase1_duration {
        Color::rgb(255, 0, 0)
    } else if time_since_last_hit < phase2_duration {
        Color::rgb(255, 60, 60)
    } else {
        Color::rgb(255, 150, 150)
    }
}

fn get_enchantments(equipment: &[Option<ItemStack>]) -> HashMap<String, LevelData> {
    let mut result: HashMap<String, LevelData> = HashMap::new();
    for item_stack in equipment.iter().flatten() {
        for (enchant_type, value) in mc::enchantments_for_crafting(Some(item_stack)) {
            let value = value as i32;
            let enchant_data = result.entry(enchant_type.clone()).or_default();
            enchant_data.count += 1;
            enchant_data.level += value;
            if enchant_type == "minecraft:thorns" {
                enchant_data.level += value - 1;
            }
        }
    }
    result
}

fn get_enchant_level(equipment: &[Option<ItemStack>], ty: &str) -> LevelData {
    get_enchantments(equipment).get(ty).copied().unwrap_or_default()
}

fn get_enchant_level_one(item: &ItemStack, ty: &str) -> LevelData {
    get_enchant_level(&[Some(item.clone())], ty)
}

fn get_armor_points(host: &dyn ClientHost, player: &Player) -> Vec<Tuple> {
    let config = get_config();
    let options = config.get_options();
    let mut armor_points: Vec<Tuple> = Vec::new();
    let mut item_points: Vec<Tuple> = Vec::new();
    let mut sum_armor = 0;
    let armor_bar_list = detail_armor_bar_api::get_armor_bar_list();
    let item_bar_list = detail_armor_bar_api::get_item_bar_list();
    // Stats from equipment.
    for slot in EquipmentSlot::ALL {
        let Some(item_stack) = player.get_item_by_slot(slot) else { continue };
        let item = mc::item_id(host, &item_stack);
        if mc::component(host, &item_stack, "minecraft:attribute_modifiers").is_some() {
            // Handle regular armor items (assign a type based on their material).
            let bar_data = if options.toggle_armor_types {
                armor_bar_list.get(&item).cloned().unwrap_or_else(|| custom_armor_bar::DEFAULT.clone())
            } else {
                custom_armor_bar::DEFAULT.clone()
            };
            let defense = armor_bar_utils::get_defense(host, &item_stack, slot);
            sum_armor += defense;
            for _ in 0..defense {
                armor_points.push((Some(item_stack.clone()), bar_data.clone()));
            }
        }
        // Special items (equippable with effects not described by the attribute system).
        if options.toggle_item_bar && item_bar_list.contains_key(&item) {
            // Only show items on the bar if they are unequippable or equipped to the correct slot.
            let equippable_slot = mc::component(host, &item_stack, "minecraft:equippable")
                .and_then(|t| mc::field(&t, "slot").and_then(mc::tag_str));
            if !(equippable_slot.is_none() || equippable_slot.as_deref() == Some(mc::slot_name(slot))) {
                continue;
            }
            let bar_data = item_bar_list[&item].clone();
            let pair: Tuple = (Some(item_stack.clone()), bar_data);
            if options.toggle_sort_special_item {
                item_points.push(pair.clone()); // left half
                item_points.push(pair); // right half
            } else {
                if armor_points.len() % 2 == 1 {
                    armor_points.push((None, custom_armor_bar::EMPTY.clone()));
                }
                armor_points.push(pair.clone()); // left half
                armor_points.push(pair); // right half
            }
        }
    }
    // Base stats.
    let base_armor = player.living.attribute_base(host, "minecraft:armor").unwrap_or(0.0).floor() as i32;
    sum_armor += base_armor;
    for _ in 0..base_armor {
        armor_points.push((None, custom_armor_bar::DEFAULT.clone()));
    }
    let unrepresented_armor = (player.armor_value - sum_armor).max(0);
    for _ in 0..unrepresented_armor {
        armor_points.push((None, custom_armor_bar::DEFAULT.clone()));
    }
    // Add items on second if that was the set option.
    if options.toggle_sort_special_item {
        if armor_points.len() % 2 == 1 {
            armor_points.push((None, custom_armor_bar::EMPTY.clone()));
        }
        armor_points.extend(item_points);
    }
    armor_points
}

const ARMOR_POINTS_PER_ROW: i32 = 20;
const ARMOR_SLOTS_PER_ROW: i32 = 10;
const ARMOR_ROW_HEIGHT: i32 = 10;

/// `Mth.ceil`.
fn ceil(v: f32) -> i32 {
    v.ceil() as i32
}

impl ArmorBarRenderer {
    #[allow(dead_code)]
    fn has_same_protection_enchantments(&self, equipment: &[Option<ItemStack>]) -> bool {
        if !get_config().get_options().toggle_uniform_color {
            return false;
        }
        let mut first_levels: Option<[i32; 5]> = None;
        for item in equipment.iter().flatten() {
            let levels = armor_effect_utils::get_protection_levels(Some(item));
            match first_levels {
                None => first_levels = Some(levels),
                Some(first) => {
                    if levels[0] != first[0] || levels[1] != first[1] || levels[2] != first[2] || levels[3] != first[3] {
                        return false;
                    }
                }
            }
        }
        first_levels.is_some()
    }

    fn get_rendered_armor_rows(&self, total_armor_point: i32, stack_armor_bars: bool) -> i32 {
        if total_armor_point <= 0 {
            return 0;
        }
        if stack_armor_bars { ceil(total_armor_point as f32 / ARMOR_POINTS_PER_ROW as f32) } else { 1 }
    }

    fn get_armor_row_start(&self, total_armor_point: i32, row_index: i32, stack_armor_bars: bool) -> i32 {
        let highest_row_start = 0.max(((total_armor_point.max(1) - 1) / ARMOR_POINTS_PER_ROW) * ARMOR_POINTS_PER_ROW);
        if !stack_armor_bars || total_armor_point <= ARMOR_POINTS_PER_ROW {
            return highest_row_start;
        }
        0.max(highest_row_start - (row_index * ARMOR_POINTS_PER_ROW))
    }

    fn get_armor_row_y(&self, base_y_pos: i32, row_index: i32) -> i32 {
        base_y_pos - (row_index * ARMOR_ROW_HEIGHT)
    }

    fn get_armor_slot_x(&self, screen_width: i32, slot_index: i32, inverse_slot_order: bool) -> i32 {
        if inverse_slot_order {
            return screen_width + (ARMOR_SLOTS_PER_ROW - 1 - slot_index) * 8;
        }
        screen_width + slot_index * 8
    }

    fn is_right_half(&self, second_point: bool, inverse_slot_order: bool) -> bool {
        second_point ^ inverse_slot_order
    }

    fn get_enchant_half(&self, second_point: bool, inverse_slot_order: bool) -> i32 {
        if self.is_right_half(second_point, inverse_slot_order) { 1 } else { 2 }
    }

    /// `render(context, player, y_base)`. `gui_ticks` is `hud.getGuiTicks()` and `gui_scaled_width`
    /// the window's GUI-scaled width, which the Java renderer reads from its fields.
    pub fn render(&mut self, host: &dyn ClientHost, context: &mut GuiGraphicsExtractor, player: &Player, y_base: i32, gui_ticks: i32, gui_scaled_width: i32) {
        self.gui_ticks = gui_ticks;
        self.gui_scaled_width = gui_scaled_width;
        self.durability_hud_requested = false;
        let config = get_config();
        let options = config.get_options();
        let armor_items = armor_bar_utils::get_armor_items(player);
        let generic = get_enchant_level(&armor_items, "minecraft:protection");
        let projectile = get_enchant_level(&armor_items, "minecraft:projectile_protection");
        let explosive = get_enchant_level(&armor_items, "minecraft:blast_protection");
        let fire = get_enchant_level(&armor_items, "minecraft:fire_protection");
        let mut protect_arr = [generic.level + generic.count, projectile.level, explosive.level, fire.level, 0];
        let armor_points = get_armor_points(host, player);
        let thorns = get_enchant_level(&armor_items, "minecraft:thorns");
        let total_armor_point = armor_points.len() as i32;
        let total_enchants: i32 = protect_arr.iter().sum();
        // Hide armor bar completely when no armor is worn to maintain vanilla parity.
        if total_armor_point == 0 && options.toggle_hide_bar_without_armor {
            return;
        }
        let screen_width = gui_scaled_width / 2 - 91 + options.armor_bar_offset_x;
        let base_y_pos = y_base + options.armor_bar_offset_y;
        let stack_armor_bars = options.toggle_stack_armor_bars && total_armor_point > ARMOR_POINTS_PER_ROW;
        let total_armor_rows = if total_armor_point > 0 { ceil(total_armor_point as f32 / ARMOR_POINTS_PER_ROW as f32) } else { 0 };
        let rendered_armor_rows = self.get_rendered_armor_rows(total_armor_point, stack_armor_bars);
        let overflow_row_count = 0.max(total_armor_rows - 1);
        let inverse = options.toggle_inverse_slot;
        let empty = custom_armor_bar::EMPTY.clone();
        let default = custom_armor_bar::DEFAULT.clone();

        // Render empty armor bar if no armor is worn but toggleEmptyBar is true.
        if total_armor_point == 0 && options.toggle_empty_bar {
            for count in 0..ARMOR_SLOTS_PER_ROW {
                let x_pos = self.get_armor_slot_x(screen_width, count, inverse);
                empty.draw(None, context, x_pos, base_y_pos, false, false);
            }
        }

        // Default.
        if total_armor_point > 0 {
            for row_index in 0..rendered_armor_rows {
                let row_start = self.get_armor_row_start(total_armor_point, row_index, stack_armor_bars);
                let row_end = total_armor_point.min(row_start + ARMOR_POINTS_PER_ROW);
                let row_y_pos = self.get_armor_row_y(base_y_pos, row_index);
                for count in 0..ARMOR_SLOTS_PER_ROW {
                    let x_pos = self.get_armor_slot_x(screen_width, count, inverse);
                    let armor_index = row_start + count * 2;
                    let next_armor_index = armor_index + 1;
                    if next_armor_index < row_end {
                        let am1 = &armor_points[armor_index as usize];
                        let am2 = &armor_points[next_armor_index as usize];
                        if Arc::ptr_eq(&am1.1, &am2.1) {
                            am1.1.draw(am1.0.as_ref(), context, x_pos, row_y_pos, false, false);
                        } else {
                            am2.1.draw(am2.0.as_ref(), context, x_pos, row_y_pos, true, self.is_right_half(true, inverse));
                            am1.1.draw(am1.0.as_ref(), context, x_pos, row_y_pos, true, self.is_right_half(false, inverse));
                        }
                        if options.toggle_mending && (self.has_mending_enchant(am1.0.as_ref()) || self.has_mending_enchant(am2.0.as_ref())) {
                            self.draw_sparkle_overlay(context, x_pos, row_y_pos);
                        }
                    } else if armor_index < row_end {
                        empty.draw(None, context, x_pos, row_y_pos, false, false);
                        let am = &armor_points[armor_index as usize];
                        am.1.draw(am.0.as_ref(), context, x_pos, row_y_pos, true, self.is_right_half(false, inverse));
                        if options.toggle_mending && self.has_mending_enchant(am.0.as_ref()) {
                            self.draw_sparkle_overlay(context, x_pos, row_y_pos);
                        }
                    } else {
                        empty.draw(None, context, x_pos, row_y_pos, false, false);
                    }
                }
            }
            if !stack_armor_bars && overflow_row_count > 0 {
                for i in 0..overflow_row_count {
                    let overflow_x_pos = if options.toggle_inverse_overflow_icon {
                        screen_width + 79 + ((overflow_row_count - i) * 3)
                    } else {
                        screen_width - 7 - ((overflow_row_count - i) * 3)
                    };
                    default.draw(None, context, overflow_x_pos, base_y_pos, false, false);
                }
            }
        }

        // Armor Trim Overlay.
        if options.toggle_armor_trims && total_armor_point > 0 {
            for row_index in 0..rendered_armor_rows {
                let row_start = self.get_armor_row_start(total_armor_point, row_index, stack_armor_bars);
                let row_end = total_armor_point.min(row_start + ARMOR_POINTS_PER_ROW);
                let row_y_pos = self.get_armor_row_y(base_y_pos, row_index);
                for count in 0..ARMOR_SLOTS_PER_ROW {
                    let x_pos = self.get_armor_slot_x(screen_width, count, inverse);
                    let armor_index = row_start + count * 2;
                    let next_armor_index = armor_index + 1;
                    let has_first_point = armor_index < row_end;
                    let has_second_point = next_armor_index < row_end;
                    if has_first_point || has_second_point {
                        let mut first_trim_material = None;
                        let mut second_trim_material = None;
                        if has_first_point {
                            first_trim_material = armor_trim_handler::get_trim_material(armor_points[armor_index as usize].0.as_ref());
                        }
                        if has_second_point {
                            second_trim_material = armor_trim_handler::get_trim_material(armor_points[next_armor_index as usize].0.as_ref());
                        }
                        match (first_trim_material, second_trim_material) {
                            (Some(first), Some(second)) => {
                                if first == second {
                                    self.draw_trim_overlay(context, x_pos, row_y_pos, first, false, false);
                                } else {
                                    self.draw_trim_overlay(context, x_pos, row_y_pos, first, true, self.is_right_half(false, inverse));
                                    self.draw_trim_overlay(context, x_pos, row_y_pos, second, true, self.is_right_half(true, inverse));
                                }
                            }
                            (Some(first), None) => {
                                self.draw_trim_overlay(context, x_pos, row_y_pos, first, true, self.is_right_half(false, inverse));
                            }
                            (None, Some(second)) => {
                                self.draw_trim_overlay(context, x_pos, row_y_pos, second, true, self.is_right_half(true, inverse));
                            }
                            (None, None) => {}
                        }
                    }
                }
            }
        }

        // Durability HUD - shows armor icons with durability percentages in bottom left corner.
        if options.toggle_durability_overlay {
            self.render_durability_hud_requested();
        }

        // Mending Color.
        if options.toggle_mending && total_armor_point != 0 {
            let mending_time = detail_armor_bar::get_ticks() - *LAST_MENDING.lock().unwrap();
            let mending_speed = 3;
            if mending_time < (mending_speed * 4) && mending_time % (mending_speed * 2) < mending_speed {
                for row_index in 0..rendered_armor_rows {
                    let row_start = self.get_armor_row_start(total_armor_point, row_index, stack_armor_bars);
                    let row_end = total_armor_point.min(row_start + ARMOR_POINTS_PER_ROW);
                    let row_y_pos = self.get_armor_row_y(base_y_pos, row_index);
                    for count in 0..ARMOR_SLOTS_PER_ROW {
                        let x_pos = self.get_armor_slot_x(screen_width, count, inverse);
                        let armor_index = row_start + count * 2;
                        if armor_index >= row_end {
                            if options.toggle_empty_bar {
                                default.draw_out_line(None, context, x_pos, row_y_pos, false, false, Color::WHITE);
                            }
                        } else {
                            let am = &armor_points[armor_index as usize];
                            am.1.draw_out_line(am.0.as_ref(), context, x_pos, row_y_pos, false, false, Color::WHITE);
                        }
                    }
                }
            }
        }

        let protection_animation_available = options.toggle_enchants && total_enchants > 0 && total_armor_point > 0;
        // Repeat alerts ON  -> continuous pulsing while any item is at a threshold.
        // Repeat alerts OFF -> single-shot flash driven by the event queue (once per crossing).
        let durability_visual_applicable =
            options.toggle_durability_visual_effect && total_armor_point > 0 && self.has_any_item_at_threshold(host, &armor_points);
        let mut durability_notification_alpha = -1;
        if durability_visual_applicable && options.toggle_repeated_durability_notifications {
            // Continuous mode: drain queue (irrelevant here), pulse freely on the clock.
            while durability_notification_handler::poll_visual_warning().is_some() {}
            let speed = armor_effect_utils::get_animation_speed();
            durability_notification_alpha = armor_effect_utils::get_pulsing_alpha(detail_armor_bar::get_ticks(), speed, 0.85, false);
        } else if options.toggle_durability_visual_effect {
            // Single-shot mode: event queue drives the animation.
            self.update_durability_animation_queue(total_armor_point != 0, protection_animation_available);
            durability_notification_alpha = self.get_active_durability_notification_alpha();
        } else {
            // Visual effects off: just drain the queue so it doesn't back up.
            while durability_notification_handler::poll_visual_warning().is_some() {}
        }
        // Only suppress protection when durability is actually visible (alpha > 0).
        let durability_notification_active = durability_notification_alpha > 0;

        // Armor Enchantments.
        if !durability_notification_active && protection_animation_available {
            if options.toggle_align_enchantments {
                // New behavior - align with armor points.
                let use_uniform_color = options.toggle_uniform_color;
                let base_uniform_color = if use_uniform_color { Some(options.get_uniform_color()) } else { None };
                let animated_uniform_color = base_uniform_color.map(get_animated_uniform_color);
                for row_index in 0..rendered_armor_rows {
                    let row_start = self.get_armor_row_start(total_armor_point, row_index, stack_armor_bars);
                    let row_end = total_armor_point.min(row_start + ARMOR_POINTS_PER_ROW);
                    let row_y_pos = self.get_armor_row_y(base_y_pos, row_index);
                    let displayed_armor_icons = ARMOR_SLOTS_PER_ROW.min(((row_end - row_start) as f64 / 2.0).ceil() as i32);
                    for count in 0..displayed_armor_icons {
                        let x_pos = self.get_armor_slot_x(screen_width, count, inverse);
                        let armor_index = row_start + count * 2;
                        let next_armor_index = armor_index + 1;
                        let has_first_point = armor_index < row_end;
                        let has_second_point = next_armor_index < row_end;
                        if !(has_first_point || has_second_point) {
                            continue;
                        }
                        if use_uniform_color {
                            let color = animated_uniform_color.unwrap();
                            if has_first_point && has_second_point {
                                self.draw_enchant_texture(context, x_pos, row_y_pos, color, 0);
                            } else if has_first_point {
                                self.draw_enchant_texture(context, x_pos, row_y_pos, color, self.get_enchant_half(false, inverse));
                            } else if has_second_point {
                                self.draw_enchant_texture(context, x_pos, row_y_pos, color, self.get_enchant_half(true, inverse));
                            }
                            continue;
                        }
                        let levels = |item: &ItemStack| -> [i32; 5] {
                            [
                                get_enchant_level_one(item, "minecraft:protection").level,
                                get_enchant_level_one(item, "minecraft:projectile_protection").level,
                                get_enchant_level_one(item, "minecraft:blast_protection").level,
                                get_enchant_level_one(item, "minecraft:fire_protection").level,
                                0,
                            ]
                        };
                        let same = |a: &[i32; 5], b: &[i32; 5]| a[0] == b[0] && a[1] == b[1] && a[2] == b[2] && a[3] == b[3];
                        if has_first_point {
                            if let Some(armor_item) = armor_points[armor_index as usize].0.as_ref() {
                                let armor_protect_arr = levels(armor_item);
                                if armor_protect_arr.iter().sum::<i32>() > 0 {
                                    if has_second_point {
                                        if let Some(next_armor_item) = armor_points[next_armor_index as usize].0.as_ref() {
                                            let next = levels(next_armor_item);
                                            if same(&armor_protect_arr, &next) {
                                                self.draw_enchant_texture(context, x_pos, row_y_pos, get_protect_color_arr(&armor_protect_arr), 0);
                                            } else {
                                                self.draw_enchant_texture(context, x_pos, row_y_pos, get_protect_color_arr(&armor_protect_arr), self.get_enchant_half(false, inverse));
                                            }
                                        } else {
                                            self.draw_enchant_texture(context, x_pos, row_y_pos, get_protect_color_arr(&armor_protect_arr), self.get_enchant_half(false, inverse));
                                        }
                                    } else {
                                        self.draw_enchant_texture(context, x_pos, row_y_pos, get_protect_color_arr(&armor_protect_arr), self.get_enchant_half(false, inverse));
                                    }
                                }
                            }
                        }
                        if has_second_point {
                            if let Some(next_armor_item) = armor_points[next_armor_index as usize].0.as_ref() {
                                let next_protect_arr = levels(next_armor_item);
                                if next_protect_arr.iter().sum::<i32>() > 0 {
                                    if has_first_point {
                                        if let Some(armor_item) = armor_points[armor_index as usize].0.as_ref() {
                                            let armor = levels(armor_item);
                                            if !same(&armor, &next_protect_arr) {
                                                self.draw_enchant_texture(context, x_pos, row_y_pos, get_protect_color_arr(&next_protect_arr), self.get_enchant_half(true, inverse));
                                            }
                                        }
                                    } else {
                                        self.draw_enchant_texture(context, x_pos, row_y_pos, get_protect_color_arr(&next_protect_arr), self.get_enchant_half(true, inverse));
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                // Original behavior - based on enchantment levels.
                let max_slots = if stack_armor_bars { rendered_armor_rows * ARMOR_SLOTS_PER_ROW } else { ARMOR_SLOTS_PER_ROW };
                let mut count = 0;
                while count * 2 + 1 <= total_enchants {
                    if count >= max_slots {
                        break;
                    }
                    let row_index = if stack_armor_bars { count / ARMOR_SLOTS_PER_ROW } else { 0 };
                    let slot_index = count % ARMOR_SLOTS_PER_ROW;
                    let x_pos = self.get_armor_slot_x(screen_width, slot_index, inverse);
                    let row_y_pos = self.get_armor_row_y(base_y_pos, row_index);
                    if count * 2 + 1 < total_enchants {
                        let mut min: i32 = -1;
                        let mut max: i32 = -1;
                        for pw in 0..5 {
                            if min == -1 && protect_arr[pw] > 1 {
                                min = pw as i32;
                                break;
                            } else if min == -1 && protect_arr[pw] == 1 {
                                min = pw as i32;
                            } else if min != -1 && max == -1 && protect_arr[pw] >= 1 {
                                max = pw as i32;
                            }
                        }
                        if min != -1 && max != -1 {
                            self.draw_enchant_texture(context, x_pos, row_y_pos, get_protect_color_arr(&protect_arr), self.get_enchant_half(false, inverse));
                            protect_arr[min as usize] = 0;
                            self.draw_enchant_texture(context, x_pos, row_y_pos, get_protect_color_arr(&protect_arr), self.get_enchant_half(true, inverse));
                            protect_arr[max as usize] -= 1;
                        } else {
                            self.draw_enchant_texture(context, x_pos, row_y_pos, get_protect_color_arr(&protect_arr), 0);
                            // `protectArr[min] -= 2` (min is never -1 here: total_enchants > count * 2 + 1).
                            protect_arr[min.max(0) as usize] -= 2;
                        }
                    }
                    if count * 2 + 1 == total_enchants {
                        self.draw_enchant_texture(context, x_pos, row_y_pos, get_protect_color_arr(&protect_arr), self.get_enchant_half(false, inverse));
                    }
                    count += 1;
                }
            }
        }

        // Thorns Check.
        if options.toggle_thorns && thorns.level > 0 && total_armor_point > 0 {
            let thorns_color = get_thorn_color();
            let bar = gui_armor_bar();
            if options.toggle_align_enchantments {
                // New behavior - align thorns with armor points.
                for row_index in 0..rendered_armor_rows {
                    let row_start = self.get_armor_row_start(total_armor_point, row_index, stack_armor_bars);
                    let row_end = total_armor_point.min(row_start + ARMOR_POINTS_PER_ROW);
                    let row_y_pos = self.get_armor_row_y(base_y_pos, row_index);
                    let displayed_armor_icons = ARMOR_SLOTS_PER_ROW.min(((row_end - row_start) as f64 / 2.0).ceil() as i32);
                    for count in 0..displayed_armor_icons {
                        let x_pos = self.get_armor_slot_x(screen_width, count, inverse);
                        let armor_index = row_start + count * 2;
                        let next_armor_index = armor_index + 1;
                        let has_first_point = armor_index < row_end;
                        let has_second_point = next_armor_index < row_end;
                        if has_first_point || has_second_point {
                            let mut first_has_thorns = false;
                            let mut second_has_thorns = false;
                            if has_first_point {
                                if let Some(armor_item) = armor_points[armor_index as usize].0.as_ref() {
                                    first_has_thorns = get_enchant_level_one(armor_item, "minecraft:thorns").level > 0;
                                }
                            }
                            if has_second_point {
                                if let Some(next_armor_item) = armor_points[next_armor_index as usize].0.as_ref() {
                                    second_has_thorns = get_enchant_level_one(next_armor_item, "minecraft:thorns").level > 0;
                                }
                            }
                            if first_has_thorns && second_has_thorns {
                                in_game_drawer::draw_texture(&bar, context, x_pos, row_y_pos, 36, 18, thorns_color, false);
                            } else if first_has_thorns {
                                in_game_drawer::draw_texture(&bar, context, x_pos, row_y_pos, 27, 18, thorns_color, self.is_right_half(false, inverse));
                            } else if second_has_thorns {
                                in_game_drawer::draw_texture(&bar, context, x_pos, row_y_pos, 27, 18, thorns_color, self.is_right_half(true, inverse));
                            }
                        }
                    }
                }
            } else {
                // Original behavior - based on total thorns level.
                let max_slots = if stack_armor_bars { rendered_armor_rows * ARMOR_SLOTS_PER_ROW } else { ARMOR_SLOTS_PER_ROW };
                for count in 0..max_slots {
                    if count * 2 + 1 > thorns.level {
                        break;
                    }
                    let row_index = if stack_armor_bars { count / ARMOR_SLOTS_PER_ROW } else { 0 };
                    let slot_index = count % ARMOR_SLOTS_PER_ROW;
                    let x_pos = self.get_armor_slot_x(screen_width, slot_index, inverse);
                    let row_y_pos = self.get_armor_row_y(base_y_pos, row_index);
                    if count * 2 + 1 < thorns.level {
                        in_game_drawer::draw_texture(&bar, context, x_pos, row_y_pos, 36, 18, thorns_color, false);
                    }
                    if count * 2 + 1 == thorns.level {
                        in_game_drawer::draw_texture(&bar, context, x_pos, row_y_pos, 27, 18, thorns_color, self.is_right_half(false, inverse));
                    }
                }
            }
        }

        if durability_notification_active {
            self.draw_durability_notification_effect(
                host,
                context,
                &armor_points,
                screen_width,
                base_y_pos,
                rendered_armor_rows,
                total_armor_point,
                stack_armor_bars,
                durability_notification_alpha,
            );
        }
    }

    fn update_durability_animation_queue(&mut self, has_armor_bar: bool, protection_animation_available: bool) {
        let config = get_config();
        let options = config.get_options();
        if !has_armor_bar || !options.toggle_durability_notifications || !options.toggle_durability_visual_effect {
            self.reset_durability_animation_queue();
            return;
        }
        let current_tick = detail_armor_bar::get_ticks();
        let animation_duration = self.get_durability_animation_duration();
        if self.active_durability_start_tick >= 0 && current_tick - self.active_durability_start_tick >= animation_duration {
            if protection_animation_available {
                self.next_durability_can_start_tick = current_tick + animation_duration;
            }
            self.active_durability_start_tick = -1;
        }
        // Consume all pending visual warnings; any new one marks a flash as pending.
        while durability_notification_handler::poll_visual_warning().is_some() {
            self.pending_durability_flash = true;
        }
        if self.active_durability_start_tick < 0 && self.pending_durability_flash && self.can_start_durability_animation(protection_animation_available) {
            self.active_durability_start_tick = current_tick;
            self.pending_durability_flash = false;
        }
    }

    fn can_start_durability_animation(&self, protection_animation_available: bool) -> bool {
        if !protection_animation_available {
            return true;
        }
        let current_tick = detail_armor_bar::get_ticks();
        if self.next_durability_can_start_tick > 0 && current_tick < self.next_durability_can_start_tick {
            return false;
        }
        match get_config().get_options().effect_type() {
            ProtectionEffect::Outline => armor_effect_utils::get_effect_alpha(80, 0.65) == 0,
            ProtectionEffect::Aura => !self.is_aura_protection_frame_visible(),
            ProtectionEffect::Static | ProtectionEffect::None => true,
        }
    }

    fn is_aura_protection_frame_visible(&self) -> bool {
        let speed_factor = armor_effect_utils::get_animation_speed_multiplier();
        let tick_divisor = 1.max(armor_effect_utils::java_round(3.0 / speed_factor));
        let frame = (self.gui_ticks / tick_divisor) % 36;
        frame < 12
    }

    fn get_durability_animation_duration(&self) -> i64 {
        armor_effect_utils::get_animation_speed() as i64 * 2
    }

    fn get_active_durability_notification_alpha(&mut self) -> i32 {
        if self.active_durability_start_tick < 0 {
            return -1;
        }
        let elapsed = detail_armor_bar::get_ticks() - self.active_durability_start_tick;
        if elapsed < 0 || elapsed >= self.get_durability_animation_duration() {
            self.active_durability_start_tick = -1;
            return -1;
        }
        let speed = armor_effect_utils::get_animation_speed();
        armor_effect_utils::get_pulsing_alpha(elapsed, speed, 0.85, true)
    }

    fn reset_durability_animation_queue(&mut self) {
        self.pending_durability_flash = false;
        self.active_durability_start_tick = -1;
        self.next_durability_can_start_tick = -1;
        // Drain stale warnings so they don't fire after re-enable.
        while durability_notification_handler::poll_visual_warning().is_some() {}
    }

    #[allow(dead_code)]
    fn clear_active_durability_animation(&mut self) {
        self.active_durability_start_tick = -1;
    }

    fn has_any_item_at_threshold(&self, host: &dyn ClientHost, armor_points: &[Tuple]) -> bool {
        armor_points.iter().any(|tuple| self.get_item_durability_threshold(host, tuple.0.as_ref()).is_some())
    }

    fn get_item_durability_threshold(&self, host: &dyn ClientHost, item: Option<&ItemStack>) -> Option<DurabilityThreshold> {
        let item = item?;
        let max_damage = mc::max_damage(host, item);
        if max_damage <= 0 {
            return None;
        }
        let pct = (1.0 - mc::damage_value(item) as f32 / max_damage as f32) * 100.0;
        let config = get_config();
        let options = config.get_options();
        let mut result = None;
        for t in DurabilityThreshold::VALUES {
            let enabled = match t {
                DurabilityThreshold::Half => options.toggle_threshold50,
                DurabilityThreshold::Quarter => options.toggle_threshold25,
                DurabilityThreshold::Low => options.toggle_threshold10,
                DurabilityThreshold::Critical => options.toggle_threshold5,
            };
            if enabled && pct <= t.get_percentage() as f32 {
                result = Some(t);
            }
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_durability_notification_effect(
        &self,
        host: &dyn ClientHost,
        context: &mut GuiGraphicsExtractor,
        armor_points: &[Tuple],
        screen_width: i32,
        base_y_pos: i32,
        rendered_armor_rows: i32,
        total_armor_point: i32,
        stack_armor_bars: bool,
        notification_alpha: i32,
    ) {
        let inverse = get_config().get_options().toggle_inverse_slot;
        for row_index in 0..rendered_armor_rows {
            let row_start = self.get_armor_row_start(total_armor_point, row_index, stack_armor_bars);
            let row_end = total_armor_point.min(row_start + ARMOR_POINTS_PER_ROW);
            let row_y_pos = self.get_armor_row_y(base_y_pos, row_index);
            let max_slots = ARMOR_SLOTS_PER_ROW.min(((row_end - row_start) as f64 / 2.0).ceil() as i32);
            for count in 0..max_slots {
                let x_pos = self.get_armor_slot_x(screen_width, count, inverse);
                let armor_index = row_start + count * 2;
                let next_armor_index = armor_index + 1;
                let has_first = armor_index < row_end;
                let has_second = next_armor_index < row_end;
                let first_threshold = if has_first { self.get_item_durability_threshold(host, armor_points[armor_index as usize].0.as_ref()) } else { None };
                let second_threshold = if has_second { self.get_item_durability_threshold(host, armor_points[next_armor_index as usize].0.as_ref()) } else { None };
                if first_threshold.is_none() && second_threshold.is_none() {
                    continue;
                }
                let first_color = first_threshold.map(|t| t.get_color_with_alpha(notification_alpha));
                let second_color = second_threshold.map(|t| t.get_color_with_alpha(notification_alpha));
                let first = armor_points.get(armor_index as usize);
                let second = armor_points.get(next_armor_index as usize);
                match (first_threshold, second_threshold) {
                    (Some(a), Some(b)) if a == b => {
                        let f = first.unwrap();
                        f.1.draw_out_line(f.0.as_ref(), context, x_pos, row_y_pos, false, false, first_color.unwrap());
                    }
                    (Some(_), Some(_)) => {
                        let f = first.unwrap();
                        f.1.draw_out_line(f.0.as_ref(), context, x_pos, row_y_pos, true, self.is_right_half(false, inverse), first_color.unwrap());
                        let s = second.unwrap();
                        s.1.draw_out_line(s.0.as_ref(), context, x_pos, row_y_pos, true, self.is_right_half(true, inverse), second_color.unwrap());
                    }
                    (Some(_), None) => {
                        let f = first.unwrap();
                        f.1.draw_out_line(f.0.as_ref(), context, x_pos, row_y_pos, true, self.is_right_half(false, inverse), first_color.unwrap());
                    }
                    (None, _) => {
                        let s = second.unwrap();
                        s.1.draw_out_line(s.0.as_ref(), context, x_pos, row_y_pos, true, self.is_right_half(true, inverse), second_color.unwrap());
                    }
                }
            }
        }
    }

    fn draw_enchant_texture(&self, context: &mut GuiGraphicsExtractor, x: i32, y: i32, color: Color, half: i32) {
        let mut u = 0;
        let mut v = 0;
        // Calculate animation speed factor based on the config.
        let speed_factor = armor_effect_utils::get_animation_speed_multiplier();
        let tick_divisor = 1.max(armor_effect_utils::java_round(3.0 / speed_factor));
        let t = (self.gui_ticks / tick_divisor) % 36;
        match get_config().get_options().effect_type() {
            ProtectionEffect::Aura => {
                if t < 12 {
                    u = (t % 12) * 9;
                    v = 27 + (half * 9);
                }
            }
            ProtectionEffect::Outline => u = 9 + (half * 9),
            ProtectionEffect::Static => u = 9 + (half * 9),
            ProtectionEffect::None => return,
        }
        in_game_drawer::draw_texture(&gui_armor_bar(), context, x, y, u, v, color, false);
    }

    /// Returns true if the item has the mending enchantment.
    fn has_mending_enchant(&self, stack: Option<&ItemStack>) -> bool {
        match stack {
            None => false,
            Some(stack) => get_enchant_level_one(stack, "minecraft:mending").level > 0,
        }
    }

    /// Draws a sparkle overlay at the given position.
    fn draw_sparkle_overlay(&self, context: &mut GuiGraphicsExtractor, x: i32, y: i32) {
        let current_ticks = detail_armor_bar::get_ticks();
        let fast_animation_speed = armor_effect_utils::get_animation_speed() as f64 / 2.5;
        // Star 1: Top-left area, slower animation.
        let star1_cycle = ((current_ticks as f64 / fast_animation_speed) % 12.0) as i32;
        if star1_cycle < 6 {
            self.draw_star(context, x + 1, y + 1, star1_cycle % 3);
        }
        // Star 2: Center-right area, medium speed (offset by 4 ticks).
        let star2_cycle = (((current_ticks + 4) as f64 / (fast_animation_speed * 0.8)) % 12.0) as i32;
        if star2_cycle < 6 {
            self.draw_star(context, x + 6, y + 3, star2_cycle % 3);
        }
        // Star 3: Bottom-left area, faster animation (offset by 8 ticks).
        let star3_cycle = (((current_ticks + 8) as f64 / (fast_animation_speed * 0.6)) % 12.0) as i32;
        if star3_cycle < 6 {
            self.draw_star(context, x + 2, y + 6, star3_cycle % 3);
        }
    }

    fn draw_star(&self, context: &mut GuiGraphicsExtractor, x: i32, y: i32, frame: i32) {
        let alpha: u32 = match frame {
            0 => 100,
            1 => 200,
            _ => 255,
        };
        let color = (alpha << 24) | 0xFFFFFF;
        let mut fill = |x0: i32, y0: i32, x1: i32, y1: i32| context.push(mod_api::GuiDraw::Fill { x0, y0, x1, y1, color });
        // Center pixel.
        fill(x + 1, y + 1, x + 2, y + 2);
        // Cross pattern.
        fill(x + 1, y, x + 2, y + 1); // Top
        fill(x + 1, y + 2, x + 2, y + 3); // Bottom
        fill(x, y + 1, x + 1, y + 2); // Left
        fill(x + 2, y + 1, x + 3, y + 2); // Right
    }

    /// Draws the armor trim overlay on an armor bar icon (`armor_trim.png` is 18 x 18: full at
    /// (0, 0), half at (9, 0)).
    fn draw_trim_overlay(&self, context: &mut GuiGraphicsExtractor, x: i32, y: i32, material: TrimMaterial, is_half: bool, is_mirror: bool) {
        let u = if is_half { 9 } else { 0 };
        let v = 0;
        let texture_id = armor_trim_handler::get_colored_texture(material);
        in_game_drawer::draw_texture_tex(&texture_id, context, x, y, u, v, 18, 18, Color::WHITE, is_mirror);
    }

    /// `renderDurabilityHUD` was reached: `context.item(stack, …)` draws any stack, which
    /// Horizon's row draw list cannot (its `Item` draws only hotbar slots), so the HUD is drawn
    /// right after the rows through a `DrawContext` (`render_durability_hud`).
    fn render_durability_hud_requested(&mut self) {
        self.durability_hud_requested = true;
    }

    /// `renderDurabilityHUD(context, player)`.
    pub fn render_durability_hud(&self, host: &dyn ClientHost, context: &mut dyn DrawContext, player: &Player) {
        let [w, h] = context.size();
        let (screen_width, screen_height) = (w as i32, h as i32);
        let config = get_config();
        let options = config.get_options();
        let scale = options.durability_hud_scale;
        let position = options.durability_hud_position();
        let padding = 5;
        let hud_width = (50.0 * scale) as i32;
        let (mut base_x, mut base_y, render_upward) = match position {
            HudPosition::TopLeft => (padding, padding, false),
            HudPosition::TopRight => (screen_width - hud_width - padding, padding, false),
            HudPosition::BottomRight => (screen_width - hud_width - padding, screen_height - padding, true),
            HudPosition::BottomLeft => (padding, screen_height - padding, true),
        };
        base_x += options.durability_hud_offset_x;
        base_y += options.durability_hud_offset_y;
        let mut y_offset = 0;
        let armor_slots = [EquipmentSlot::Feet, EquipmentSlot::Legs, EquipmentSlot::Chest, EquipmentSlot::Head];
        let icon_size = 16;
        let gap = (4.0 * scale) as i32;
        let spacing = icon_size + gap;
        let text_x_offset = icon_size + 4;
        let text_y_offset = 4;
        for slot in armor_slots {
            let Some(item_stack) = player.get_item_by_slot(slot) else { continue };
            let max_damage = mc::max_damage(host, &item_stack);
            if max_damage <= 0 {
                continue;
            }
            let durability_percent = 1.0 - mc::damage_value(&item_stack) as f32 / max_damage as f32;
            let percentage = armor_effect_utils::java_round(durability_percent * 100.0);
            if render_upward {
                y_offset -= spacing;
            }
            let x_pos = base_x;
            let y_pos = base_y + y_offset;
            context.item_stack(&item_stack, [x_pos as f32, y_pos as f32], 16.0);
            let text_color = self.get_durability_color(durability_percent);
            let text = format!("{percentage}%");
            context.text(&text, [(x_pos + text_x_offset) as f32, (y_pos + text_y_offset) as f32], text_color, true);
            if !render_upward {
                y_offset += spacing;
            }
        }
    }

    /// White (100%) -> Yellow (50%) -> Red (0%).
    fn get_durability_color(&self, durability_percent: f32) -> u32 {
        let (red, green, blue);
        if durability_percent > 0.5 {
            let t = (durability_percent - 0.5) * 2.0;
            red = 255;
            green = 255;
            blue = (255.0 * t) as i32;
        } else {
            let t = durability_percent * 2.0;
            red = 255;
            green = (255.0 * t) as i32;
            blue = 0;
        }
        ((255u32 << 24) | ((red as u32) << 16) | ((green as u32) << 8) | blue as u32) as u32
    }
}
