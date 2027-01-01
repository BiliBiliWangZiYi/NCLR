//! What everything flat is drawn with: moved and scaled as asked, in the colours of the theme.

use crate::cfg;
use crate::text::{Span, spans};
use mod_api::text::TextStyle;
use mod_api::{ClientHost, DrawContext, GuiDraw, GuiVertex, ItemStack, Text, wire::{Reader, Wire, Writer}};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub type Rect = [f32; 4];
pub const WHITE: u32 = 0xFFFF_FFFF;
pub const GRAY: u32 = 0xFF80_8080;
pub const HEIGHT: f32 = 9.0;

pub fn inside([x, y, w, h]: Rect, [px, py]: [f32; 2]) -> bool {
    px >= x && px <= x + w && py >= y && py <= y + h
}
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> u32 {
    (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}
/// `argb` with another alpha, from 0 to 255.
pub fn faded(argb: u32, alpha: f32) -> u32 {
    argb & 0xFF_FFFF | (alpha.clamp(0.0, 255.0) as u32) << 24
}
pub fn mix(a: u32, b: u32, how: f32) -> u32 {
    let how = how.clamp(0.0, 1.0);
    [24, 16, 8, 0].iter().fold(0, |out, at| {
        let (a, b) = ((a >> at & 0xFF) as f32, (b >> at & 0xFF) as f32);
        out | ((a + (b - a) * how).round() as u32) << at
    })
}
/// As Java's `Color.darker`.
pub fn darker(argb: u32) -> u32 {
    argb & 0xFF00_0000 | [16, 8, 0].iter().fold(0, |out, at| out | ((argb >> at & 0xFF) as f32 * 0.7) as u32 * (1 << at))
}
/// Hue, saturation and brightness, each from 0 to 1.
pub fn hsb(argb: u32) -> [f32; 3] {
    let [r, g, b] = [16, 8, 0].map(|at| (argb >> at & 0xFF) as f32 / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let wide = most - least;
    if wide == 0.0 {
        return [0.0, 0.0, most];
    }
    let sixth = match most {
        _ if most == r => ((g - b) / wide).rem_euclid(6.0),
        _ if most == g => (b - r) / wide + 2.0,
        _ => (r - g) / wide + 4.0,
    };
    [sixth / 6.0, wide / most, most]
}
pub fn from_hsb([h, s, b]: [f32; 3]) -> u32 {
    let part = |n: f32| {
        let k = (n + h * 6.0).rem_euclid(6.0);
        ((b - b * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u32
    };
    0xFF00_0000 | part(5.0) << 16 | part(3.0) << 8 | part(1.0)
}

/// The colour HQL's theme asks for; 0 for none.
static THEME: AtomicU32 = AtomicU32::new(0);
/// Reads what HQL wrote of its theme: "own", "vanilla" or "#rrggbb".
pub fn follow_theme(said: Option<&str>) {
    let argb = match said.map(str::trim) {
        Some("own") => 0xFFE5_7E2E,
        Some(hex) => hex.strip_prefix('#').and_then(|h| u32::from_str_radix(h, 16).ok()).map_or(0, |rgb| 0xFF00_0000 | rgb),
        None => 0,
    };
    THEME.store(argb, Relaxed);
}
/// The colour of the menu: that of HQL's theme, else the player's own.
pub fn accent() -> u32 {
    let theme = THEME.load(Relaxed);
    if theme != 0 && cfg::is("gui.theme") { theme } else { 0xFF00_0000 | cfg::argb("gui.accent") }
}

pub struct Pen<'a> {
    pub draw: &'a mut dyn DrawContext,
    pub host: &'a dyn ClientHost,
    pub now: u64,
    /// Where the top left is, and how large a pixel.
    pub at: [f32; 2],
    pub scale: f32,
    pub mouse: [f32; 2],
}
impl<'a> Pen<'a> {
    pub fn new(draw: &'a mut dyn DrawContext, host: &'a dyn ClientHost, now: u64) -> Self {
        Self { draw, host, now, at: [0.0; 2], scale: 1.0, mouse: [-1000.0; 2] }
    }
    /// The size of the screen, in this pen's pixels.
    pub fn size(&self) -> [f32; 2] {
        self.draw.size().map(|n| n / self.scale)
    }
    /// Draws with `with`, moved to `[x, y]` and `scale` times as large.
    pub fn moved<T>(&mut self, [x, y]: [f32; 2], scale: f32, with: impl FnOnce(&mut Pen) -> T) -> T {
        let kept = (self.at, self.scale, self.mouse);
        self.at = [self.at[0] + x * self.scale, self.at[1] + y * self.scale];
        self.scale *= scale;
        self.mouse = [(kept.2[0] - x) / scale, (kept.2[1] - y) / scale];
        let out = with(self);
        (self.at, self.scale, self.mouse) = kept;
        out
    }
    fn put(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [self.at[0] + x * self.scale, self.at[1] + y * self.scale]
    }
    fn place(&self, [x, y, w, h]: Rect) -> Rect {
        let [x, y] = self.put([x, y]);
        [x, y, w * self.scale, h * self.scale]
    }
    pub fn over(&self, rect: Rect) -> bool {
        inside(rect, self.mouse)
    }
    pub fn rect(&mut self, rect: Rect, argb: u32) {
        if argb >> 24 != 0 && rect[2] > 0.0 && rect[3] > 0.0 {
            let rect = self.place(rect);
            self.draw.fill(rect, argb);
        }
    }
    pub fn border(&mut self, [x, y, w, h]: Rect, argb: u32, thick: f32) {
        for edge in [[x, y, w, thick], [x, y + h - thick, w, thick], [x, y + thick, thick, h - 2.0 * thick], [x + w - thick, y + thick, thick, h - 2.0 * thick]] {
            self.rect(edge, argb);
        }
    }
    pub fn down(&mut self, rect: Rect, top: u32, bottom: u32) {
        let rect = self.place(rect);
        self.draw.fill_gradient(rect, top, bottom);
    }
    pub fn across(&mut self, rect: Rect, left: u32, right: u32) {
        let [x, y, w, h] = self.place(rect);
        let corner = |x: f32, y: f32, argb: u32| GuiVertex { pos: [x, y], argb };
        let (a, b, c, d) = (corner(x, y, left), corner(x, y + h, left), corner(x + w, y + h, right), corner(x + w, y, right));
        self.draw.triangles(&[[a, b, c], [a, c, d]]);
    }
    pub fn quad(&mut self, points: [[f32; 2]; 4], argb: u32) {
        let points = points.map(|p| self.put(p));
        self.draw.quad(points, argb);
    }
    /// A rectangle whose corners are rounded by `radius`.
    pub fn round(&mut self, rect: Rect, radius: f32, argb: u32) {
        let radius = radius.min(rect[2] / 2.0).min(rect[3] / 2.0);
        if radius < 0.5 {
            return self.rect(rect, argb);
        }
        if argb >> 24 == 0 {
            return;
        }
        const STEPS: usize = 5;
        let [x, y, w, h] = rect;
        let corners = [[x + w - radius, y + radius], [x + radius, y + radius], [x + radius, y + h - radius], [x + w - radius, y + h - radius]];
        let around: Vec<[f32; 2]> = (0..4 * (STEPS + 1))
            .map(|n| {
                let (corner, step) = (n / (STEPS + 1), n % (STEPS + 1));
                let turn = std::f32::consts::FRAC_PI_2 * (corner as f32 + step as f32 / STEPS as f32);
                self.put([corners[corner][0] + radius * turn.cos(), corners[corner][1] - radius * turn.sin()])
            })
            .collect();
        let middle = self.put([x + w / 2.0, y + h / 2.0]);
        let at = |pos: [f32; 2]| GuiVertex { pos, argb };
        let fan: Vec<_> = (0..around.len()).map(|n| [at(middle), at(around[n]), at(around[(n + 1) % around.len()])]).collect();
        self.draw.triangles(&fan);
    }
    pub fn line(&mut self, from: [f32; 2], to: [f32; 2], argb: u32, thick: f32) {
        let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
        let long = dx.hypot(dy);
        if long > 0.0 {
            let (nx, ny) = (-dy / long * thick / 2.0, dx / long * thick / 2.0);
            self.quad([[from[0] + nx, from[1] + ny], [from[0] - nx, from[1] - ny], [to[0] - nx, to[1] - ny], [to[0] + nx, to[1] + ny]], argb);
        }
    }
    pub fn clip<T>(&mut self, rect: Rect, with: impl FnOnce(&mut Pen) -> T) -> T {
        let rect = self.place(rect);
        let open = self.draw.push_clip(rect).is_ok();
        let out = with(self);
        if open {
            let _ = self.draw.pop_clip();
        }
        out
    }
    /// Picture `name` of the mod's own, `from` pixels large.
    pub fn picture(&mut self, name: &str, from: f32, rect: Rect, tint: Option<u32>) {
        let rect = self.place(rect);
        self.draw.sprite(&format!("dungeon:{name}"), [0.0, 0.0, from, from], rect, tint);
    }
    pub fn item(&mut self, stack: &ItemStack, [x, y]: [f32; 2], size: f32) {
        let at = self.put([x, y]);
        let size = size * self.scale;
        self.draw.item_stack(stack, at, size);
    }
    /// The face of a player, `size` large and turned by `turn` radians about its middle.
    pub fn face(&mut self, uuid: u128, middle: [f32; 2], size: f32, turn: f32, edge: u32) {
        let [x, y] = self.put(middle);
        let (cos, sin) = (turn.cos(), turn.sin());
        let half = size / 2.0 + 1.0;
        if edge >> 24 != 0 {
            let corner = |a: f32, b: f32| [middle[0] + a * cos - b * sin, middle[1] + a * sin + b * cos];
            self.quad([corner(-half, -half), corner(-half, half), corner(half, half), corner(half, -half)], edge);
        }
        let k = self.scale * size / 16.0;
        let face = GuiDraw::PlayerFace { uuid, x: -8, y: -8, size: 16, hat: true, flip: false, color: WHITE };
        let Some(pose) = pose([x, y], turn, k) else { return };
        let _ = self.draw.gui_paint(&[GuiDraw::Push(pose), face, GuiDraw::Pop]);
    }
    fn span_width(&self, span: &Span) -> f32 {
        self.draw.text_width(&span.text) + if span.bold { span.text.chars().count() as f32 } else { 0.0 }
    }
    /// The width of a text with `§` codes.
    pub fn width(&self, text: &str) -> f32 {
        if text.contains('§') { spans(text).iter().map(|s| self.span_width(s)).sum() } else { self.draw.text_width(text) }
    }
    /// Text with `§` codes, `argb` where they say nothing; gives where it ends.
    pub fn text_at(&mut self, text: &str, [mut x, y]: [f32; 2], argb: u32, scale: f32, shadow: bool) -> f32 {
        let whole = self.scale * scale;
        for span in spans(text) {
            let argb = span.rgb.map_or(argb, |rgb| argb & 0xFF00_0000 | rgb);
            let at = self.put([x, y]);
            x += self.span_width(&span) * scale;
            if span.bold || span.marks != [false; 4] {
                let mut style = TextStyle::default();
                style.bold = Some(span.bold);
                let [italic, underlined, struck, obfuscated] = span.marks.map(Some);
                (style.italic, style.underlined, style.strikethrough, style.obfuscated) = (italic, underlined, struck, obfuscated);
                let Some(pose) = pose(at, 0.0, whole) else { continue };
                let text = GuiDraw::Text { text: Text::literal(span.text).with_style(style), x: 0, y: 0, color: argb, shadow };
                let _ = self.draw.gui_paint(&[GuiDraw::Push(pose), text, GuiDraw::Pop]);
            } else if (whole - 1.0).abs() < 0.001 {
                self.draw.text(&span.text, at, argb, shadow);
            } else {
                self.draw.text_scaled(&span.text, at, argb, shadow, whole);
            }
        }
        x
    }
    pub fn text(&mut self, text: &str, at: [f32; 2], argb: u32) -> f32 {
        self.text_at(text, at, argb, 1.0, true)
    }
    /// With its middle at `x`.
    pub fn middle(&mut self, text: &str, [x, y]: [f32; 2], argb: u32, scale: f32) {
        let left = x - self.width(text) * scale / 2.0;
        self.text_at(text, [left, y], argb, scale, true);
    }
    /// Lines under one another, for the HUD; gives the room they take.
    pub fn lines(&mut self, lines: &[String]) -> [f32; 2] {
        let mut wide = 0f32;
        for (n, line) in lines.iter().enumerate() {
            wide = wide.max(self.text(line, [0.0, n as f32 * HEIGHT], WHITE));
        }
        [wide, lines.len() as f32 * HEIGHT]
    }
    /// The same, each line's middle at 0.
    pub fn centred(&mut self, lines: &[String]) -> [f32; 2] {
        for (n, line) in lines.iter().enumerate() {
            self.middle(line, [0.0, n as f32 * HEIGHT], WHITE, 1.0);
        }
        [lines.iter().map(|l| self.width(l)).fold(0.0, f32::max), lines.len() as f32 * HEIGHT]
    }
    /// `text` in lines no wider than `room`.
    pub fn wrap(&self, text: &str, room: f32) -> Vec<String> {
        let mut lines = vec![String::new()];
        for word in text.split_whitespace() {
            let line = lines.last_mut().expect("starts with one");
            let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if line.is_empty() || self.draw.text_width(&longer) <= room { *line = longer } else { lines.push(word.to_owned()) }
        }
        lines
    }
}

/// To move to `at`, then turn, then scale. Horizon's `GuiDraw::Push` takes these steps but leaves
/// their type out of what mods can name, so they are written in its own form and read back.
fn pose<T: Wire>([x, y]: [f32; 2], turn: f32, scale: f32) -> Option<T> {
    let mut out = Writer::new();
    out.put_len(3);
    for (kind, values) in [(0u32, &[x, y][..]), (2, &[turn]), (1, &[scale, scale])] {
        out.put(&kind);
        values.iter().for_each(|v| out.put(v));
    }
    Reader::decode(out.bytes()).ok()
}
#[cfg(test)]
#[test]
fn poses_are_what_horizon_reads() {
    let push = GuiDraw::Push(pose([1.0, 2.0], 0.5, 3.0).expect("the steps no longer read as Horizon writes them"));
    assert_eq!(format!("{push:?}"), "Push([Translate(1.0, 2.0), Rotate(0.5), Scale(3.0, 3.0)])");
}

/// A value on its way to another, quick at first.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ease {
    from: f32,
    to: f32,
    since: u64,
    pub value: f32,
}
impl Ease {
    pub fn at(value: f32) -> Self {
        Self { from: value, to: value, since: 0, value }
    }
    pub fn go(&mut self, to: f32, now: u64, time: u64) -> f32 {
        if to != self.to {
            (self.from, self.to, self.since) = (self.value, to, now);
        }
        let done = (now.saturating_sub(self.since) as f32 / time as f32).min(1.0);
        self.value = if done >= 1.0 { self.to } else { self.from + (self.to - self.from) * (1.0 - (1.0 - done).powi(2)) };
        self.value
    }
}