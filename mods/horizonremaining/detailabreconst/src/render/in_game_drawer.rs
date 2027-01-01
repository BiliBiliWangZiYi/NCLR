//! `com.redlimerl.detailab.render.InGameDrawer`. `GuiGraphicsExtractor.blit(GUI_TEXTURED, …)` is
//! Horizon's `GuiDraw::Texture`, the same `blit` with the same arguments; the extractor is the
//! list of draws the armor row answers with.

use mod_api::{GuiDraw, Identifier};

use crate::java_awt_color::Color;

/// `GuiGraphicsExtractor`: the draws, in order.
pub type GuiGraphicsExtractor = Vec<GuiDraw>;

/// `drawTexture(identifier, context, x, y, u, v, color, mirror)`: a 9 x 9 region of a 128 x 128 texture.
pub fn draw_texture(identifier: &Identifier, context: &mut GuiGraphicsExtractor, x: i32, y: i32, u: i32, v: i32, color: Color, mirror: bool) {
    draw_texture_tex(identifier, context, x, y, u, v, 128, 128, color, mirror);
}

/// `drawTexture(identifier, context, x, y, u, v, width, height, color, mirror)`: `width`/`height`
/// are the texture's size; the region is 9 x 9.
#[allow(clippy::too_many_arguments)]
pub fn draw_texture_tex(identifier: &Identifier, context: &mut GuiGraphicsExtractor, x: i32, y: i32, u: i32, v: i32, width: i32, height: i32, color: Color, mirror: bool) {
    draw_texture_float(identifier, context, x, y, u as f32, v as f32, 9, 9, width, height, color, mirror);
}

/// `drawTexture(identifier, context, x, y, float u, float v, width, height, textureWidth, textureHeight, color, mirror)`.
#[allow(clippy::too_many_arguments)]
pub fn draw_texture_float(identifier: &Identifier, context: &mut GuiGraphicsExtractor, x: i32, y: i32, u: f32, v: f32, width: i32, height: i32, texture_width: i32, texture_height: i32, color: Color, mirror: bool) {
    draw_texture_full(identifier, context, x, y, width, height, u, v, width, height, texture_width, texture_height, color.get_rgb(), mirror);
}

/// The last overload: `blit(GUI_TEXTURED, identifier, x, y, u, v, width, height, regionWidth,
/// regionHeight, textureWidth, textureHeight, color)`, mirrored by starting at the region's right
/// edge with a negative region width.
#[allow(clippy::too_many_arguments)]
fn draw_texture_full(identifier: &Identifier, context: &mut GuiGraphicsExtractor, x: i32, y: i32, width: i32, height: i32, u: f32, v: f32, region_width: i32, region_height: i32, texture_width: i32, texture_height: i32, color: i32, mirror: bool) {
    let (u, region_width) = if !mirror { (u, region_width) } else { (u + region_width as f32, -region_width) };
    context.push(GuiDraw::Texture {
        id: identifier.clone(),
        x,
        y,
        w: width,
        h: height,
        uv: [u, v],
        src: [region_width, region_height],
        tex: [texture_width, texture_height],
        color: color as u32,
    });
}
