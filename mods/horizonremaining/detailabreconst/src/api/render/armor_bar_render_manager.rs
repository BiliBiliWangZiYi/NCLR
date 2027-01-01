//! `com.redlimerl.detailab.api.render.ArmorBarRenderManager`.

use mod_api::serde_json::Value;
use mod_api::Identifier;

use super::bar_render_manager::{BarRenderManager, Texture};
use super::texture_offset::TextureOffset;
use crate::data::armor_bar_codecs;
use crate::detail_armor_bar;
use crate::java_awt_color::Color;

#[derive(Clone)]
pub struct ArmorBarRenderManager {
    texture_full: Texture,
    texture_half: Texture,
    texture_outline: Texture,
    texture_outline_half: Texture,
    color: Color,
}

fn default_outline() -> Texture {
    Texture::new(detail_armor_bar::gui_armor_bar(), 128, 128, TextureOffset::new(9, 0))
}

fn default_outline_half() -> Texture {
    Texture::new(detail_armor_bar::gui_armor_bar(), 128, 128, TextureOffset::new(27, 0))
}

impl ArmorBarRenderManager {
    /// The constructor taking one texture and four offsets (white).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        texture: Identifier,
        texture_width: i32,
        texture_height: i32,
        texture_offset_full: TextureOffset,
        texture_offset_half: TextureOffset,
        texture_offset_outline: TextureOffset,
        texture_offset_outline_half: TextureOffset,
    ) -> Self {
        Self::new_colored(
            texture,
            texture_width,
            texture_height,
            texture_offset_full,
            texture_offset_half,
            texture_offset_outline,
            texture_offset_outline_half,
            Color::WHITE,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_colored(
        texture: Identifier,
        texture_width: i32,
        texture_height: i32,
        texture_offset_full: TextureOffset,
        texture_offset_half: TextureOffset,
        texture_offset_outline: TextureOffset,
        texture_offset_outline_half: TextureOffset,
        color: Color,
    ) -> Self {
        Self::from_textures(
            Texture::new(texture.clone(), texture_width, texture_height, texture_offset_full),
            Texture::new(texture.clone(), texture_width, texture_height, texture_offset_half),
            Texture::new(texture.clone(), texture_width, texture_height, texture_offset_outline),
            Texture::new(texture, texture_width, texture_height, texture_offset_outline_half),
            color,
        )
    }

    pub fn from_textures(full: Texture, half: Texture, outline: Texture, outline_half: Texture, color: Color) -> Self {
        Self { texture_full: full, texture_half: half, texture_outline: outline, texture_outline_half: outline_half, color }
    }

    /// `CODEC`: `full`, `half`, optional `outline`, `outline_half` and `color` (white).
    pub fn decode(json: &Value) -> Result<Self, String> {
        let field = |k: &str| json.get(k).ok_or_else(|| format!("No key {k} in {json}"));
        let full = Texture::decode(field("full")?)?;
        let half = Texture::decode(field("half")?)?;
        let outline = match json.get("outline") {
            Some(v) => Texture::decode(v)?,
            None => default_outline(),
        };
        let outline_half = match json.get("outline_half") {
            Some(v) => Texture::decode(v)?,
            None => default_outline_half(),
        };
        let color = match json.get("color") {
            Some(v) => armor_bar_codecs::color_codec_decode(v)?,
            None => Color::WHITE,
        };
        Ok(Self::from_textures(full, half, outline, outline_half, color))
    }
}

impl BarRenderManager for ArmorBarRenderManager {
    fn get_texture_full(&self) -> &Texture {
        &self.texture_full
    }
    fn get_texture_half(&self) -> &Texture {
        &self.texture_half
    }
    fn get_texture_outline(&self) -> &Texture {
        &self.texture_outline
    }
    fn get_texture_outline_half(&self) -> &Texture {
        &self.texture_outline_half
    }
    fn is_hidden(&self) -> bool {
        false
    }
    fn get_color(&self) -> Color {
        self.color
    }
}
