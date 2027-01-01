// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The face's pixels in the editor, big enough to mark its parts on.
use super::{Color, color::{self, Rgb}, page::Work, parts::Image, rig::{Hat, LEFT_BROW, NAMES, Rect as Zone, SIZE}};
use crate::{lang::tr, skin::write, ui::{Ui, WHITE, faded, half}};

const EYE: Rgb = [0x40, 0xC8, 0xFF];
const BROW: Rgb = [0xFF, 0xD0, 0x40];
/// The parts' colours, in the rig's order.
pub const PART_COLORS: [Rgb; 5] = [EYE, EYE, BROW, BROW, [0xFF, 0x50, 0x60]];
/// Fainter pixels count as clear.
const SEEN: u8 = 16;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Sight {
    #[default]
    Original,
    /// Without what moves.
    Bare,
    /// The pieces the face is taken apart into.
    Parts,
}

#[derive(Default)]
pub struct Grid {
    pub sight: Sight,
    /// The next click picks a colour.
    pub picks: bool,
    /// The pixels a drag began at and is at now.
    drag: Option<[[i32; 2]; 2]>,
}

/// What was done on the grid.
#[derive(Default)]
pub struct Picked {
    pub is_changed: bool,
    pub color: Option<Rgb>,
}

fn argb([r, g, b, a]: Color) -> u32 {
    u32::from_be_bytes([a, r, g, b])
}

fn between([[ax, ay], [bx, by]]: [[i32; 2]; 2]) -> Zone {
    Zone::new(ax.min(bx), ay.min(by), (ax - bx).abs() + 1, (ay - by).abs() + 1)
}

/// A square picture `side` pixels wide, at `[x, y, size]`; equal pixels beside and below each other
/// are drawn as one.
pub fn picture(ui: &mut Ui<'_>, pixels: &[Color], side: usize, [x, y, size]: [f32; 3], alpha: f32) {
    let cell = size / side as f32;
    let mut top = 0;
    while top < side {
        let row = &pixels[top * side..][..side];
        let same = (top + 1..side).take_while(|&next| &pixels[next * side..][..side] == row).count();
        let mut left = 0;
        for run in row.chunk_by(|a, b| a == b) {
            if run[0][3] > SEEN {
                let place = [x + left as f32 * cell, y + top as f32 * cell, run.len() as f32 * cell, (same + 1) as f32 * cell];
                ui.fill(place, faded(argb(run[0]), alpha));
            }
            left += run.len();
        }
        top += same + 1;
    }
}

impl Grid {
    /// The pixels of the face as it is shown.
    fn pixels<'a>(&self, work: &'a Work) -> &'a [Color] {
        if self.sight == Sight::Bare { &work.face.parts.face.pixels } else { &work.layers[0] }
    }

    pub fn draw(&mut self, ui: &mut Ui<'_>, at @ [x, y]: [f32; 2], cell: f32, work: &mut Work, alpha: f32, live: bool) -> Picked {
        let size = cell * SIZE as f32;
        let picked = if live { self.touch(ui, at, cell, work) } else { Picked::default() };
        if self.sight == Sight::Parts {
            draw_parts(ui, at, cell, work, alpha);
            return picked;
        }
        // Behind clear pixels.
        for i in 0..SIZE * SIZE * 4 {
            let (column, row) = (i % (SIZE * 2), i / (SIZE * 2));
            let shade = if (column + row) % 2 == 0 { 0xFF50_5058 } else { 0xFF38_3840 };
            let step = cell / 2.0;
            ui.fill([x + column as f32 * step, y + row as f32 * step, step, step], faded(shade, alpha));
        }
        picture(ui, self.pixels(work), SIZE as usize, [x, y, size], alpha);
        let rig = work.edit.rig();
        if rig.hat == Hat::Keep {
            let faint: Vec<_> = work.layers[1].iter().map(|&[r, g, b, a]| [r, g, b, a.min(200)]).collect();
            picture(ui, &faint, SIZE as usize, [x, y, size], alpha);
        }
        for i in 0..=SIZE {
            let line = i as f32 * cell;
            ui.fill([x + line, y, 1.0, size], faded(0x3000_0000, alpha));
            ui.fill([x, y + line, size, 1.0], faded(0x3000_0000, alpha));
        }
        for part in (0..NAMES.len()).filter(|&part| work.edit.is_markable(part)) {
            outline(ui, at, cell, &rig.cells(part), PART_COLORS[part], part == work.edit.selected, alpha);
        }
        if let Some(drag) = self.drag.filter(|[from, to]| from != to) {
            outline(ui, at, cell, &between(drag).cells().collect::<Vec<_>>(), [255; 3], true, alpha);
        }
        if ui.over([x, y, size, size]) {
            let [column, row] = under(ui.mouse, at, cell).map(|v| v as f32);
            ui.outline([x + column * cell, y + row * cell, cell, cell], faded(0xB0FF_FFFF, alpha));
        }
        picked
    }

    /// Takes clicks and drags.
    fn touch(&mut self, ui: &mut Ui<'_>, at @ [x, y]: [f32; 2], cell: f32, work: &mut Work) -> Picked {
        let size = cell * SIZE as f32;
        let place = [x, y, size, size];
        let mut picked = Picked::default();
        if self.picks && self.sight != Sight::Parts {
            if ui.clicked(place) {
                let [column, row] = under(ui.mouse, at, cell);
                let [r, g, b, a] = self.pixels(work)[(row * SIZE + column) as usize];
                picked.color = (a >= SEEN).then_some([r, g, b]);
                self.picks = false;
            }
            return picked;
        }
        if self.sight == Sight::Parts || !work.edit.is_markable(work.edit.selected) {
            self.drag = None;
            return picked;
        }
        if let Some(mouse) = ui.dragged(place) {
            let now = under(mouse, at, cell);
            self.drag = Some([self.drag.map_or(now, |[from, _]| from), now]);
        } else if let Some(drag @ [from, to]) = self.drag.take() {
            picked.is_changed = if from == to { work.edit.toggle(from) } else { work.edit.mark(between(drag)) };
        }
        picked
    }

    /// The pixels around the mouse, while a colour is picked.
    pub fn magnify(&self, ui: &mut Ui<'_>, at @ [x, y]: [f32; 2], cell: f32, work: &Work, alpha: f32) {
        const ACROSS: i32 = 7;
        const EACH: f32 = 6.0;
        let size = cell * SIZE as f32;
        if !self.picks || self.sight == Sight::Parts || !ui.over([x, y, size, size]) {
            return;
        }
        let pixels = self.pixels(work);
        let there = |[x, y]: [i32; 2]| {
            let is_on = (0..SIZE).contains(&x) && (0..SIZE).contains(&y);
            is_on.then(|| pixels[(y * SIZE + x) as usize]).unwrap_or([0x20, 0x20, 0x28, 255])
        };
        let [column, row] = under(ui.mouse, at, cell);
        let wide = ACROSS as f32 * EACH;
        let left = (ui.mouse[0] + 14.0).min(ui.w - wide - 4.0).max(2.0).floor();
        let top = (ui.mouse[1] + 14.0).min(ui.h - wide - 22.0).max(2.0).floor();
        ui.fill([left - 2.0, top - 2.0, wide + 4.0, wide + 22.0], faded(0xFF00_0000, alpha));
        for i in 0..ACROSS * ACROSS {
            let (dx, dy) = (i % ACROSS, i / ACROSS);
            let [r, g, b, _] = there([column + dx - ACROSS / 2, row + dy - ACROSS / 2]);
            ui.fill([left + dx as f32 * EACH, top + dy as f32 * EACH, EACH, EACH], faded(color::solid([r, g, b]), alpha));
        }
        let middle = half(ACROSS as f32) * EACH - 1.0;
        ui.outline([left + middle, top + middle, EACH + 2.0, EACH + 2.0], faded(WHITE, alpha));
        let [r, g, b, _] = there([column, row]);
        ui.fill([left, top + wide + 4.0, 10.0, 10.0], faded(color::solid([r, g, b]), alpha));
        write(ui, &color::hex([r, g, b]), [left + 14.0, top + wide + 5.0], WHITE, alpha);
    }
}

/// The face's pixel under a place on the screen, or the nearest.
fn under(mouse: [f32; 2], at: [f32; 2], cell: f32) -> [i32; 2] {
    [0, 1].map(|axis| (((mouse[axis] - at[axis]) / cell).floor() as i32).clamp(0, SIZE - 1))
}

/// Marks pixels, with a line where they end.
fn outline(ui: &mut Ui<'_>, [x, y]: [f32; 2], cell: f32, cells: &[[i32; 2]], color: Rgb, is_selected: bool, alpha: f32) {
    let pulse = if is_selected { 0.5 + 0.5 * pulse() } else { 0.0 };
    let fill = if is_selected { 48.0 + 40.0 * pulse } else { 24.0 } / 255.0;
    let (line, thick) = if is_selected { (1.0, 2.0) } else { (0.7, 1.0) };
    let color = color::solid(color);
    let line = faded(color, line * alpha);
    for &[column, row] in cells {
        let (left, top) = (x + column as f32 * cell, y + row as f32 * cell);
        ui.fill([left, top, cell, cell], faded(color, fill * alpha));
        for (beside, edge) in [
            ([column, row - 1], [left, top, cell, thick]),
            ([column, row + 1], [left, top + cell - thick, cell, thick]),
            ([column - 1, row], [left, top, thick, cell]),
            ([column + 1, row], [left + cell - thick, top, thick, cell]),
        ] {
            if !cells.contains(&beside) {
                ui.fill(edge, line);
            }
        }
    }
}

/// Goes from -1 to 1 and back in about a second and a half.
fn pulse() -> f32 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |t| t.as_secs_f64());
    (now / 0.26).sin() as f32
}

fn draw_parts(ui: &mut Ui<'_>, [x, y]: [f32; 2], cell: f32, work: &Work, alpha: f32) {
    let parts = &work.face.parts;
    let size = cell * SIZE as f32;
    ui.fill([x, y, size, size], faded(0xFF10_1018, alpha));
    let words = (size / 3.0).floor().min(70.0);
    let brows = work.edit.rig();
    let brow = |i: usize| {
        let color = parts.brows[i].as_ref().map_or([0; 4], |brow| brow.color);
        let zone = brows.zones[LEFT_BROW + i];
        Image { w: zone.w as usize, h: zone.h as usize, pixels: vec![color; (zone.w * zone.h) as usize] }
    };
    let drawn = [brow(0), brow(1)];
    let [left, right] = &parts.eyes;
    let rows: [(&str, [&Image; 2]); 6] = [
        ("parts.white", [&left.white, &right.white]),
        ("parts.pupil", [&left.pupil, &right.pupil]),
        ("parts.lid_up", [&left.upper_lid, &right.upper_lid]),
        ("parts.lid_down", [&left.lower_lid, &right.lower_lid]),
        ("parts.brow", [&drawn[0], &drawn[1]]),
        ("p.mouth", [&parts.mouth, &parts.inside]),
    ];
    let across = rows.iter().map(|(_, [a, b])| a.w + b.w).max().unwrap_or(1);
    let down: usize = rows.iter().map(|(_, [a, b])| a.h.max(b.h)).sum();
    let each = ((size - words - 8.0) / (across + 1) as f32).min((size - 36.0) / down as f32).min(cell).floor().max(1.0);
    let mut top = y + 2.0;
    for (name, images) in rows {
        let name = ui.cut(&tr(&format!("face.{name}")), words - 4.0, "...");
        write(ui, &name, [x + 2.0, top + 2.0], 0xFFD0_D0D0, alpha);
        let mut at = x + words;
        for image in images {
            ui.fill([at - 1.0, top - 1.0, image.w as f32 * each + 2.0, image.h as f32 * each + 2.0], faded(0xFF20_2028, alpha));
            for (i, &pixel) in image.pixels.iter().enumerate().filter(|(_, p)| p[3] > SEEN) {
                let place = [at + (i % image.w) as f32 * each, top + (i / image.w) as f32 * each, each, each];
                ui.fill(place, faded(argb(pixel), alpha));
            }
            at += image.w as f32 * each + 6.0;
        }
        top += (images[0].h.max(images[1].h) as f32 * each).max(10.0) + 6.0;
    }
}
