//! `com.redlimerl.detailab.api.render.CustomArmorBar`.

use std::sync::{Arc, LazyLock};

use mod_api::ItemStack;

use super::armor_bar_render_manager::ArmorBarRenderManager;
use super::bar_render_manager::BarRenderManager;
use super::texture_offset::TextureOffset;
use crate::detail_armor_bar;
use crate::java_awt_color::Color;
use crate::render::in_game_drawer::{self, GuiGraphicsExtractor};

/// `Function<ItemStack, ? extends BarRenderManager>`; `None` is `ItemStack.EMPTY`.
pub type Predicate = dyn Fn(Option<&ItemStack>) -> Box<dyn BarRenderManager> + Send + Sync;

pub struct CustomArmorBar {
    predicate: Box<Predicate>,
}

/// `CustomArmorBar.DEFAULT`.
pub static DEFAULT: LazyLock<Arc<CustomArmorBar>> = LazyLock::new(|| {
    Arc::new(CustomArmorBar::new(Box::new(|_| {
        Box::new(ArmorBarRenderManager::new(
            detail_armor_bar::gui_armor_bar(),
            128,
            128,
            TextureOffset::new(63, 9 + detail_armor_bar::is_vanilla_texture()),
            TextureOffset::new(54, 9 + detail_armor_bar::is_vanilla_texture()),
            TextureOffset::new(9, 0),
            TextureOffset::new(27, 0),
        ))
    })))
});

/// `CustomArmorBar.EMPTY`.
pub static EMPTY: LazyLock<Arc<CustomArmorBar>> = LazyLock::new(|| {
    Arc::new(CustomArmorBar::new(Box::new(|_| {
        if detail_armor_bar::get_config().get_options().toggle_empty_bar {
            Box::new(ArmorBarRenderManager::new(
                detail_armor_bar::gui_armor_bar(),
                128,
                128,
                TextureOffset::new(45, 0),
                TextureOffset::new(45, 0),
                TextureOffset::new(9, 0),
                TextureOffset::new(27, 0),
            ))
        } else {
            Box::new(ArmorBarRenderManager::new(
                detail_armor_bar::gui_armor_bar(),
                128,
                128,
                TextureOffset::new(0, 0),
                TextureOffset::new(0, 0),
                TextureOffset::new(0, 0),
                TextureOffset::new(0, 0),
            ))
        }
    })))
});

impl CustomArmorBar {
    pub fn new(predicate: Box<Predicate>) -> Self {
        Self { predicate }
    }

    pub fn draw(&self, item_stack: Option<&ItemStack>, context: &mut GuiGraphicsExtractor, x_pos: i32, y_pos: i32, is_half: bool, is_mirror: bool) {
        let render_info = (self.predicate)(item_stack);
        if render_info.is_hidden() {
            return;
        }
        let texture_info = if is_half { render_info.get_texture_half() } else { render_info.get_texture_full() };
        if is_half {
            in_game_drawer::draw_texture_tex(&texture_info.location, context, x_pos, y_pos, texture_info.offset.x, texture_info.offset.y,
                texture_info.width, texture_info.height, render_info.get_color(), is_mirror);
        } else {
            in_game_drawer::draw_texture_tex(&texture_info.location, context, x_pos, y_pos, texture_info.offset.x, texture_info.offset.y,
                texture_info.width, texture_info.height, render_info.get_color(), false);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_out_line(&self, item_stack: Option<&ItemStack>, context: &mut GuiGraphicsExtractor, x_pos: i32, y_pos: i32, is_half: bool, is_mirror: bool, color: Color) {
        let render_info = (self.predicate)(item_stack);
        if render_info.is_hidden() {
            return;
        }
        let texture_info = if is_half { render_info.get_texture_outline_half() } else { render_info.get_texture_outline() };
        let offset = texture_info.offset;
        if is_half {
            if render_info.is_item_bar_render_manager() {
                in_game_drawer::draw_texture_float(&texture_info.location, context, x_pos + 4, y_pos, (offset.x + 4) as f32, offset.y as f32, 5, 9,
                    texture_info.width, texture_info.height, color, false);
            } else {
                in_game_drawer::draw_texture_tex(&texture_info.location, context, x_pos, y_pos, offset.x, offset.y,
                    texture_info.width, texture_info.height, color, is_mirror);
            }
        } else {
            in_game_drawer::draw_texture_tex(&texture_info.location, context, x_pos, y_pos, offset.x, offset.y,
                texture_info.width, texture_info.height, color, false);
        }
    }
}
