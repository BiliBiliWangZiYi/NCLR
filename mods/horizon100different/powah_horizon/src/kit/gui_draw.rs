//! Vanilla-style GUI drawing on Horizon's `DrawContext`: whole sprites,
//! nine-slices, tiling, and text scaled, wrapped or fitted into a box.
//!
//! Sprite paths are relative to the mod's `kit_config::GUI_SPRITE_ROOT`
//! (e.g. `mymod:gui/sprites/`); `DrawContext::sprite` reads GUI textures only
//! (`assets/<ns>/textures/gui/**`), never the block atlas.

use mod_api::DrawContext;

/// A GUI rectangle: x, y, width, height.
pub(crate) type Rect = [f32; 4];

pub(crate) fn sprite_id(path: &str) -> String {
    if path.contains(':') { path.to_owned() } else { format!("{}{path}", crate::kit_config::GUI_SPRITE_ROOT) }
}

/// Whether `p` lies in `r`.
pub(crate) fn hit(p: [f32; 2], r: Rect) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

/// `r` moved by `origin` (GUI-relative to screen).
pub(crate) fn at(origin: [f32; 2], r: Rect) -> Rect {
    [origin[0] + r[0], origin[1] + r[1], r[2], r[3]]
}

/// A whole sprite of `size` texels stretched over `dst`.
pub(crate) fn blit(draw: &mut dyn DrawContext, path: &str, size: [f32; 2], dst: Rect, tint: Option<u32>) {
    draw.sprite(&sprite_id(path), [0.0, 0.0, size[0], size[1]], dst, tint);
}

/// Vanilla's nine-slice: corners kept, edges and centre stretched. A border
/// wider than half the target is clamped, on the texture too, as
/// `GuiGraphics.blitNineSlicedSprite` does.
pub(crate) fn nine(draw: &mut dyn DrawContext, path: &str, size: [f32; 2], border: f32, [x, y, w, h]: Rect, tint: Option<u32>) {
    let name = sprite_id(path);
    let bx = border.min((w / 2.0).floor()).min((size[0] / 2.0).floor());
    let by = border.min((h / 2.0).floor()).min((size[1] / 2.0).floor());
    let [tw, th] = size;
    let cols = [(0.0, bx, x, bx), (bx, tw - 2.0 * bx, x + bx, w - 2.0 * bx), (tw - bx, bx, x + w - bx, bx)];
    let rows = [(0.0, by, y, by), (by, th - 2.0 * by, y + by, h - 2.0 * by), (th - by, by, y + h - by, by)];
    for (sx, sw, dx, dw) in cols {
        for (sy, sh, dy, dh) in rows {
            if sw > 0.0 && sh > 0.0 && dw > 0.0 && dh > 0.0 {
                draw.sprite(&name, [sx, sy, sw, sh], [dx, dy, dw, dh], tint);
            }
        }
    }
}

/// `tile` texels of a sprite repeated over `dst` from its bottom-left, the
/// last row and column cut (vanilla's tiled blit; fluid and energy fills).
pub(crate) fn tiled_up(draw: &mut dyn DrawContext, path: &str, tile: [f32; 2], [x, y, w, h]: Rect, tint: Option<u32>) {
    let name = sprite_id(path);
    let bottom = y + h;
    let mut drawn = 0.0;
    while drawn < h {
        let piece = (h - drawn).min(tile[1]);
        let mut dx = 0.0;
        while dx < w {
            let pw = (w - dx).min(tile[0]);
            draw.sprite(&name, [0.0, tile[1] - piece, pw, piece], [x + dx, bottom - drawn - piece, pw, piece], tint);
            dx += pw;
        }
        drawn += piece;
    }
}

/// The height of a `size` bar filled to `level` (0..=1): at least one texel
/// when anything is stored, as the modded gauges draw it.
pub(crate) fn filled(level: f64, size: f32) -> f32 {
    if level <= 0.0 { 0.0 } else { ((f64::from(size) * level.min(1.0)) as f32).max(1.0) }
}

/// `text` at `at` drawn at `scale`.
pub(crate) fn scaled_text(draw: &mut dyn DrawContext, text: &str, at: [f32; 2], scale: f32, color: u32) {
    if (scale - 1.0).abs() < f32::EPSILON {
        draw.text(text, at, color, false);
        return;
    }
    let ops = [
        mod_api::GuiDraw::Push(vec![
            mod_api::client::hud_layout::PoseOp::Translate(at[0], at[1]),
            mod_api::client::hud_layout::PoseOp::Scale(scale, scale),
        ]),
        mod_api::GuiDraw::Text { text: mod_api::Text::literal(text), x: 0, y: 0, color, shadow: false },
        mod_api::GuiDraw::Pop,
    ];
    if draw.gui_paint(&ops).is_err() {
        draw.text(text, at, color, false);
    }
}

/// `text` centred on `center_x` at `y`.
pub(crate) fn centered_text(draw: &mut dyn DrawContext, text: &str, center_x: f32, y: f32, color: u32) {
    let w = draw.text_width(text);
    draw.text(text, [center_x - w / 2.0, y], color, false);
}

/// `text` broken into lines no wider than `width` at `scale`; the number of
/// lines drawn.
pub(crate) fn wrapped_text(draw: &mut dyn DrawContext, text: &str, at: [f32; 2], width: f32, scale: f32, color: u32) -> usize {
    let room = width / scale;
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if !line.is_empty() && draw.text_width(&candidate) > room {
            lines.push(std::mem::take(&mut line));
            line = word.to_owned();
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    for (i, l) in lines.iter().enumerate() {
        scaled_text(draw, l, [at[0], at[1] + i as f32 * 9.0 * scale], scale, color);
    }
    lines.len()
}

/// Text centred in `rect`, scaled down to fit its width with a 2 px margin.
pub(crate) fn fitted_text(draw: &mut dyn DrawContext, text: &str, rect: Rect, color: u32) {
    let width = draw.text_width(text);
    let room = rect[2] - 4.0;
    let scale = if width > room && width > 0.0 { room / width } else { 1.0 };
    let x = rect[0] + (rect[2] - width * scale) / 2.0;
    let y = rect[1] + (rect[3] - 8.0 * scale) / 2.0;
    scaled_text(draw, text, [x, y], scale.min(1.0), color);
}

/// `argb` darkened by `by` (0..=1).
pub(crate) fn darken(argb: u32, by: f32) -> u32 {
    let f = |shift: u32| ((((argb >> shift) & 0xFF) as f32) * (1.0 - by)).round() as u32;
    (argb & 0xFF00_0000) | (f(16) << 16) | (f(8) << 8) | f(0)
}
