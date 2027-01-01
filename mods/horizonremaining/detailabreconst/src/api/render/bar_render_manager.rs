//! `com.redlimerl.detailab.api.render.BarRenderManager`.

use mod_api::serde_json::Value;
use mod_api::Identifier;

use super::texture_offset::TextureOffset;
use crate::java_awt_color::Color;

pub trait BarRenderManager: Send + Sync {
    fn get_texture_full(&self) -> &Texture;
    fn get_texture_half(&self) -> &Texture;
    fn get_texture_outline(&self) -> &Texture;
    fn get_texture_outline_half(&self) -> &Texture;
    fn is_hidden(&self) -> bool;
    fn get_color(&self) -> Color;
    /// `renderInfo instanceof ItemBarRenderManager`.
    fn is_item_bar_render_manager(&self) -> bool {
        false
    }
}

/// `BarRenderManager.Texture`.
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    pub location: Identifier,
    pub width: i32,
    pub height: i32,
    pub offset: TextureOffset,
}

impl Texture {
    pub fn new(location: Identifier, width: i32, height: i32, offset: TextureOffset) -> Self {
        Self { location, width, height, offset }
    }

    /// `Texture.CODEC`: `texture`, `texture_width`, `texture_height`, `offset`.
    pub fn decode(json: &Value) -> Result<Self, String> {
        let field = |k: &str| json.get(k).ok_or_else(|| format!("No key {k} in {json}"));
        let location = field("texture")?
            .as_str()
            .and_then(|s| Identifier::parse(s).ok())
            .ok_or_else(|| format!("Not a valid resource location: {}", json["texture"]))?;
        let positive = |k: &str| -> Result<i32, String> {
            let n = field(k)?.as_i64().ok_or_else(|| format!("Not a number: {}", json[k]))?;
            if n <= 0 || n > i32::MAX as i64 {
                return Err(format!("Value must be positive: {n}"));
            }
            Ok(n as i32)
        };
        Ok(Self::new(location, positive("texture_width")?, positive("texture_height")?, TextureOffset::decode(field("offset")?)?))
    }
}
