//! `com.redlimerl.detailab.api.render.ItemBarRenderManager`.

use mod_api::serde_json::Value;
use mod_api::Identifier;

use super::bar_render_manager::{BarRenderManager, Texture};
use super::texture_offset::TextureOffset;
use crate::data::armor_bar_codecs;
use crate::java_awt_color::Color;

#[derive(Clone)]
pub struct ItemBarRenderManager {
    texture_full: Texture,
    texture_outline: Texture,
    color: Color,
    is_shown: bool,
}

impl ItemBarRenderManager {
    pub fn new(
        texture: Identifier,
        texture_width: i32,
        texture_height: i32,
        texture_offset_full: TextureOffset,
        texture_offset_outline: TextureOffset,
        is_shown: bool,
    ) -> Self {
        Self::from_textures(
            Texture::new(texture.clone(), texture_width, texture_height, texture_offset_full),
            Texture::new(texture, texture_width, texture_height, texture_offset_outline),
            is_shown,
            Color::WHITE,
        )
    }

    pub fn from_textures(full: Texture, outline: Texture, is_shown: bool, color: Color) -> Self {
        Self { texture_full: full, texture_outline: outline, is_shown, color }
    }

    /// `CODEC`: `main`, `outline`, optional `is_shown` (true) and `color` (white).
    pub fn decode(json: &Value) -> Result<Self, String> {
        let field = |k: &str| json.get(k).ok_or_else(|| format!("No key {k} in {json}"));
        let full = Texture::decode(field("main")?)?;
        let outline = Texture::decode(field("outline")?)?;
        let is_shown = match json.get("is_shown") {
            Some(v) => v.as_bool().ok_or_else(|| format!("Not a boolean: {v}"))?,
            None => true,
        };
        let color = match json.get("color") {
            Some(v) => armor_bar_codecs::color_codec_decode(v)?,
            None => Color::WHITE,
        };
        Ok(Self::from_textures(full, outline, is_shown, color))
    }
}

impl BarRenderManager for ItemBarRenderManager {
    fn get_texture_full(&self) -> &Texture {
        &self.texture_full
    }
    fn get_texture_half(&self) -> &Texture {
        &self.texture_full
    }
    fn get_texture_outline(&self) -> &Texture {
        &self.texture_outline
    }
    fn get_texture_outline_half(&self) -> &Texture {
        &self.texture_outline
    }
    fn is_hidden(&self) -> bool {
        !self.is_shown
    }
    fn get_color(&self) -> Color {
        self.color
    }
    fn is_item_bar_render_manager(&self) -> bool {
        true
    }
}
