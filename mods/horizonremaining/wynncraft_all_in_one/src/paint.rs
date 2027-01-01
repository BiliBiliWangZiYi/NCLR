//! Drawing helpers: pictures at any place, size and turn, and text with an outline.
use crate::MOD_ID;
use crate::world::icons;
use mod_api::client::hud_layout::PoseOp;
use mod_api::{DrawContext, GuiDraw, Identifier};

pub const WHITE: u32 = 0xFFFF_FFFF;
pub const GREY: u32 = 0xFFA0_A0A0;
pub const GOLD: u32 = 0xFFFF_D35C;
pub const GREEN: u32 = 0xFF55_FF55;
pub const PANEL: u32 = 0xC010_1218;
const SHEET: [i32; 2] = [256, 256];

pub fn faded(rgb: u32, alpha: f32) -> u32 {
    ((alpha.clamp(0.0, 1.0) * 255.0) as u32) << 24 | rgb & 0x00FF_FFFF
}

/// Part `src` of a picture that is `size` pixels in all.
pub struct Picture<'a> {
    pub path: &'a str,
    pub size: [i32; 2],
    pub src: [i32; 4],
}

/// Pictures gathered up and drawn in one call.
pub struct Paint {
    ops: Vec<GuiDraw>,
    sheet: Option<Identifier>,
}

impl Paint {
    pub fn new() -> Self {
        Self { ops: Vec::new(), sheet: id("icons.png") }
    }

    pub fn within(&mut self, pose: Vec<PoseOp>, f: impl FnOnce(&mut Self)) {
        self.ops.push(GuiDraw::Push(pose));
        f(self);
        self.ops.push(GuiDraw::Pop);
    }

    /// `[x, y, width, height]` in the current pose.
    pub fn picture(&mut self, picture: &Picture<'_>, to: [i32; 4]) {
        if let Some(id) = id(picture.path) {
            self.texture(id, picture.size, picture.src, to, WHITE);
        }
    }

    fn texture(&mut self, id: Identifier, tex: [i32; 2], src: [i32; 4], to: [i32; 4], color: u32) {
        let [x, y, w, h] = to;
        let [u, v, sw, sh] = src;
        self.ops.push(GuiDraw::Texture { id, x, y, w, h, uv: [u as f32, v as f32], src: [sw, sh], tex, color });
    }

    /// Wynntils' plain bar, 81 by 8, filled up to `share` in `tint`.
    pub fn bar(&mut self, at: [i32; 2], share: f32, tint: u32) {
        const SIZE: [i32; 2] = [81, 338];
        let Some(id) = id("bars.png") else { return };
        let [x, y] = at;
        self.texture(id.clone(), SIZE, [0, 0, 81, 8], [x, y, 81, 8], WHITE);
        let wide = (81.0 * share.clamp(0.0, 1.0)).round() as i32;
        if wide > 0 {
            self.texture(id, SIZE, [0, 8, wide, 8], [x, y, wide, 8], tint);
        }
    }

    /// An icon of the sheet around `centre`, turned clockwise by `turn` radians.
    pub fn icon(&mut self, icon: usize, centre: [f32; 2], scale: f32, turn: f32, tint: u32) {
        let (Some(id), Some(icon)) = (self.sheet.clone(), icons().get(icon)) else { return };
        let [w, h] = icon.size;
        let pose = vec![
            PoseOp::Translate(centre[0], centre[1]),
            PoseOp::Rotate(turn),
            PoseOp::Scale(scale, scale),
            PoseOp::Translate(-w as f32 / 2.0, -h as f32 / 2.0),
        ];
        let src = [icon.at[0], icon.at[1], w, h];
        self.within(pose, |paint| paint.texture(id, SHEET, src, [0, 0, w, h], tint));
    }

    /// A map border: `src` of the picture stretched over `rect`.
    pub fn frame(&mut self, picture: &Picture<'_>, rect: [f32; 4]) {
        let [_, _, w, h] = picture.src;
        let pose = vec![
            PoseOp::Translate(rect[0], rect[1]),
            PoseOp::Scale(rect[2] / w as f32, rect[3] / h as f32),
        ];
        self.within(pose, |paint| paint.picture(picture, [0, 0, w, h]));
    }

    pub fn draw(self, draw: &mut dyn DrawContext) {
        if !self.ops.is_empty() {
            let _ = draw.gui_paint(&self.ops);
        }
    }
}

fn id(path: &str) -> Option<Identifier> {
    Identifier::parse(&format!("{MOD_ID}:textures/{path}")).ok()
}

/// Text with a black outline, centred on `centre`.
pub fn outlined(draw: &mut dyn DrawContext, text: &str, centre: [f32; 2], scale: f32, rgb: u32, alpha: f32) {
    const LINE: f32 = 8.0;
    // Text that is nearly clear would be drawn solid.
    if alpha < 0.03 {
        return;
    }
    let x = centre[0] - draw.text_width(text) * scale / 2.0;
    let y = centre[1] - LINE * scale / 2.0;
    for [dx, dy] in [[-1.0, 0.0], [1.0, 0.0], [0.0, -1.0], [0.0, 1.0]] {
        draw.text_scaled(text, [x + dx * scale, y + dy * scale], faded(0, alpha), false, scale);
    }
    draw.text_scaled(text, [x, y], faded(rgb, alpha), false, scale);
}
