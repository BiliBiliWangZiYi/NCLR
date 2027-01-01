//! What is inside one window.

use super::*;

/// A window's picture shows only through the cells with this character, so menus and dialogs cover it.
pub(super) const HOLE: char = '\u{8}';
/// The colours a terminal starts with: a picture's, whatever its window's palette is.
pub(super) const PICTURE: [u32; 16] = [
    0xFFF0_F0F0, 0xFFF2_B233, 0xFFE5_7FD8, 0xFF99_B2F2, 0xFFDE_DE6C, 0xFF7F_CC19, 0xFFF2_B2CC, 0xFF4C_4C4C,
    0xFF99_9999, 0xFF4C_99B2, 0xFFB2_66E5, 0xFF33_66CC, 0xFF7F_664C, 0xFF57_A64E, 0xFFCC_4C4C, 0xFF11_1111,
];
/// The squares behind a picture's clear dots.
pub(super) const CLEAR: [u32; 2] = [0xFF2D_3338, 0xFF39_4147];

/// A window's inside as last received.
#[derive(Default)]
pub(super) struct View {
    pub(super) size: [i32; 2],
    pub(super) rows: Vec<Row>,
    pub(super) cursor: [i32; 4],
    pub(super) palette: Vec<u32>,
    pub(super) plates: Vec<Plate>,
    pub(super) place: Place,
    pub(super) picture: Picture,
    pub(super) map: Map,
    pub(super) chosen: String,
}

impl View {
    /// The cells the picture shows through, as pixels from the inside's corner: rows alike below each other are one.
    pub(super) fn holes(&self) -> Vec<[f32; 4]> {
        let mut holes: Vec<[f32; 4]> = Vec::new();
        for (y, row) in self.rows.iter().enumerate() {
            let y = y as f32 * CELL_H;
            let mut run: Option<[usize; 2]> = None;
            for (x, hole) in row.text.chars().map(|c| c == HOLE).chain([false]).enumerate() {
                match (hole, run) {
                    (true, None) => run = Some([x, x + 1]),
                    (true, Some([from, _])) => run = Some([from, x + 1]),
                    (false, Some([from, to])) => {
                        let (x, w) = (from as f32 * CELL_W, (to - from) as f32 * CELL_W);
                        match holes.iter_mut().find(|h| h[0] == x && h[2] == w && h[1] + h[3] == y) {
                            Some(above) => above[3] += CELL_H,
                            None => holes.push([x, y, w, CELL_H]),
                        }
                        run = None;
                    }
                    _ => {}
                }
            }
        }
        holes
    }

    /// What to fill for the part of the picture that can be seen, in pixels from the inside's corner.
    pub(super) fn picture_fills(&self) -> Vec<([f32; 4], u32)> {
        let mut out = Vec::new();
        let rows = &self.picture.rows;
        let columns = rows.iter().map(String::len).max().unwrap_or(0);
        if self.place.zoom.0 <= 0 || columns == 0 {
            return out;
        }
        let [left, top, dw] = [self.place.x, self.place.y, self.place.zoom].map(|v| v.0 as f32);
        let dh = dw * 1.5;
        for [hx, hy, hw, hh] in self.holes() {
            let (x0, y0) = (hx.max(left), hy.max(top));
            let (x1, y1) = ((hx + hw).min(left + columns as f32 * dw), (hy + hh).min(top + rows.len() as f32 * dh));
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            let mut fill = |a: [f32; 2], b: [f32; 2], colour: u32| {
                let (ax, ay, bx, by) = (a[0].max(x0), a[1].max(y0), b[0].min(x1), b[1].min(y1));
                if ax < bx && ay < by {
                    out.push(([ax, ay, bx - ax, by - ay], colour));
                }
            };
            let first = ((x0 - left) / dw) as usize;
            let last = (((x1 - left) / dw).ceil() as usize).min(columns);
            for y in ((y0 - top) / dh) as usize..(((y1 - top) / dh).ceil() as usize).min(rows.len()) {
                let row = rows[y].as_bytes();
                let dot = |x: usize| row.get(x).and_then(|b| (*b as char).to_digit(16));
                let (py, mut x) = (top + y as f32 * dh, first);
                while x < last {
                    let (from, colour) = (x, dot(x));
                    // Clear dots are squares by turns.
                    while x < last && dot(x) == colour && (colour.is_some() || x == from) {
                        x += 1;
                    }
                    let colour = colour.map_or(CLEAR[(from + y) % 2], |c| PICTURE[c as usize]);
                    fill([left + from as f32 * dw, py], [left + x as f32 * dw, py + dh], colour);
                }
            }
        }
        out
    }

    pub(super) fn colour(&self, hex: u8) -> u32 {
        let i = (hex as char).to_digit(16).unwrap_or(0) as usize;
        self.palette.get(i).copied().unwrap_or(if i == 15 { 0xFF11_1111 } else { 0xFFF0_F0F0 })
    }

    /// `away` is the place whose item is being dragged.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, [x0, y0]: [f32; 2], focused: bool, mouse: Option<[f32; 2]>, lands: &Lands, bag: &[Option<ItemStack>], away: Option<i32>) {
        for (y, row) in self.rows.iter().enumerate() {
            let py = y0 + y as f32 * CELL_H;
            let bg = row.bg.as_bytes();
            let mut x = 0;
            while x < bg.len() {
                let start = x;
                while x < bg.len() && bg[x] == bg[start] {
                    x += 1;
                }
                draw.fill([x0 + start as f32 * CELL_W, py, (x - start) as f32 * CELL_W, CELL_H], self.colour(bg[start]));
            }
        }
        for ([x, y, w, h], colour) in self.picture_fills() {
            draw.fill([x0 + x, y0 + y, w, h], colour);
        }
        if !self.map.view.dimension.is_empty() {
            let you: Option<Camera> = host.camera();
            self.map.draw(draw, you.as_ref(), lands, [x0, y0], &self.holes(), mouse.map(|m| [x0 + m[0], y0 + m[1]]));
        }
        for p in &self.plates {
            let at = [p.x, p.y, p.width, p.height].map(|v| v.0 as f32);
            let r = [x0 + at[0], y0 + at[1], at[2], at[3]];
            if p.kind.0 >= 14 {
                let mouse = mouse.map(|m| [m[0] - at[0], m[1] - at[1]]).filter(|m| inside(*m, [0.0, 0.0, at[2], at[3]]));
                gauge(draw, p, r, mouse);
                if matches!(p.kind.0, 19 | 20 | BAG | CHIP | ANCHOR) && away.is_none_or(|a| a != p.place.0) {
                    item(host, draw, p, [r[0] + (r[2] - 16.0) / 2.0, r[1] + (r[3] - 16.0) / 2.0], bag, false);
                }
                if p.kind.0 == MARK {
                    mark(host, draw, p, r);
                }
            } else {
                plate(draw, p.kind.0, r);
            }
        }
        let mut letter = [0u8; 4];
        for (y, row) in self.rows.iter().enumerate() {
            let py = y0 + y as f32 * CELL_H;
            for ((x, ch), fg) in row.text.chars().enumerate().zip(row.fg.bytes()) {
                if ch == ' ' {
                    continue;
                }
                if let Some(name) = glyph_name(ch) {
                    let at = [x0 + x as f32 * CELL_W, py, 9.0, 9.0];
                    if draw.sprite(&format!("mainframe:glyph_{name}"), [0.0, 0.0, 9.0, 9.0], at, None) {
                        continue;
                    }
                }
                if ch < ' ' {
                    continue; // a tab, say: the font would draw a box
                }
                let s = ch.encode_utf8(&mut letter);
                let px = x0 + x as f32 * CELL_W + ((CELL_W - draw.text_width(s)) / 2.0).floor().max(0.0);
                draw.text(s, [px, py + 1.0], self.colour(fg), false);
            }
        }
        let [cx, cy, blink, colour] = self.cursor;
        if focused && blink != 0 && blink_on() && cx >= 1 && cy >= 1 && cx <= self.size[0] && cy <= self.size[1] {
            let hex = b"0123456789abcdef"[(colour & 15) as usize];
            draw.text("_", [x0 + (cx - 1) as f32 * CELL_W, y0 + (cy - 1) as f32 * CELL_H + 1.0], self.colour(hex), false);
        }
    }
}

pub(super) fn glyph_name(c: char) -> Option<&'static str> {
    let at = |from: usize, all: &[&'static str]| (c as usize).checked_sub(from).and_then(|n| all.get(n)).copied();
    at(1, &GLYPHS).or_else(|| at(14, &MORE_GLYPHS))
}
