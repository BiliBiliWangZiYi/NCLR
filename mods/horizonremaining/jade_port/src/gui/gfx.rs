//! What `GuiGraphicsExtractor` and `Font` give the Java widgets, over Horizon's `DrawContext` and
//! `ClientHost` (from the Controlling port).

use crate::theme::apply_alpha;
use mod_api::client::hud_layout::{GuiDraw, PoseOp};
use mod_api::text::TextStyle;
use mod_api::{ClientHost, CursorShape, DrawContext, Identifier, ItemStack, SoundPlay, Text};

/// `Font.lineHeight`.
pub const LINE_HEIGHT: i32 = 9;


/// `Dimension<Integer>` / `MutableDimension<Integer>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    pub fn x_limit(&self) -> i32 {
        self.x + self.width
    }
    pub fn y_limit(&self) -> i32 {
        self.y + self.height
    }
    pub fn center_x(&self) -> i32 {
        self.x + self.width / 2
    }
    pub fn center_y(&self) -> i32 {
        self.y + self.height / 2
    }
    /// Both limits are inside, as in `DimensionIntegerImpl`.
    pub fn is_point_inside(&self, x: i32, y: i32) -> bool {
        x >= self.x && x <= self.x_limit() && y >= self.y && y <= self.y_limit()
    }
    pub fn with_x(self, x: i32) -> Self {
        Dim { x, ..self }
    }
    pub fn with_y(self, y: i32) -> Self {
        Dim { y, ..self }
    }
    pub fn with_width(self, width: i32) -> Self {
        Dim { width, ..self }
    }
    pub fn with_height(self, height: i32) -> Self {
        Dim { height, ..self }
    }
    pub fn moved(self, x: i32, y: i32) -> Self {
        Dim { x: self.x + x, y: self.y + y, ..self }
    }
    pub fn expanded(self, width: i32, height: i32) -> Self {
        Dim { width: self.width + width, height: self.height + height, ..self }
    }
    /// `ScreenRectangle.containsPoint` / `AbstractWidget.isMouseOver`: the far edges are outside.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x as f64 && x < self.x_limit() as f64 && y >= self.y as f64 && y < self.y_limit() as f64
    }
    pub fn rect(&self) -> [f32; 4] {
        [self.x as f32, self.y as f32, self.width as f32, self.height as f32]
    }
}

/// `MouseButtonEvent`.
#[derive(Clone, Copy, Debug)]
pub struct MouseEvent {
    pub x: f64,
    pub y: f64,
    pub button: u32,
    pub modifiers: u32,
}

/// `KeyEvent`; `key` is vanilla's name (`key.keyboard.left`).
#[derive(Clone, Copy, Debug)]
pub struct KeyEvent<'a> {
    pub key: &'a str,
    pub modifiers: u32,
}

const SHIFT: u32 = 1;
const CONTROL: u32 = 2;
const SUPER: u32 = 8;

/// `hasControlDown()`: Command on macOS, as in vanilla's `InputWithModifiers`.
fn control(modifiers: u32) -> bool {
    if cfg!(target_os = "macos") { modifiers & SUPER != 0 } else { modifiers & CONTROL != 0 }
}

impl MouseEvent {
    pub fn has_shift_down(&self) -> bool {
        self.modifiers & SHIFT != 0
    }
    pub fn has_control_down(&self) -> bool {
        control(self.modifiers)
    }
}

impl KeyEvent<'_> {
    pub fn name(&self) -> &str {
        self.key.strip_prefix("key.keyboard.").unwrap_or(self.key)
    }
    pub fn has_shift_down(&self) -> bool {
        self.modifiers & SHIFT != 0
    }
    pub fn has_control_down(&self) -> bool {
        control(self.modifiers)
    }
    fn shortcut(&self, key: &str) -> bool {
        self.name() == key && self.has_control_down() && !self.has_shift_down() && self.modifiers & 4 == 0
    }
    pub fn is_paste(&self) -> bool {
        self.shortcut("v")
    }
    pub fn is_copy(&self) -> bool {
        self.shortcut("c")
    }
    pub fn is_cut(&self) -> bool {
        self.shortcut("x")
    }
    pub fn is_select_all(&self) -> bool {
        self.shortcut("a")
    }
    /// Ctrl or Command with F.
    pub fn is_find(&self) -> bool {
        self.shortcut("f")
    }
    /// Enter, keypad Enter or Space.
    pub fn is_selection(&self) -> bool {
        matches!(self.name(), "enter" | "keypad.enter" | "space")
    }
}

/// Everything outside drawing: `Minecraft.getInstance()`, the font and the screen.
pub struct Cx<'a> {
    pub host: &'a dyn ClientHost,
    pub width: i32,
    pub height: i32,
}

impl Cx<'_> {
    /// `Font.width(Component)`.
    pub fn width(&self, text: &Text) -> i32 {
        self.host.text_width(text).unwrap_or(0)
    }
    /// `Font.width(String)`.
    pub fn str_width(&self, text: &str) -> i32 {
        if text.is_empty() { 0 } else { self.width(&Text::literal(text)) }
    }
    /// `Component.getString()`.
    pub fn string(&self, text: &Text) -> String {
        self.host.text_string(text).unwrap_or_else(|_| text.plain())
    }
    /// `Font.split`.
    pub fn split(&self, text: &Text, width: i32) -> Vec<Text> {
        if self.string(text).is_empty() {
            return Vec::new();
        }
        self.host.text_split(text, width).unwrap_or_default()
    }
    /// `AbstractWidget.playDownSound`.
    /// `SimpleSoundInstance.forUI(sound, pitch)`.
    pub fn play(&self, sound: &str, pitch: f32) {
        let mut play = SoundPlay::ui(sound);
        play.pitch = pitch;
        self.host.play_local_sound(&play, 0);
    }
    pub fn play_down_sound(&self) {
        self.host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"), 0);
    }
    pub fn has_shift_down(&self) -> bool {
        self.host.is_key_down("key.keyboard.left.shift") || self.host.is_key_down("key.keyboard.right.shift")
    }
    pub fn has_control_down(&self) -> bool {
        let (l, r) = if cfg!(target_os = "macos") { ("left.win", "right.win") } else { ("left.control", "right.control") };
        self.host.is_key_down(&format!("key.keyboard.{l}")) || self.host.is_key_down(&format!("key.keyboard.{r}"))
    }
}

/// `GuiGraphicsExtractor` with the mouse.
pub struct Gfx<'a, 'h> {
    pub cx: &'a Cx<'h>,
    pub draw: &'a mut dyn DrawContext,
    pub mouse_x: i32,
    pub mouse_y: i32,
    /// The realtime frame length in ticks.
    pub delta: f32,
    /// Opacity of what is drawn (`AbstractWidget.setAlpha`).
    pub alpha: f32,
    /// A widget's tooltip, drawn last at the pointer.
    pub tooltip: Option<Text>,
    /// The draws under a pose, which one `gui_paint` must hold.
    pub posed: Option<Vec<GuiDraw>>,
}

/// `Component.withStyle(ChatFormatting...)` over the text's own style.
pub fn styled(mut text: Text, f: impl FnOnce(&mut TextStyle)) -> Text {
    f(&mut text.style);
    text
}

pub fn colored(text: Text, color: &str) -> Text {
    styled(text, |s| s.color = Some(color.into()))
}

impl Gfx<'_, '_> {
    pub fn mouse_over(&self, dim: Dim) -> bool {
        dim.contains(self.mouse_x as f64, self.mouse_y as f64)
    }
    fn paint(&mut self, draws: Vec<GuiDraw>) {
        match &mut self.posed {
            Some(all) => all.extend(draws),
            None => {
                let _ = self.draw.gui_paint(&draws);
            }
        }
    }
    fn under(&mut self, pose: Vec<PoseOp>, f: impl FnOnce(&mut Self)) {
        let outer = self.posed.is_none();
        self.posed.get_or_insert_default().push(GuiDraw::Push(pose));
        f(self);
        self.posed.get_or_insert_default().push(GuiDraw::Pop);
        if outer {
            let all = self.posed.take().unwrap_or_default();
            self.paint(all);
        }
    }
    /// `fill(x0, y0, x1, y1, color)`, corners sorted.
    pub fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: u32) {
        let color = apply_alpha(color, self.alpha);
        self.paint(vec![GuiDraw::Fill { x0, y0, x1, y1, color }]);
    }
    /// `text(font, component, x, y, color, shadow)`.
    pub fn text(&mut self, text: &Text, x: i32, y: i32, color: u32) {
        self.text_shadow(text, x, y, color, true);
    }
    pub fn text_shadow(&mut self, text: &Text, x: i32, y: i32, color: u32, shadow: bool) {
        let color = apply_alpha(color, self.alpha);
        if color >> 24 != 0 {
            self.paint(vec![GuiDraw::Text { text: text.clone(), x, y, color, shadow }]);
        }
    }
    pub fn centered_text(&mut self, text: &Text, x: i32, y: i32, color: u32) {
        let w = self.cx.width(text);
        self.text(text, x - w / 2, y, color);
    }
    /// `ActiveTextCollector.acceptScrollingWithDefaultCenter`: centred, or scrolling back and
    /// forth when wider than the box.
    pub fn scrolling_text(&mut self, text: &Text, left: i32, right: i32, top: i32, bottom: i32, color: u32) {
        let w = self.cx.width(text);
        let y = (top + bottom - LINE_HEIGHT) / 2 + 1;
        let room = right - left;
        if w > room {
            let over = w - room;
            let seconds = self.cx.host.millis() as f64 / 1000.0;
            let period = (over as f64 * 0.5).max(3.0);
            let e = ((std::f64::consts::FRAC_PI_2 * (std::f64::consts::TAU * seconds / period).cos()).sin()) / 2.0 + 0.5;
            let offset = e * over as f64;
            if self.enable_scissor(left, top, right, bottom) {
                self.text(text, left - offset as i32, y, color);
                self.disable_scissor();
            }
        } else {
            let center = ((left + right) / 2).clamp(left + w / 2, right - w / 2);
            self.centered_text(text, center, y, color);
        }
    }
    /// `blitSprite`; a sprite without a namespace is the game's.
    pub fn blit_sprite(&mut self, sprite: &str, x: i32, y: i32, w: i32, h: i32) {
        let color = apply_alpha(0xFFFF_FFFF, self.alpha);
        let mut sprite = if sprite.contains(':') { sprite.to_owned() } else { format!("minecraft:{sprite}") };
        // Jade's part of the game's high contrast pack (`resources/high_contrast`).
        const CONTRAST: [&str; 3] = ["jade:search_box_background", "jade:navbar_background", "jade:inworld_navbar_background"];
        if CONTRAST.contains(&sprite.as_str()) && self.cx.host.gui_options().high_contrast {
            sprite.insert_str("jade:".len(), "high_contrast/");
        }
        self.paint(crate::sprite::draws(&sprite, [x, y, w, h], color));
    }
    /// Draws under a translation, then a scale.
    pub fn posed(&mut self, x: f32, y: f32, scale: f32, f: impl FnOnce(&mut Self)) {
        self.under(vec![PoseOp::Translate(x, y), PoseOp::Scale(scale, scale)], f);
    }
    /// Draws under a translation, a scale and a rotation.
    pub fn turned(&mut self, x: f32, y: f32, scale: f32, angle: f32, f: impl FnOnce(&mut Self)) {
        self.under(vec![PoseOp::Translate(x, y), PoseOp::Scale(scale, scale), PoseOp::Rotate(angle)], f);
    }
    /// `item`.
    pub fn item(&mut self, stack: &ItemStack, x: i32, y: i32, size: i32) {
        self.draw.item_stack(stack, [x as f32, y as f32], size as f32);
    }
    /// `blit(GUI_TEXTURED, texture, x, y, u, v, w, h, texW, texH, color)` of a vanilla texture
    /// (`gui/header_separator`), repeating as vanilla's wrapping sampler does.
    #[allow(clippy::too_many_arguments)]
    pub fn blit(&mut self, texture: &str, x: i32, y: i32, uv: [f32; 2], w: i32, h: i32, tex: [i32; 2], color: u32) {
        let id = identifier("minecraft", &format!("textures/{texture}.png"));
        self.tiled(id, x, y, uv, w, h, tex, color);
    }
    #[allow(clippy::too_many_arguments)]
    fn tiled(&mut self, id: Identifier, x: i32, y: i32, uv: [f32; 2], w: i32, h: i32, tex: [i32; 2], color: u32) {
        let [tw, th] = tex;
        let (u0, v0) = (uv[0] as i32, uv[1] as i32);
        let mut draws = Vec::new();
        let mut dy = 0;
        while dy < h {
            let v = (v0 + dy).rem_euclid(th);
            let rows = (th - v).min(h - dy);
            let mut dx = 0;
            while dx < w {
                let u = (u0 + dx).rem_euclid(tw);
                let cols = (tw - u).min(w - dx);
                draws.push(GuiDraw::Texture {
                    id: id.clone(),
                    x: x + dx,
                    y: y + dy,
                    w: cols,
                    h: rows,
                    uv: [u as f32, v as f32],
                    src: [cols, rows],
                    tex,
                    color,
                });
                dx += cols;
            }
            dy += rows;
        }
        self.paint(draws);
    }
    /// `enableScissor(x0, y0, x1, y1)`; call [`Self::disable_scissor`] only when it says true.
    #[must_use]
    pub fn enable_scissor(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) -> bool {
        self.draw.push_clip(Dim::new(x0, y0, x1 - x0, y1 - y0).rect()).is_ok()
    }
    pub fn disable_scissor(&mut self) {
        let _ = self.draw.pop_clip();
    }
    pub fn request_cursor(&mut self, shape: CursorShape) {
        self.draw.request_cursor(shape);
    }
    /// `requestCursor(isAvailable() ? shape : NOT_ALLOWED)`.
    pub fn control_cursor(&mut self, available: bool, shape: CursorShape) {
        self.request_cursor(if available { shape } else { CursorShape::NotAllowed });
    }
}


fn identifier(namespace: &str, path: &str) -> Identifier {
    Identifier::from_parts(namespace, path).expect("a valid texture path")
}
