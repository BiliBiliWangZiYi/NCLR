//! What `GuiGraphicsExtractor`, `Font` and `Dim2i` give the Java widgets, over Horizon.

use mod_api::client::hud_layout::GuiDraw;
use mod_api::{ClientHost, DrawContext, SoundPlay, Text};

/// `Font.lineHeight`.
pub const LINE_HEIGHT: i32 = 9;

/// `util/Dim2i`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dim {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Dim {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Dim { x, y, width, height }
    }
    pub fn limit_x(&self) -> i32 {
        self.x + self.width
    }
    pub fn limit_y(&self) -> i32 {
        self.y + self.height
    }
    pub fn center_x(&self) -> i32 {
        self.x + self.width / 2
    }
    pub fn center_y(&self) -> i32 {
        self.y + self.height / 2
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        inside(x, y, self.x, self.y, self.width, self.height)
    }
}

pub fn inside(mx: f64, my: f64, x: i32, y: i32, w: i32, h: i32) -> bool {
    mx >= x as f64 && mx < (x + w) as f64 && my >= y as f64 && my < (y + h) as f64
}

pub struct Gfx<'a> {
    pub host: &'a dyn ClientHost,
    pub draw: &'a mut dyn DrawContext,
}

impl Gfx<'_> {
    pub fn paint(&mut self, draws: &[GuiDraw]) {
        let _ = self.draw.gui_paint(draws);
    }
    /// `fill(x0, y0, x1, y1, color)`.
    pub fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: u32) {
        self.paint(&[GuiDraw::Fill { x0: x0.min(x1), y0: y0.min(y1), x1: x0.max(x1), y1: y0.max(y1), color }]);
    }
    /// `fillRect(x, y, width, height)`.
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        if w != 0 && h != 0 {
            self.fill(x, y, x + w, y + h, color);
        }
    }
    /// `drawRect`: a one pixel frame.
    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        self.fill(x, y, x + w, y + 1, color);
        self.fill(x, y + h - 1, x + w, y + h, color);
        self.fill(x, y, x + 1, y + h, color);
        self.fill(x + w - 1, y, x + w, y + h, color);
    }
    pub fn text(&mut self, text: &Text, x: i32, y: i32, color: u32, shadow: bool) {
        self.paint(&[GuiDraw::Text { text: text.clone(), x, y, color, shadow }]);
    }
    pub fn str(&mut self, text: &str, x: i32, y: i32, color: u32) {
        if !text.is_empty() {
            self.text(&Text::literal(text), x, y, color, false);
        }
    }
    /// `centeredText`, which has a shadow.
    pub fn centered(&mut self, text: &Text, x: i32, y: i32, color: u32) {
        let w = self.width(text);
        self.text(text, x - w / 2, y, color, true);
    }
    pub fn width(&self, text: &Text) -> i32 {
        self.host.text_width(text).unwrap_or(0)
    }
    pub fn str_width(&self, text: &str) -> i32 {
        if text.is_empty() { 0 } else { self.width(&Text::literal(text)) }
    }
    pub fn split(&self, text: &Text, width: i32) -> Vec<Text> {
        self.host.text_split(text, width).unwrap_or_default()
    }
    #[must_use]
    pub fn scissor(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) -> bool {
        self.draw.push_clip([x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32]).is_ok()
    }
    pub fn end_scissor(&mut self) {
        let _ = self.draw.pop_clip();
    }
    /// `Screen.extractBackground`: blurred, with the menu background over it.
    pub fn menu_background(&mut self, width: i32, height: i32) {
        self.draw.blur_behind();
        let in_world = self.host.local_player().is_some();
        self.draw.draw_menu_background([0.0, 0.0, width as f32, height as f32], in_world);
    }
    /// A vanilla `Button`, as the unsaved-changes screen adds.
    pub fn vanilla_button(&mut self, dim: Dim, label: &Text, hovered: bool) {
        let sprite = if hovered { "gui/sprites/widget/button_highlighted" } else { "gui/sprites/widget/button" };
        self.draw.gui_nine_slice(sprite, [dim.x as f32, dim.y as f32, dim.width as f32, dim.height as f32], 0xFFFF_FFFF);
        let w = self.width(label);
        self.text(label, dim.center_x() - w / 2, dim.y + (dim.height - LINE_HEIGHT) / 2 + 1, 0xFFFF_FFFF, true);
    }
}

pub fn click_sound(host: &dyn ClientHost) {
    host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"), 0);
}

pub fn tr(key: &str) -> Text {
    Text::translate(key, vec![])
}
