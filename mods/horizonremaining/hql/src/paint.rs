//! Plain, flat controls in GUI pixels, in the launcher's colours. Every control drawn also
//! leaves the zone a click on it lands in.

use mod_api::text::TextStyle;
use mod_api::{DrawContext, Text};
use std::cell::Cell;

pub type Rect = [f32; 4];

pub const WHITE: u32 = 0xFFFF_FFFF;
pub const SOFT: u32 = 0xFFC4_B1A5;
pub const FAINT: u32 = 0xFF8F_7A6E;
pub const ORANGE: u32 = 0xFFE5_7E2E;
pub const PEACH: u32 = 0xFFF7_DCC9;
pub const RED: u32 = 0xFFFF_7B74;
pub const WELL: u32 = 0xFF1F_100A;
/// A panel that hides what is under it.
pub const FLOOR: u32 = 0xFF2A_1710;
pub const WINDOW: u32 = 0xF52A_1710;
pub const RAISED: u32 = 0xFF4E_3022;
pub const HOVERED: u32 = 0xFF64_4030;
pub const EDGE: u32 = 0xFF70_4B39;
pub const GOLD: u32 = 0xFFFF_C94A;
pub const LIT: u32 = 0xFF3A_2408;

pub fn inside([x, y, w, h]: Rect, [px, py]: [f32; 2]) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}
/// A projected point, from -1 to 1 across the screen and up it, in the pixels of a screen of `size`.
pub fn on_screen([x, y, ..]: [f32; 3], [w, h]: [f32; 2]) -> [f32; 2] {
    [(x + 1.0) / 2.0 * w, (1.0 - y) / 2.0 * h]
}
pub fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// `panel` but for the 16 pixel squares at `holes`, in boxes that never overlap.
pub fn around([x, y, w, h]: Rect, holes: &[[f32; 2]]) -> Vec<Rect> {
    let (right, bottom) = (x + w, y + h);
    let mut lines: Vec<f32> = holes.iter().flat_map(|hole| [hole[1], hole[1] + 16.0]).filter(|&l| l > y && l < bottom).collect();
    lines.extend([y, bottom]);
    lines.sort_by(f32::total_cmp);
    lines.dedup();
    let mut out = Vec::new();
    for band in lines.windows(2) {
        let (top, tall) = (band[0], band[1] - band[0]);
        let mut across: Vec<f32> = holes.iter().filter(|hole| hole[1] <= top && hole[1] + 16.0 > top).map(|hole| hole[0]).collect();
        across.sort_by(f32::total_cmp);
        let mut from = x;
        for hole in across {
            if hole > from {
                out.push([from, top, hole.min(right) - from, tall]);
            }
            from = from.max(hole + 16.0);
        }
        if from < right {
            out.push([from, top, right - from, tall]);
        }
    }
    out
}

const CODES: [u32; 16] = [
    0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xFFAA00, 0xAAAAAA, 0x555555, 0x5555FF,
    0x55FF55, 0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
];

/// A run of text of one look.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub rgb: u32,
    /// Bold, italic, underlined, struck through, obfuscated.
    pub marks: [bool; 5],
}

/// `text` cut at its `§` codes.
pub fn spans(text: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut now = Span { text: String::new(), rgb: 0xFFFFFF, marks: [false; 5] };
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '§' {
            now.text.push(c);
            continue;
        }
        let Some(code) = chars.next().map(|c| c.to_ascii_lowercase()) else { break };
        if !now.text.is_empty() {
            out.push(now.clone());
            now.text.clear();
        }
        if let Some(n) = code.to_digit(16) {
            (now.rgb, now.marks) = (CODES[n as usize], [false; 5]);
        } else if let Some(mark) = "lonmk".find(code) {
            now.marks[mark] = true;
        } else if code == 'r' {
            (now.rgb, now.marks) = (0xFFFFFF, [false; 5]);
        }
    }
    if !now.text.is_empty() {
        out.push(now);
    }
    out
}

/// The code of the game's colour nearest to `rgb`.
pub fn code(rgb: u32) -> char {
    let far = |of: u32| -> i32 { [16, 8, 0].iter().map(|at| ((rgb >> at & 0xFF) as i32 - (of >> at & 0xFF) as i32).pow(2)).sum() };
    let n = (0..CODES.len()).min_by_key(|&n| far(CODES[n])).unwrap_or(15);
    char::from_digit(n as u32, 16).unwrap_or('f')
}

/// A tooltip line.
pub fn styled(line: &str) -> Text {
    spans(line).into_iter().fold(Text::literal(""), |text, span| {
        let mut style = TextStyle::default();
        style.color = Some(format!("#{:06X}", span.rgb));
        let [bold, italic, underlined, struck, obfuscated] = span.marks.map(Some);
        (style.bold, style.italic, style.underlined) = (bold, italic, underlined);
        (style.strikethrough, style.obfuscated) = (struck, obfuscated);
        text.append(Text::literal(span.text).with_style(style))
    })
}

/// The game's own panel, slots, the lines between them, and what it writes with on a panel.
pub const PANEL: u32 = 0xFFC6_C6C6;
/// What is at the bottom of a window, under its blocks.
pub const DEEP: u32 = 0xFF10_0804;
pub const HOLE: u32 = 0xFF8B_8B8B;
pub const LINE: u32 = 0xFF55_5555;
pub const INK: u32 = 0xFF40_4040;
/// What is behind a window of the mod's, and a button that can't be pressed: its edge and itself.
pub const SHADE: u32 = 0xB010_0804;
pub const OFF_EDGE: u32 = 0xFF45_2D21;
pub const OFF: u32 = 0xFF2E_1C14;
/// The mod's own colours: those a theme changes, whatever shows through them.
const OWN: [u32; 14] = [ORANGE, PEACH, SOFT, FAINT, EDGE, RAISED, HOVERED, WELL, WINDOW, LIT, SHADE, OFF_EDGE, OFF, 0x1A0E09];
/// What stands for one of the mod's colours among the game's own greys.
fn plain(colour: u32) -> u32 {
    let greys = [0xFFFFFF, 0xFFFFFF, 0xE0E0E0, 0x8B8B8B, 0xA0A0A0, 0x6F6F6F, 0x8B8B8B, 0x000000, 0x2B2B2B, 0x3A3A3A, 0x101010, 0x505050, 0x383838, 0x101010];
    let own = OWN.iter().position(|own| (own ^ colour) & 0xFF_FFFF == 0);
    own.map_or(colour, |n| colour & 0xFF00_0000 | greys[n])
}

/// What the mod is painted in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Theme {
    #[default]
    Own,
    /// The game's greys; its own containers are left as they are.
    Vanilla,
    /// Another colour in the place of the orange, and all the others after it.
    Of(u32),
}
/// The place of the one there is until the player chooses.
pub const VANILLA: usize = 1;
/// The player's own colour until they mix one: that of the default theme, which it then looks like.
pub const UNMIXED: u32 = PRESETS[VANILLA].2;
/// The theme at `n`; past the presets, the player's own.
pub fn theme(n: usize, accent: u32) -> Theme {
    PRESETS.get(n).map_or(if accent == UNMIXED { Theme::Vanilla } else { Theme::Of(accent) }, |p| p.1)
}
/// The theme at `n` as Mod Menu reads it: "own", "vanilla" or its colour.
pub fn told(n: usize, accent: u32) -> String {
    match theme(n, accent) {
        Theme::Own => "own".into(),
        Theme::Vanilla => "vanilla".into(),
        Theme::Of(colour) => format!("#{:06x}", colour & 0xFF_FFFF),
    }
}
/// The themes to choose from: a name, the theme, and the colour that stands for it.
pub const PRESETS: [(&str, Theme, u32); 11] = [
    ("horizon", Theme::Own, ORANGE),
    ("vanilla", Theme::Vanilla, 0xFFC6_C6C6),
    ("red", Theme::Of(0xFFE0_453A), 0xFFE0_453A),
    ("gold", Theme::Of(0xFFE6_B52E), 0xFFE6_B52E),
    ("green", Theme::Of(0xFF4C_C35A), 0xFF4C_C35A),
    ("cyan", Theme::Of(0xFF2E_C4D6), 0xFF2E_C4D6),
    ("blue", Theme::Of(0xFF4A_86F0), 0xFF4A_86F0),
    ("purple", Theme::Of(0xFF9A_5CF0), 0xFF9A_5CF0),
    ("pink", Theme::Of(0xFFF0_62B0), 0xFFF0_62B0),
    ("night", Theme::Of(0xFF8E_9AB8), 0xFF8E_9AB8),
    ("mint", Theme::Of(0xFF5F_D3A6), 0xFF5F_D3A6),
];
thread_local! {
    static THEME: Cell<Theme> = const { Cell::new(Theme::Own) };
}
pub fn set_theme(theme: Theme) {
    THEME.set(theme);
}
/// One of the mod's colours as the theme has it; any other stays as it is.
pub fn ink(colour: u32) -> u32 {
    match THEME.get() {
        Theme::Own => colour,
        Theme::Vanilla => plain(colour),
        Theme::Of(accent) if (ORANGE ^ colour) & 0xFF_FFFF == 0 => colour & 0xFF00_0000 | accent & 0xFF_FFFF,
        Theme::Of(accent) if OWN.iter().any(|own| (own ^ colour) & 0xFF_FFFF == 0) => {
            let ([h, strong, _], [_, s, l]) = (hsl(accent), hsl(colour));
            colour & 0xFF00_0000 | from_hsl([h, s * (strong / 0.78).min(1.0), l]) & 0xFF_FFFF
        }
        Theme::Of(_) => colour,
    }
}
/// Hue, saturation and lightness, each from 0 to 1.
pub fn hsl(colour: u32) -> [f32; 3] {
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
pub fn from_hsl([h, s, l]: [f32; 3]) -> u32 {
    let part = |n: f32| {
        let k = (n + h * 12.0).rem_euclid(12.0);
        let value = l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        (value * 255.0).round().clamp(0.0, 255.0) as u32
    };
    0xFF00_0000 | part(0.0) << 16 | part(8.0) << 8 | part(4.0)
}

pub struct Painter<'a, A> {
    pub draw: &'a mut dyn DrawContext,
    pub mouse: [f32; 2],
    /// What each control does, in drawing order: the last one under the pointer wins.
    pub zones: &'a mut Vec<(Rect, A)>,
    /// Draws in the game's own greys, not the mod's colours.
    pub plain: bool,
}

impl<A> Painter<'_, A> {
    pub fn width(&self, text: &str) -> f32 {
        self.draw.text_width(text)
    }
    pub fn text(&mut self, text: &str, x: f32, y: f32, colour: u32) {
        self.draw.text(text, [x, y], self.ink(colour), colour != INK);
    }
    /// `text` cut to `room`, with dots when it lost something.
    pub fn fit(&self, text: &str, room: f32) -> String {
        if self.width(text) <= room {
            return text.to_owned();
        }
        let mut short: String = text.to_owned();
        while !short.is_empty() && self.width(&short) + self.width("...") > room {
            short.pop();
        }
        short.truncate(short.trim_end().len());
        short + "..."
    }
    pub fn centred(&mut self, text: &str, [x, y, w, h]: Rect, colour: u32) {
        let short = self.fit(text, w - 2.0);
        let left = x + ((w - self.width(&short)) / 2.0).floor();
        self.text(&short, left, y + ((h - 8.0) / 2.0).floor(), colour);
    }
    /// Text with `§` codes, cut to `room`.
    pub fn rich(&mut self, text: &str, mut x: f32, y: f32, room: f32) {
        let end = x + room;
        for span in spans(text) {
            let whole = self.width(&span.text) <= end - x;
            let short = self.fit(&span.text, end - x);
            // Item colours are made for a dark tooltip; black would vanish on it too.
            self.text(&short, x, y, 0xFF00_0000 | span.rgb);
            x += self.width(&short);
            if !whole {
                return;
            }
        }
    }
    /// `text` in lines no wider than `room`.
    pub fn wrap(&self, text: &str, room: f32) -> Vec<String> {
        let mut lines = vec![String::new()];
        for word in text.split_whitespace() {
            let line = lines.last_mut().expect("starts with one");
            let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if line.is_empty() || self.draw.text_width(&longer) <= room {
                *line = longer;
            } else {
                lines.push(word.to_owned());
            }
        }
        lines
    }

    /// `ours`, or `game` when drawing in the game's greys.
    pub fn either(&self, ours: u32, game: u32) -> u32 {
        if self.plain || THEME.get() == Theme::Vanilla { game } else { ours }
    }
    fn ink(&self, colour: u32) -> u32 {
        if self.plain { plain(colour) } else { ink(colour) }
    }
    pub fn hover(&self, rect: Rect) -> bool {
        inside(rect, self.mouse)
    }
    pub fn zone(&mut self, rect: Rect, action: A) {
        self.zones.push((rect, action));
    }
    pub fn fill(&mut self, rect: Rect, colour: u32) {
        self.draw.fill(rect, self.ink(colour));
    }
    /// A box with a one-pixel edge.
    pub fn framed(&mut self, [x, y, w, h]: Rect, edge: u32, fill: u32) {
        self.fill([x, y, w, h], edge);
        self.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], fill);
    }
    /// A button's box, `lit` when it is the chosen one.
    pub fn plate(&mut self, rect: Rect, lit: bool) {
        let (edge, fill) = match (lit, self.hover(rect)) {
            (true, _) => (ORANGE, RAISED),
            (_, true) => (ORANGE, HOVERED),
            _ => (EDGE, RAISED),
        };
        self.framed(rect, edge, fill);
    }
    pub fn button(&mut self, rect: Rect, label: &str, lit: bool, action: A) {
        self.plate(rect, lit);
        self.centred(label, rect, if lit { PEACH } else { WHITE });
        self.zone(rect, action);
    }
    pub fn disabled(&mut self, rect: Rect, label: &str) {
        self.framed(rect, OFF_EDGE, OFF);
        self.centred(label, rect, FAINT);
    }
    /// A triangle in the middle of a button, pointing left or right.
    pub fn turn(&mut self, rect: Rect, left: bool, action: A) {
        self.plate(rect, false);
        let (x, y) = (rect[0] + (rect[2] / 2.0).floor() - 2.0, rect[1] + (rect[3] / 2.0).floor());
        for i in 0..4 {
            let i = i as f32;
            let tall = if left { i } else { 3.0 - i };
            self.fill([x + i, y - tall - 0.5, 1.0, 2.0 * tall + 1.0], WHITE);
        }
        self.zone(rect, action);
    }
    /// From what a recipe takes to what it gives, 16 by 9.
    pub fn arrow(&mut self, x: f32, y: f32) {
        self.fill([x, y + 3.0, 11.0, 3.0], SOFT);
        for i in 0..5 {
            let i = i as f32;
            self.fill([x + 11.0 + i, y + i, 1.0, 9.0 - 2.0 * i], SOFT);
        }
    }
    /// The sign of settings, 10 by 10, its middle in `hole`.
    pub fn gear(&mut self, x: f32, y: f32, colour: u32, hole: u32) {
        let teeth = [[4.0, 0.0, 2.0, 10.0], [0.0, 4.0, 10.0, 2.0]];
        let corners = [[1.0, 1.0, 2.0, 2.0], [7.0, 1.0, 2.0, 2.0], [1.0, 7.0, 2.0, 2.0], [7.0, 7.0, 2.0, 2.0]];
        for rect in teeth.into_iter().chain(corners).chain([[2.0, 2.0, 6.0, 6.0]]) {
            self.fill([x + rect[0], y + rect[1], rect[2], rect[3]], colour);
        }
        self.fill([x + 4.0, y + 4.0, 2.0, 2.0], hole);
    }
    /// The sign of a link, two rings of a chain, 9 by 5.
    pub fn link(&mut self, x: f32, y: f32, colour: u32) {
        let rings = [[1.0, 0.0, 3.0, 1.0], [5.0, 0.0, 3.0, 1.0], [1.0, 4.0, 3.0, 1.0], [5.0, 4.0, 3.0, 1.0]];
        for rect in rings.into_iter().chain([[0.0, 1.0, 1.0, 3.0], [8.0, 1.0, 1.0, 3.0], [3.0, 2.0, 3.0, 1.0]]) {
            self.fill([x + rect[0], y + rect[1], rect[2], rect[3]], colour);
        }
    }
    /// The sign of what unfolds, 7 by 7: down when it is open, else to the right.
    pub fn unfold(&mut self, x: f32, y: f32, open: bool, colour: u32) {
        for i in 0..4 {
            let i = i as f32;
            let rect = if open { [x + i, y + 1.0 + i, 7.0 - 2.0 * i, 1.0] } else { [x + 1.0 + i, y + i, 1.0, 7.0 - 2.0 * i] };
            self.fill(rect, colour);
        }
    }
    /// The sign of a search, 8 by 8.
    pub fn glass(&mut self, x: f32, y: f32, colour: u32) {
        for rect in [[1.0, 0.0, 3.0, 1.0], [1.0, 4.0, 3.0, 1.0], [0.0, 1.0, 1.0, 3.0], [4.0, 1.0, 1.0, 3.0]] {
            self.fill([x + rect[0], y + rect[1], rect[2], rect[3]], colour);
        }
        for i in 0..3 {
            self.fill([x + 4.0 + i as f32, y + 4.0 + i as f32, 1.0, 1.0], colour);
        }
    }
}
