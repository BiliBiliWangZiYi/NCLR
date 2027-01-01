//! `ColourPicker.java`: the panel a colour is picked in.

use std::rc::Rc;

use super::gfx::{Cx, Gfx, alpha, t};
use super::widget::{Key, Kind, LEFT, Set, TEXT, TEXT_DIM, W, WARN, anim};

const CELLS: i32 = 16;
const CELL: i32 = 6;
const GRID: i32 = CELLS * CELL;
const PRESETS: [i32; 16] = [
    0x7A0F0F, 0x660303, 0x4A1414, 0x8A1A1A, 0xC8281E, 0x3B7A2A, 0x7FCF4E, 0x5E1C82, 0x0F4B58, 0xF5A623, 0xD3540A,
    0xC9C2A8, 0x8C8C8C, 0xEDF4FA, 0x101828, 0x2FAF9E,
];

pub struct ColourPicker {
    original: i32,
    apply: Set<i32>,
    hsv: [f32; 3],
    /// The hex field, Cancel and Done.
    root: W,
    grid: [i32; 2],
    hue: [i32; 2],
    drag_grid: bool,
    drag_hue: bool,
    open: f32,
    note: Option<String>,
    title: String,
    quick: String,
}

impl ColourPicker {
    pub fn new(cx: &Cx, rgb: i32, apply: Set<i32>, note: Option<String>) -> Self {
        let original = rgb & 0xFF_FFFF;
        let mut root = W::container();
        (root.w, root.h) = (224, if note.is_none() { 166 } else { 196 });
        let (typed, cancelled) = (apply.clone(), apply.clone());
        let mut hex = W::field(String::new(), &format!("#{original:06X}"), None);
        if let Kind::Field(f) = &mut hex.kind {
            f.most = 7;
            f.change = Some(Rc::new(move |s: String| {
                if let Some(v) = parse(&s) {
                    super::act(super::Act::Hsv(v));
                    typed(v);
                }
            }));
        }
        root.add(hex);
        root.add(W::button(
            t(cx.host, "simpleblood.colour_picker.cancel"),
            Rc::new(move || {
                cancelled(original);
                super::act(super::Act::ClosePicker);
            }),
        ));
        root.add(W::button(t(cx.host, "simpleblood.colour_picker.done"), Rc::new(|| super::act(super::Act::ClosePicker))).accent(true));
        let mut out = ColourPicker {
            original,
            apply,
            hsv: to_hsv(rgb),
            root,
            grid: [0; 2],
            hue: [0; 2],
            drag_grid: false,
            drag_hue: false,
            open: 0.0,
            note,
            title: t(cx.host, "simpleblood.colour_picker.pick_a_colour"),
            quick: t(cx.host, "simpleblood.colour_picker.quick_picks"),
        };
        out.layout(cx.width, cx.height);
        out
    }

    pub fn layout(&mut self, width: i32, height: i32) {
        let r = &mut self.root;
        (r.x, r.y) = ((width - r.w) / 2, (height - r.h) / 2);
        self.grid = [r.x + 10, r.y + 22];
        self.hue = [self.grid[0] + GRID + 8, self.grid[1]];
        let left = self.hue[0] + 22;
        let bottom = r.y + r.h - 26;
        let places = [[left, self.grid[1], 80, 18], [left, bottom, 38, 18], [left + 42, bottom, 38, 18]];
        for (kid, [x, y, w, h]) in r.kids.iter_mut().zip(places) {
            (kid.x, kid.y, kid.w, kid.h) = (x, y, w, h);
        }
    }

    /// A colour typed in as text.
    pub fn typed(&mut self, rgb: i32) {
        self.hsv = to_hsv(rgb);
    }

    fn push(&mut self) {
        let v = from_hsv(self.hsv);
        if let Kind::Field(f) = &mut self.root.kids[0].kind {
            f.put(&format!("#{v:06X}"));
        }
        (self.apply)(v);
    }

    /// The ids under the mouse: it covers the whole screen (`contains` is always true).
    pub fn hovered(&mut self, mx: f64, my: f64) -> Vec<u64> {
        let kids = self.root.kids.iter_mut().rev().map(|k| k.hovered(mx, my)).find(|p| !p.is_empty());
        std::iter::once(self.root.id).chain(kids.unwrap_or_default()).collect()
    }

    pub fn render(&mut self, g: &mut Gfx, mx: i32, my: i32, dt: f32) {
        self.open = anim::approach(self.open, 1.0, dt * 14.0);
        let a = anim::ease_out(self.open);
        let (x, y, w, h) = (self.root.x, self.root.y, self.root.w, self.root.h);
        let ([gx, gy], [hx, hy]) = (self.grid, self.hue);
        g.fill(0, 0, g.width(), g.height(), alpha(0xFF000000, 0.45 * a));
        g.fill(x, y, x + w, y + h, alpha(0xFF101010, 0.96 * a));
        g.bevel(x, y, x + w, y + h, alpha(0xFFFFFFFF, 0.25 * a), alpha(0xFF000000, 0.8 * a));
        g.text(&self.title, x + 10, y + 8, alpha(TEXT, a));
        let solid = |rgb: i32| alpha(0xFF000000 | rgb as u32, a);
        let [hue, sat, val] = self.hsv;
        for j in 0..CELLS {
            for i in 0..CELLS {
                let (s, v) = ((i as f32 + 0.5) / CELLS as f32, 1.0 - (j as f32 + 0.5) / CELLS as f32);
                let (cx, cy) = (gx + i * CELL, gy + j * CELL);
                g.fill(cx, cy, cx + CELL, cy + CELL, solid(from_hsv([hue, s, v])));
            }
        }
        let near = |v: f32| (v * (CELLS - 1) as f32 + 0.5).floor() as i32 * CELL;
        let (sx, sy) = (gx + near(sat), gy + near(1.0 - val));
        g.outline(sx - 1, sy - 1, sx + CELL + 1, sy + CELL + 1, alpha(0xFFFFFFFF, a));
        g.outline(sx - 2, sy - 2, sx + CELL + 2, sy + CELL + 2, alpha(0xFF000000, a));
        for j in 0..CELLS {
            let c = from_hsv([(j as f32 + 0.5) / CELLS as f32, 1.0, 1.0]);
            g.fill(hx, hy + j * CELL, hx + 12, hy + (j + 1) * CELL, solid(c));
        }
        let hi = ((hue * CELLS as f32) as i32).min(CELLS - 1);
        g.outline(hx - 1, hy + hi * CELL - 1, hx + 13, hy + (hi + 1) * CELL + 1, alpha(0xFFFFFFFF, a));
        let (px, py) = (hx + 22, gy + 24);
        g.fill(px, py, px + 80, py + 22, alpha(0xFF000000, a));
        g.fill(px + 1, py + 1, px + 79, py + 21, solid(from_hsv(self.hsv)));
        g.fill(px + 1, py + 1, px + 79, py + 2, alpha(0xFFFFFFFF, 0.2 * a));
        g.text(&self.quick, px, py + 28, alpha(TEXT_DIM, a));
        for (i, preset) in PRESETS.into_iter().enumerate() {
            let [sx, sy] = quick(px, py, i);
            let over = mx >= sx && mx < sx + 9 && my >= sy && my < sy + 9;
            g.fill(sx, sy, sx + 9, sy + 9, alpha(if over { 0xFFFFFFFF } else { 0xFF000000 }, a));
            g.fill(sx + 1, sy + 1, sx + 8, sy + 8, solid(preset));
        }
        if let Some(note) = &self.note {
            let ny = gy + GRID + 6;
            g.fill(x + 10, ny - 2, x + 11, ny + 20, alpha(WARN, a));
            for (i, line) in g.wrap(note, w - 26).iter().take(2).enumerate() {
                g.text(line, x + 16, ny + i as i32 * 10, alpha(TEXT_DIM, a));
            }
        }
        for kid in &mut self.root.kids {
            kid.render(g, mx, my, dt);
        }
    }

    pub fn clicked(&mut self, cx: &Cx, mx: f64, my: f64, button: i32) {
        self.root.blur();
        self.click(cx, mx, my, button);
        self.root.kids.iter_mut().for_each(|k| k.focus_at(mx, my));
    }

    fn click(&mut self, cx: &Cx, mx: f64, my: f64, button: i32) {
        if self.root.kids.iter_mut().rev().any(|k| k.mouse_clicked(cx, mx, my, button)) || button != LEFT {
            return;
        }
        let inside = |[x, y]: [i32; 2], w: i32, h: i32| {
            mx >= x as f64 && mx < (x + w) as f64 && my >= y as f64 && my < (y + h) as f64
        };
        if inside(self.grid, GRID, GRID) {
            self.drag_grid = true;
            self.pick_grid(mx, my);
        } else if inside(self.hue, 12, GRID) {
            self.drag_hue = true;
            self.pick_hue(my);
        } else {
            let (px, py) = (self.hue[0] + 22, self.grid[1] + 24);
            if let Some(i) = (0..PRESETS.len()).find(|i| inside(quick(px, py, *i), 9, 9)) {
                self.hsv = to_hsv(PRESETS[i]);
                cx.click();
                self.push();
            }
        }
    }

    fn pick_grid(&mut self, mx: f64, my: f64) {
        let last = (CELLS - 1) as f64;
        let i = ((mx - self.grid[0] as f64) / CELL as f64).clamp(0.0, last) as i32;
        let j = ((my - self.grid[1] as f64) / CELL as f64).clamp(0.0, last) as i32;
        self.hsv[1] = i as f32 / (CELLS - 1) as f32;
        self.hsv[2] = 1.0 - j as f32 / (CELLS - 1) as f32;
        self.push();
    }
    fn pick_hue(&mut self, my: f64) {
        let j = ((my - self.hue[1] as f64) / CELL as f64).clamp(0.0, (CELLS - 1) as f64) as i32;
        self.hsv[0] = (j as f32 + 0.5) / CELLS as f32;
        self.push();
    }

    pub fn dragged(&mut self, cx: &Cx, mx: f64, my: f64) {
        if self.drag_grid {
            self.pick_grid(mx, my);
        } else if self.drag_hue {
            self.pick_hue(my);
        } else {
            self.root.mouse_dragged(cx, mx, my);
        }
    }
    pub fn released(&mut self, cx: &Cx) {
        (self.drag_grid, self.drag_hue) = (false, false);
        self.root.mouse_released(cx);
    }
    pub fn key(&mut self, cx: &Cx, key: Key) {
        if key.name == "escape" {
            (self.apply)(self.original);
            super::act(super::Act::ClosePicker);
        } else {
            self.root.key_pressed(cx, key);
        }
    }
    pub fn typed_char(&mut self, c: char) {
        self.root.char_typed(c);
    }
}

fn quick(px: i32, py: i32, i: usize) -> [i32; 2] {
    let i = i as i32;
    [px + i % 8 * 10, py + 38 + i / 8 * 10]
}

fn parse(s: &str) -> Option<i32> {
    let hex = s.strip_prefix('#').unwrap_or(s);
    (hex.len() == 6).then(|| i32::from_str_radix(hex, 16).ok()).flatten()
}

fn to_hsv(rgb: i32) -> [f32; 3] {
    let [r, g, b] = [16, 8, 0].map(|s| (rgb >> s & 0xFF) as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let mut h = 0.0;
    if d > 1e-5 {
        h = if max == r {
            (g - b) / d % 6.0
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        } / 6.0;
        if h < 0.0 {
            h += 1.0;
        }
    }
    [h, if max <= 1e-5 { 0.0 } else { d / max }, max]
}

fn from_hsv([h, s, v]: [f32; 3]) -> i32 {
    let h = (h % 1.0 + 1.0) % 1.0;
    let c = v * s;
    let hh = h * 6.0;
    let x = c * (1.0 - (hh % 2.0 - 1.0).abs());
    let rgb = match hh {
        ..1.0 => [c, x, 0.0],
        ..2.0 => [x, c, 0.0],
        ..3.0 => [0.0, c, x],
        ..4.0 => [0.0, x, c],
        ..5.0 => [x, 0.0, c],
        _ => [c, 0.0, x],
    };
    rgb.into_iter().fold(0, |out, p| out << 8 | ((p + v - c) * 255.0 + 0.5).floor() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_come_back() {
        for rgb in PRESETS {
            assert_eq!(from_hsv(to_hsv(rgb)), rgb);
        }
    }
}
