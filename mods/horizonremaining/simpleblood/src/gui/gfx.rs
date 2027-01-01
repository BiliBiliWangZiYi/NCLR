//! `Gfx.java`: what the settings screen draws with.

use mod_api::client::hud_layout::Blend;
use mod_api::{ClientHost, DrawContext, GuiDraw, Identifier, SoundPlay, Text};

/// What a widget needs beside its own state: the font, the keyboard's clipboard, the sounds.
#[derive(Clone, Copy)]
pub struct Cx<'a> {
    pub host: &'a dyn ClientHost,
    pub width: i32,
    pub height: i32,
}

impl Cx<'_> {
    pub fn text_width(&self, s: &str) -> i32 {
        if s.is_empty() { 0 } else { self.host.text_width(&Text::literal(s)).unwrap_or(0) }
    }
    /// `Font.plainSubstrByWidth`
    pub fn cut(&self, s: &str, width: i32) -> String {
        let mut out = String::new();
        for c in s.chars() {
            out.push(c);
            if self.text_width(&out) > width {
                out.pop();
                break;
            }
        }
        out
    }
    /// `Widgets.click`
    pub fn click(&self) {
        self.sound(1.0, 0.25);
    }
    /// The button click at a pitch and a volume (`SimpleSoundInstance.forUI`: a quarter).
    pub fn sound(&self, pitch: f32, volume: f32) {
        let mut play = SoundPlay::ui("minecraft:ui.button.click");
        play.pitch = pitch;
        play.volume = volume;
        self.host.play_local_sound(&play, 0);
    }
}

/// `Lang.t`
pub fn t(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key.to_owned())
}

/// `Lang.t` with arguments: `%s` and `%d` in order, `%%` a percent sign.
pub fn tf(host: &dyn ClientHost, key: &str, args: &[&str]) -> String {
    fill_in(&t(host, key), args)
}

fn fill_in(text: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let (mut rest, mut next) = (text, 0);
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        let digits = tail.chars().take_while(char::is_ascii_digit).count();
        let (which, spec) = match tail[digits..].strip_prefix('$') {
            Some(after) if digits > 0 => (tail[..digits].parse::<usize>().ok().map(|n| n.wrapping_sub(1)), after),
            _ => (None, tail),
        };
        match spec.chars().next() {
            Some('%') => out.push('%'),
            Some('s' | 'd') => {
                let index = which.unwrap_or_else(|| {
                    next += 1;
                    next - 1
                });
                match args.get(index) {
                    Some(arg) => out.push_str(arg),
                    // `IllegalFormatException`: the text as it is.
                    None => return text.to_owned(),
                }
            }
            _ => return text.to_owned(),
        }
        rest = &spec[1..];
    }
    out + rest
}

pub struct Gfx<'a, 'h> {
    pub cx: Cx<'h>,
    pub draw: &'a mut dyn DrawContext,
}

impl Gfx<'_, '_> {
    pub fn width(&self) -> i32 {
        self.cx.width
    }
    pub fn height(&self) -> i32 {
        self.cx.height
    }
    pub fn text_width(&self, s: &str) -> i32 {
        self.cx.text_width(s)
    }
    fn paint(&mut self, draw: GuiDraw) {
        let _ = self.draw.gui_paint(&[draw]);
    }
    pub fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: u32) {
        if x1 > x0 && y1 > y0 && color >> 24 != 0 {
            self.paint(GuiDraw::Fill { x0, y0, x1, y1, color });
        }
    }
    pub fn gradient(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, top: u32, bottom: u32) {
        if x1 > x0 && y1 > y0 {
            self.paint(GuiDraw::FillGradient { x0, y0, x1, y1, top, bottom });
        }
    }
    pub fn outline(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, argb: u32) {
        self.fill(x1, y1, x2, y1 + 1, argb);
        self.fill(x1, y2 - 1, x2, y2, argb);
        self.fill(x1, y1 + 1, x1 + 1, y2 - 1, argb);
        self.fill(x2 - 1, y1 + 1, x2, y2 - 1, argb);
    }
    pub fn bevel(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, light: u32, dark: u32) {
        self.fill(x1, y1, x2, y1 + 1, light);
        self.fill(x1, y1, x1 + 1, y2, light);
        self.fill(x1, y2 - 1, x2, y2, dark);
        self.fill(x2 - 1, y1, x2, y2, dark);
    }
    pub fn text(&mut self, s: &str, x: i32, y: i32, color: u32) {
        if color >> 24 != 0 && !s.is_empty() {
            self.paint(GuiDraw::Text { text: Text::literal(s), x, y, color, shadow: true });
        }
    }
    pub fn text_centered(&mut self, s: &str, cx: i32, y: i32, color: u32) {
        self.text(s, cx - self.text_width(s) / 2, y, color);
    }
    pub fn text_right(&mut self, s: &str, right: i32, y: i32, color: u32) {
        self.text(s, right - self.text_width(s), y, color);
    }
    pub fn text_clipped(&mut self, s: &str, x: i32, y: i32, most: i32, color: u32) {
        if self.text_width(s) <= most {
            return self.text(s, x, y, color);
        }
        let cut = self.cx.cut(s, (most - self.text_width("...")).max(0));
        self.text(&(cut + "..."), x, y, color);
    }
    pub fn wrap(&self, s: &str, width: i32) -> Vec<String> {
        if s.is_empty() {
            return Vec::new();
        }
        let lines = self.cx.host.text_split(&Text::literal(s), width).unwrap_or_default();
        lines.iter().map(|l| self.cx.host.text_string(l).unwrap_or_else(|_| l.plain())).collect()
    }
    pub fn sprite(&mut self, sprite: &'static str, x: i32, y: i32, w: i32, h: i32) {
        if w > 0 && h > 0 {
            let blend = Blend::Textured;
            self.paint(GuiDraw::Sprite { sprite: sprite.into(), x, y, w, h, region: None, color: u32::MAX, blend });
        }
    }
    /// An item by its id; false when there is none.
    pub fn item(&mut self, id: &str, x: i32, y: i32) -> bool {
        let key = Identifier::parse(id).ok().and_then(|id| self.cx.host.item_key(&id));
        key.is_some_and(|key| self.draw.item(key, [x as f32, y as f32], 16.0))
    }
    pub fn slot(&mut self, x: i32, y: i32) {
        self.fill(x, y, x + 18, y + 18, 0xFF8B8B8B);
        self.fill(x, y, x + 17, y + 1, 0xFF373737);
        self.fill(x, y, x + 1, y + 17, 0xFF373737);
        self.fill(x + 1, y + 17, x + 18, y + 18, 0xFFFFFFFF);
        self.fill(x + 17, y + 1, x + 18, y + 18, 0xFFFFFFFF);
    }
    pub fn button(&mut self, x: i32, y: i32, w: i32, h: i32, enabled: bool, hovered: bool) {
        let sprite = match (enabled, hovered) {
            (false, _) => "widget/button_disabled",
            (_, true) => "widget/button_highlighted",
            _ => "widget/button",
        };
        self.sprite(sprite, x, y, w, h);
    }
    pub fn text_field(&mut self, x: i32, y: i32, w: i32, h: i32, focused: bool) {
        self.sprite(if focused { "widget/text_field_highlighted" } else { "widget/text_field" }, x, y, w, h);
    }
    pub fn checkbox(&mut self, x: i32, y: i32, size: i32, on: bool, hovered: bool) {
        let sprite = match (on, hovered) {
            (true, true) => "widget/checkbox_selected_highlighted",
            (true, false) => "widget/checkbox_selected",
            (false, true) => "widget/checkbox_highlighted",
            _ => "widget/checkbox",
        };
        self.sprite(sprite, x, y, size, size);
    }
    pub fn scrollbar(&mut self, x: i32, y: i32, w: i32, track: i32, thumb_y: i32, thumb: i32) {
        self.sprite("widget/scroller_background", x, y, w, track);
        self.sprite("widget/scroller", x, thumb_y, w, thumb);
    }
    /// Draws `f` cut to the box.
    pub fn scissor(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, f: impl FnOnce(&mut Self)) {
        let rect = [x1 as f32, y1 as f32, (x2 - x1).max(0) as f32, (y2 - y1).max(0) as f32];
        let clipped = self.draw.push_clip(rect).is_ok();
        f(self);
        if clipped {
            let _ = self.draw.pop_clip();
        }
    }
    pub fn tooltip(&mut self, lines: &[String], mx: i32, my: i32) {
        if !lines.is_empty() {
            let lines: Vec<Text> = lines.iter().map(Text::literal).collect();
            let _ = self.draw.gui_tooltip(&lines, [mx as f32, my as f32]);
        }
    }
}

fn round(v: f32) -> i32 {
    (v + 0.5).floor() as i32
}

pub fn alpha(argb: u32, mul: f32) -> u32 {
    let a = round((argb >> 24) as f32 * mul).clamp(0, 255) as u32;
    a << 24 | argb & 0xFF_FFFF
}

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    [24, 16, 8, 0].into_iter().fold(0, |out, shift| {
        let (x, y) = ((a >> shift & 0xFF) as f32, (b >> shift & 0xFF) as f32);
        out | (round(x + (y - x) * t) as u32) << shift
    })
}

pub fn scale(rgb: u32, f: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |out, shift| {
        out | (round((rgb >> shift & 0xFF) as f32 * f).min(255) as u32) << shift
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn arguments_go_in() {
        assert_eq!(super::fill_in("%s of %d (100%%)", &["1", "2"]), "1 of 2 (100%)");
        assert_eq!(super::fill_in("%2$s %1$s", &["a", "b"]), "b a");
        assert_eq!(super::fill_in("100% sure", &[]), "100% sure");
    }
}
