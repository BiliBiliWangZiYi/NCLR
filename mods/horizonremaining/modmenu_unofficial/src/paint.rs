//! Plain, flat controls in GUI pixels, in the launcher's colours: browns, orange and peach. Every control drawn also leaves the zone a click on it lands in.

use crate::model::{self, ICON, Icon, SPRITE, Translate};
use mod_api::DrawContext;
use std::cell::Cell;

pub type Rect = [f32; 4];

pub const WHITE: u32 = 0xFFFF_FFFF;
pub const SOFT: u32 = 0xFFC4_B1A5;
pub const FAINT: u32 = 0xFF8F_7A6E;
pub const ORANGE: u32 = 0xFFE5_7E2E;
pub const PEACH: u32 = 0xFFF7_DCC9;
pub const INK: u32 = 0xFF1B_0D07;
pub const GREEN: u32 = 0xFF4A_DE80;
pub const RED: u32 = 0xFFFF_7B74;
pub const GOLD: u32 = 0xFFFF_C15C;
pub const BLUE: u32 = 0xFF8F_B8FF;
const PANEL: u32 = 0x9A1B_0D07;
const TINT: u32 = 0x8C2E_1A11;
const RAISED: u32 = 0xFF4E_3022;
const HOVERED: u32 = 0xFF64_4030;
const EDGE: u32 = 0xFF70_4B39;

pub fn inside([x, y, w, h]: Rect, [px, py]: [f32; 2]) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    (0..4).fold(0, |out, i| {
        let part = |c: u32| ((c >> (i * 8)) & 0xFF) as f32;
        out | ((part(a) + (part(b) - part(a)) * t).round() as u32) << (i * 8)
    })
}

/// What the menu is painted in: its own colours, or the theme of HQL when that mod is there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Theme {
    #[default]
    Own,
    /// The game's greys.
    Vanilla,
    /// Another colour in the place of the orange, and all the browns after it.
    Of(u32),
}
impl Theme {
    /// As HQL writes it: "own", "vanilla" or "#rrggbb".
    pub fn read(text: &str) -> Option<Self> {
        match text.trim() {
            "own" => Some(Self::Own),
            "vanilla" => Some(Self::Vanilla),
            other => u32::from_str_radix(other.strip_prefix('#')?, 16).ok().filter(|c| *c <= 0xFF_FFFF).map(Self::Of),
        }
    }
}
/// The colours a theme changes, whatever shows through them, and the greys in their place.
const OWN: [(u32, u32); 15] = [
    (ORANGE, 0xFFFFFF),
    (PEACH, 0xDCDCDC),
    (SOFT, 0xE0E0E0),
    (FAINT, 0x9A9A9A),
    (INK, 0x101010),
    (TINT, 0x101010),
    (RAISED, 0x6F6F6F),
    (HOVERED, 0x8B8B8B),
    (EDGE, 0xA0A0A0),
    (0x2A_1710, 0x2B2B2B),
    (0x1F_100A, 0x000000),
    (0x45_2D21, 0x505050),
    (0x2E_1C14, 0x383838),
    (0x8A_4A1E, 0x4A6FB0),
    (0x10_0704, 0x101010),
];
thread_local! {
    static THEME: Cell<Theme> = const { Cell::new(Theme::Own) };
}
pub fn set_theme(theme: Theme) {
    THEME.set(theme);
}
/// One of the menu's colours as the theme has it; any other stays as it is.
pub fn ink(colour: u32) -> u32 {
    let own = OWN.iter().find(|own| (own.0 ^ colour) & 0xFF_FFFF == 0);
    match (THEME.get(), own) {
        (Theme::Own, _) | (_, None) => colour,
        (Theme::Vanilla, Some(own)) => colour & 0xFF00_0000 | own.1,
        (Theme::Of(accent), _) if (ORANGE ^ colour) & 0xFF_FFFF == 0 => colour & 0xFF00_0000 | accent & 0xFF_FFFF,
        (Theme::Of(accent), _) => {
            let ([h, strong, _], [_, s, l]) = (hsl(accent), hsl(colour));
            colour & 0xFF00_0000 | from_hsl([h, s * (strong / 0.78).min(1.0), l]) & 0xFF_FFFF
        }
    }
}/// Hue, saturation and lightness, each from 0 to 1.
fn hsl(colour: u32) -> [f32; 3] {
    let [r, g, b] = [16, 8, 0].map(|at| (colour >> at & 0xFF) as f32 / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (l, wide) = ((most + least) / 2.0, most - least);
    if wide == 0.0 {
        return [0.0, 0.0, l];
    }
    let sixth = match most {
        _ if most == r => ((g - b) / wide).rem_euclid(6.0),
        _ if most == g => (b - r) / wide + 2.0,
        _ => (r - g) / wide + 4.0,
    };
    [sixth / 6.0, wide / (1.0 - (2.0 * l - 1.0).abs()), l]
}
fn from_hsl([h, s, l]: [f32; 3]) -> u32 {
    let part = |n: f32| {
        let k = (n + h * 12.0).rem_euclid(12.0);
        let value = l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        (value * 255.0).round().clamp(0.0, 255.0) as u32
    };
    0xFF00_0000 | part(0.0) << 16 | part(8.0) << 8 | part(4.0)
}

pub struct Painter<'a, A> {
    pub draw: &'a mut dyn DrawContext,
    pub tr: &'a Translate<'a>,
    pub mouse: [f32; 2],
    /// What each control does, in drawing order: the last one under the pointer wins.
    pub zones: Vec<(Rect, A)>,
    pub tooltip: Option<String>,
    clip: Option<Rect>,
}

impl<'a, A> Painter<'a, A> {
    pub fn new(draw: &'a mut dyn DrawContext, tr: &'a Translate<'a>, mouse: [f32; 2]) -> Self {
        Self { draw, tr, mouse, zones: Vec::new(), tooltip: None, clip: None }
    }

    /// A box in one of the theme's colours.
    pub fn fill(&mut self, rect: Rect, colour: u32) {
        self.draw.fill(rect, ink(colour));
    }
    pub fn say(&self, key: &str) -> String {
        (self.tr)(key).unwrap_or_else(|| key.to_owned())
    }
    pub fn say_with(&self, key: &str, args: &[String]) -> String {
        model::fill(&self.say(key), args)
    }
    pub fn width(&self, text: &str) -> f32 {
        self.draw.text_width(text)
    }
    pub fn text(&mut self, text: &str, x: f32, y: f32, colour: u32) {
        self.draw.text(text, [x, y], ink(colour), false);
    }
    /// Text cut to `room`; gives the width it took.
    pub fn text_in(&mut self, text: &str, x: f32, y: f32, room: f32, colour: u32) -> f32 {
        let short = model::fit(text, room, &|s| self.draw.text_width(s));
        self.text(&short, x, y, colour);
        self.width(&short)
    }
    pub fn centred(&mut self, text: &str, [x, y, w, h]: Rect, colour: u32) {
        let short = model::fit(text, w - 4.0, &|s| self.draw.text_width(s));
        let left = x + ((w - self.width(&short)) / 2.0).floor();
        self.text(&short, left, y + ((h - 8.0) / 2.0).floor(), colour);
    }

    pub fn hover(&self, rect: Rect) -> bool {
        inside(rect, self.mouse) && self.clip.is_none_or(|clip| inside(clip, self.mouse))
    }
    /// Leaves a zone, cut to the part of it that shows.
    pub fn zone(&mut self, rect: Rect, action: A) {
        let rect = match self.clip {
            None => rect,
            Some([cx, cy, cw, ch]) => {
                let (x, y) = (rect[0].max(cx), rect[1].max(cy));
                let w = (rect[0] + rect[2]).min(cx + cw) - x;
                let h = (rect[1] + rect[3]).min(cy + ch) - y;
                [x, y, w, h]
            }
        };
        if rect[2] > 0.0 && rect[3] > 0.0 {
            self.zones.push((rect, action));
        }
    }
    /// Draws `inner` cut to `rect`.
    pub fn clipped(&mut self, rect: Rect, inner: impl FnOnce(&mut Self)) {
        if rect[2] <= 0.0 || rect[3] <= 0.0 || self.draw.push_clip(rect).is_err() {
            return;
        }
        let before = self.clip.replace(rect);
        inner(self);
        self.clip = before;
        // The clip pushed above is the one closed here.
        let _ = self.draw.pop_clip();
    }

    /// A box with a one-pixel edge.
    fn framed(&mut self, [x, y, w, h]: Rect, edge: u32, fill: u32) {
        self.fill([x, y, w, h], edge);
        self.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], fill);
    }
    /// The area a list scrolls in: darker, with a line above and below.
    pub fn panel(&mut self, [x, y, w, h]: Rect) {
        self.fill([x, y, w, h], PANEL);
        self.fill([x, y - 1.0, w, 1.0], EDGE);
        self.fill([x, y + h, w, 1.0], EDGE);
    }
    pub fn card(&mut self, rect: Rect, lit: bool) {
        if lit {
            self.framed(rect, ORANGE, 0xFF2A_1710);
        } else if self.hover(rect) {
            self.fill(rect, 0x5070_4B39);
        }
    }

    /// The game's own menu background, blurred as on every screen, tinted brown.
    pub fn backdrop(&mut self, [w, h]: [f32; 2], in_world: bool) {
        self.draw.blur_behind();
        self.draw.draw_menu_background([0.0, 0.0, w, h], in_world);
        self.fill([0.0, 0.0, w, h], TINT);
    }

    pub fn button(&mut self, rect: Rect, label: &str, action: A) {
        let (edge, fill) = if self.hover(rect) { (ORANGE, HOVERED) } else { (EDGE, RAISED) };
        self.framed(rect, edge, fill);
        self.centred(label, rect, WHITE);
        self.zone(rect, action);
    }
    pub fn disabled(&mut self, rect: Rect, label: &str) {
        self.framed(rect, 0xFF45_2D21, 0xFF2E_1C14);
        self.centred(label, rect, FAINT);
    }
    /// The orange one, for the main thing to do.
    pub fn primary(&mut self, rect: Rect, label: &str, action: A) {
        let fill = if self.hover(rect) { PEACH } else { ORANGE };
        self.framed(rect, fill, fill);
        self.centred(label, rect, INK);
        self.zone(rect, action);
    }
    /// The "configure" sign, three sliders, in the middle of `rect`.
    pub fn sliders(&mut self, [x, y, w, h]: Rect, colour: u32) {
        let (x, y) = (x + (w / 2.0).floor() - 5.0, y + (h / 2.0).floor() - 5.0);
        for (i, knob) in [6.0, 2.0, 5.0].into_iter().enumerate() {
            let y = y + i as f32 * 4.0;
            self.fill([x, y + 1.0, 10.0, 1.0], colour);
            self.fill([x + knob, y, 2.0, 3.0], colour);
        }
    }
    pub fn switch(&mut self, x: f32, y: f32, on: bool) {
        let (edge, fill) = if on { (ORANGE, ORANGE) } else { (EDGE, 0xFF2A_1710) };
        self.framed([x, y, 22.0, 12.0], edge, fill);
        let knob = if on { x + 12.0 } else { x + 2.0 };
        self.fill([knob, y + 2.0, 8.0, 8.0], if on { INK } else { SOFT });
    }
    pub fn slider(&mut self, [x, y, w, h]: Rect, at: f32) {
        let mid = y + (h / 2.0).floor() - 1.0;
        self.fill([x, mid, w, 2.0], EDGE);
        let knob = (at * (w - 4.0)).round();
        self.fill([x, mid, knob, 2.0], ORANGE);
        self.fill([x + knob, mid - 4.0, 4.0, 10.0], PEACH);
    }
    pub fn swatch(&mut self, rect: Rect, rgb: u32) {
        self.framed(rect, SOFT, SOFT);
        self.draw.fill([rect[0] + 1.0, rect[1] + 1.0, rect[2] - 2.0, rect[3] - 2.0], 0xFF00_0000 | rgb);
    }
    /// A small label on a tinted box; gives its width.
    pub fn badge(&mut self, x: f32, y: f32, label: &str, colour: u32) -> f32 {
        let w = self.width(label) + 6.0;
        let (edge, fill) = (mix(ink(0xFF2A_1710), colour, 0.5), mix(ink(0xFF2A_1710), colour, 0.18));
        self.framed([x, y, w, 12.0], edge, fill);
        self.text(label, x + 3.0, y + 2.0, colour);
        w
    }
    pub fn input(&mut self, rect: Rect, focused: bool) {
        self.framed(rect, if focused { ORANGE } else { EDGE }, 0xFF1F_100A);
    }
    /// A right- or down-pointing arrow in an 8 px box.
    pub fn arrow(&mut self, x: f32, y: f32, down: bool, colour: u32) {
        for i in 0..4 {
            let (i, long) = (i as f32, 7.0 - 2.0 * i as f32);
            let rect = if down { [x + i, y + 2.0 + i, long, 1.0] } else { [x + 2.0 + i, y + i, 1.0, long] };
            self.fill(rect, colour);
        }
    }
    /// The scroll bar of a list `content` high, at the right of `view`; gives its handle.
    pub fn bar(&mut self, [x, y, w, h]: Rect, content: f32, scroll: f32) -> Option<Rect> {
        if content <= h {
            return None;
        }
        let size = (h * h / content).clamp(12.0_f32.min(h), h);
        let top = y + ((h - size) * (scroll / (content - h))).round();
        let rect = [x + w - 3.0, top, 3.0, size];
        let colour = if self.hover([x + w - 5.0, top, 6.0, size]) { ORANGE } else { FAINT };
        self.fill(rect, colour);
        Some(rect)
    }

    /// A mod's icon, or a tile with its initial when it has none.
    pub fn icon(&mut self, icon: Option<&Icon>, name: &str, [x, y]: [f32; 2], size: f32) {
        if let Some(Icon::Sprite(sprite)) = icon {
            let whole = [0.0, 0.0, SPRITE as f32, SPRITE as f32];
            if self.draw.sprite(sprite, whole, [x, y, size, size], None) {
                return;
            }
        }
        let Some(Icon::Pixels(pixels)) = icon else {
            self.framed([x, y, size, size], EDGE, RAISED);
            let initial: String = name.chars().next().into_iter().flat_map(char::to_uppercase).collect();
            self.centred(&initial, [x, y, size, size], GOLD);
            return;
        };
        let cell = size / ICON as f32;
        for (row, line) in pixels.chunks_exact(ICON).enumerate() {
            let mut start = 0;
            while start < ICON {
                // One rectangle for a run of the same colour.
                let run = line[start..].iter().take_while(|&&p| p == line[start]).count();
                if line[start] >> 24 > 8 {
                    let rect = [x + start as f32 * cell, y + row as f32 * cell, run as f32 * cell, cell];
                    self.draw.fill(rect, line[start]);
                }
                start += run;
            }
        }
    }

    /// The tooltip, drawn last so nothing covers it.
    pub fn finish(mut self, [w, h]: [f32; 2]) -> Vec<(Rect, A)> {
        if let Some(tip) = self.tooltip.take() {
            let room = 200.0_f32.min(w - 24.0);
            let lines = model::wrap(&tip, room, &|s| self.draw.text_width(s));
            let wide = lines.iter().map(|l| self.width(l)).fold(0.0, f32::max) + 10.0;
            let high = lines.len() as f32 * 10.0 + 8.0;
            let x = (self.mouse[0] + 8.0).min(w - wide - 4.0).max(4.0);
            let y = (self.mouse[1] + 10.0).min(h - high - 4.0).max(4.0);
            self.framed([x, y, wide, high], EDGE, 0xFF1F_100A);
            for (i, line) in lines.iter().enumerate() {
                self.text(line, x + 5.0, y + 5.0 + i as f32 * 10.0, WHITE);
            }
        }
        self.zones
    }
}
