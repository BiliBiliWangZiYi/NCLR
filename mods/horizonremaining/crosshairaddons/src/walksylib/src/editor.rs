//! The "Edit Animation" popover of `PixelGridAnimationOptionWidget.java`: the paint canvas, the
//! frame strip, the grid size, paint colour, frame time and pixel size rows, and its embedded
//! `ColorPickerBody`.

use std::sync::Mutex;

use mod_api::ClientHost;

use crate::font_table as ft;
use crate::gfx::{Face, Ui, alpha, fade, text_width};
use crate::hud;
use crate::option::Kind;
use crate::pixel_grid::{PixelGrid, PixelGridAnimation, RESOLUTIONS};
use crate::popover::{PopoverOutcome, centred, surface};
use crate::screen::{Rect, Screen, capsule, label_in, slider, value_field};
use crate::theme as th;

const WIDTH: f32 = 296.0;
const PAD: f32 = 14.0;
const PREVIEW: f32 = 34.0;
const ROW_H: f32 = 30.0;
const BLOCK_GAP: f32 = 12.0;
const THUMB: f32 = 22.0;
const THUMB_GAP: f32 = 6.0;
const MAX_STRIP_ROWS: usize = 4;
const CANVAS: f32 = 160.0;
const MAX_ZOOM: f32 = 4.0;
const MAX_FRAME_TICKS: i32 = 20;
const CAP: f32 = 0.59043;

/// The copied frame, kept while the game runs, as the Java's static field is.
static CLIPBOARD: Mutex<Option<PixelGrid>> = Mutex::new(None);

#[derive(Clone, Copy, PartialEq)]
enum Hit {
    Canvas,
    Copy,
    Paste,
    Clear,
    Add,
    Remove,
    Thumb(usize),
    GridSize,
    GridValue(usize),
    Paint,
    Speed,
    SpeedField,
    Size,
    SizeField,
    // The colour picker.
    Box,
    Hue,
    Hex,
    Channel(usize),
    Main(usize),
    Favorite(usize),
}

struct Layout {
    panel: Rect,
    preview: Rect,
    canvas: Rect,
    copy: Rect,
    paste: Rect,
    clear: Rect,
    add: Rect,
    remove: Rect,
    thumbs: Vec<Rect>,
    card: Rect,
    grid_row: Rect,
    paint_row: Rect,
    speed_row: Option<Rect>,
    size_row: Rect,
}

struct PickerLayout {
    panel: Rect,
    color_box: Rect,
    hue: Rect,
    hex: Rect,
    channels: [Rect; 3],
    main_label: f32,
    main: Vec<Rect>,
    favorites_label: f32,
    favorites: Vec<Rect>,
}

pub struct Editor {
    option: usize,
    selected: usize,
    /// The paint colour as hue, saturation and value; white, as the widget starts.
    hsv: [f32; 3],
    zoom: f32,
    pan: [f32; 2],
    painting: Option<bool>,
    pressed: Option<(Hit, Rect)>,
    grid_menu: bool,
    picker: bool,
    /// The text box being typed in, with whether its whole text is still selected.
    field: Option<(Hit, String, bool)>,
    caret: f32,
    s: f32,
    last: Option<(Layout, Option<PickerLayout>)>,
}

fn hsv_rgb(h: f32, s: f32, v: f32) -> u32 {
    let h = (h.rem_euclid(1.0)) * 6.0;
    let i = h.floor();
    let f = h - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match i as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    let c = |x: f32| (x * 255.0).round().clamp(0.0, 255.0) as u32;
    (c(r) << 16) | (c(g) << 8) | c(b)
}

fn rgb_hsv(rgb: u32) -> [f32; 3] {
    let r = ((rgb >> 16) & 0xFF) as f32 / 255.0;
    let g = ((rgb >> 8) & 0xFF) as f32 / 255.0;
    let b = (rgb & 0xFF) as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let s = if max > 0.0 { d / max } else { 0.0 };
    let mut h = if d == 0.0 {
        0.0
    } else if max == r {
        (g - b) / d / 6.0
    } else if max == g {
        (2.0 + (b - r) / d) / 6.0
    } else {
        (4.0 + (r - g) / d) / 6.0
    };
    if h < 0.0 {
        h += 1.0;
    }
    [h, s, max]
}

/// A frame's lit cells, fitted into `r`.
pub fn grid_fitted(ui: &mut Ui, grid: &PixelGrid, r: Rect) {
    if grid.width == 0 || grid.height == 0 || r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let cell = (r.w / grid.width as f32).min(r.h / grid.height as f32);
    let x = r.x + (r.w - cell * grid.width as f32) / 2.0;
    let y = r.y + (r.h - cell * grid.height as f32) / 2.0;
    lit_cells(ui, grid, x, y, cell);
}

/// The lit cells from `(x, y)`, their edges on physical pixels.
pub fn lit_cells(ui: &mut Ui, grid: &PixelGrid, x: f32, y: f32, cell: f32) {
    let g = ui.g;
    let snap = |v: f32| (v * g).round() / g;
    for (gx, gy, len, color) in hud::runs(grid) {
        let x0 = snap(x + gx as f32 * cell);
        let y0 = snap(y + gy as f32 * cell);
        let x1 = snap(x + (gx + len) as f32 * cell).max(x0 + 1.0 / g);
        let y1 = snap(y + (gy + 1) as f32 * cell).max(y0 + 1.0 / g);
        ui.rect(x0, y0, x1 - x0, y1 - y0, color as u32);
    }
}

fn ring(ui: &mut Ui, r: Rect, t: f32, color: u32) {
    ui.rect(r.x, r.y, r.w, t, color);
    ui.rect(r.x, r.bottom() - t, r.w, t, color);
    ui.rect(r.x, r.y + t, t, r.h - 2.0 * t, color);
    ui.rect(r.right() - t, r.y + t, t, r.h - 2.0 * t, color);
}

impl Editor {
    pub fn new(option: usize) -> Editor {
        Editor {
            option,
            selected: 0,
            hsv: [0.0, 0.0, 1.0],
            zoom: 1.0,
            pan: [0.0, 0.0],
            painting: None,
            pressed: None,
            grid_menu: false,
            picker: false,
            field: None,
            caret: 0.0,
            s: 1.0,
            last: None,
        }
    }

    fn animation(&self, screen: &Screen) -> Option<PixelGridAnimation> {
        match screen.option(self.option).map(|o| &o.kind) {
            Some(Kind::Grid { get, .. }) => Some(get()),
            _ => None,
        }
    }

    fn mutate(&self, screen: &Screen, change: impl FnOnce(&mut PixelGridAnimation)) {
        if let Some(Kind::Grid { get, set, .. }) = screen.option(self.option).map(|o| &o.kind) {
            let mut animation = get();
            change(&mut animation);
            set(animation);
        }
    }

    fn rgb(&self) -> u32 {
        hsv_rgb(self.hsv[0], self.hsv[1], self.hsv[2])
    }

    fn layout(&self, animation: &PixelGridAnimation, panel: Rect, screen_size: [f32; 2]) -> Layout {
        let s = self.s;
        let width = (WIDTH * s).round();
        let available = width - 2.0 * PAD * s;
        let preview = PREVIEW * s;
        let header = preview.max(13.0 * s);
        let canvas = (CANVAS * s).min(available);
        let thumb_gap = THUMB_GAP * s;
        let reserve = THUMB * s * 2.0 + 4.0 * s;
        let strip = available - reserve - thumb_gap;
        let count = animation.frames.len().max(1);
        let fit = |thumb: f32| (((strip + thumb_gap) / (thumb + thumb_gap)).floor() as usize).max(1);
        let mut thumb = THUMB * s;
        let mut per_row = fit(thumb);
        if count.div_ceil(per_row) > MAX_STRIP_ROWS {
            thumb = (8.0 * s).max((strip + thumb_gap) / count.div_ceil(MAX_STRIP_ROWS) as f32 - thumb_gap);
            per_row = fit(thumb);
        }
        let rows = count.div_ceil(per_row);
        let strip_h = rows as f32 * (thumb + thumb_gap) - thumb_gap;
        let speed = animation.frames.len() > 1;
        let card_rows = if speed { 4.0 } else { 3.0 };
        let height = PAD * s + header + BLOCK_GAP * s + canvas + 8.0 * s + 22.0 * s + BLOCK_GAP * s + strip_h + BLOCK_GAP * s + card_rows * ROW_H * s + PAD * s;
        let p = centred(panel, width, height, screen_size);
        let (x0, x1) = (p.x + PAD * s, p.right() - PAD * s);
        let canvas_rect = Rect::new(p.x + PAD * s + (available - canvas) / 2.0, p.y + PAD * s + header + BLOCK_GAP * s, canvas, canvas);
        let action_y = canvas_rect.bottom() + 8.0 * s;
        let action_h = 22.0 * s;
        let small = action_h * 0.78;
        let copy = Rect::new(x0, action_y + (action_h - small) / 2.0, small, small);
        let paste = Rect::new(copy.right() + 4.0 * s, copy.y, small, small);
        let clear_h = action_h * 0.72;
        let clear = Rect::new(x1 - 46.0 * s, action_y + (action_h - clear_h) / 2.0, 46.0 * s, clear_h);
        let strip_y = action_y + action_h + BLOCK_GAP * s;
        let thumbs = (0..animation.frames.len())
            .map(|i| Rect::new(x0 + (i % per_row) as f32 * (thumb + thumb_gap), strip_y + (i / per_row) as f32 * (thumb + thumb_gap), thumb, thumb))
            .collect();
        let button = THUMB * s;
        let buttons_x = x1 - reserve;
        let inset = button * (1.0 - 0.78) / 2.0;
        let add = Rect::new(buttons_x + inset, strip_y + inset, button * 0.78, button * 0.78);
        let remove = Rect::new(buttons_x + button + 4.0 * s + inset, strip_y + inset, button * 0.78, button * 0.78);
        let card = Rect::new(x0, strip_y + strip_h + BLOCK_GAP * s, x1 - x0, card_rows * ROW_H * s);
        let row = |i: f32| Rect::new(card.x, card.y + i * ROW_H * s, card.w, ROW_H * s);
        Layout {
            panel: p,
            preview: Rect::new(x1 - preview, p.y + PAD * s, preview, preview),
            canvas: canvas_rect,
            copy,
            paste,
            clear,
            add,
            remove,
            thumbs,
            card,
            grid_row: row(0.0),
            paint_row: row(1.0),
            speed_row: speed.then(|| row(2.0)),
            size_row: row(if speed { 3.0 } else { 2.0 }),
        }
    }

    /// The paint picker, to the right of the panel, or to its left if there is no room.
    fn picker_layout(&self, l: &Layout, screen: [f32; 2], favorites: usize) -> PickerLayout {
        let s = self.s;
        let width = (200.0 * s).round();
        let pad = PAD * s;
        let gap = 8.0 * s;
        let available = width - 2.0 * pad;
        let swatch = (available - 11.0 * 3.0 * s) / 12.0;
        let label = 10.0 * s + 3.0 * s;
        let height = pad + available * 0.4 + gap + 10.0 * s + gap + 18.0 * s + gap + 18.0 * s + gap + label + swatch + gap + label + swatch + pad;
        let trigger_y = l.paint_row.cy();
        let mut x = (l.panel.right() + 14.0 * s).min(screen[0] - 4.0 * s - width);
        if x < l.panel.x {
            x = l.panel.x - 14.0 * s - width;
        }
        // A panel too wide for either side has the picker over it.
        let x = x.clamp(0.0, (screen[0] - width).max(0.0));
        let y = (trigger_y - height / 2.0).clamp(8.0, (screen[1] - height - 8.0).max(8.0));
        let panel = Rect::new(x.round(), y.round(), width, height.round());
        let x0 = panel.x + pad;
        let color_box = Rect::new(x0, panel.y + pad, available, available * 0.4);
        let hue = Rect::new(x0, color_box.bottom() + gap, available, 10.0 * s);
        let hex = Rect::new(x0, hue.bottom() + gap, available, 18.0 * s);
        let group = (available - 6.0 * s * 2.0) / 3.0;
        let channels = std::array::from_fn(|i| Rect::new(x0 + i as f32 * (group + 6.0 * s) + 10.0 * s, hex.bottom() + gap, group - 10.0 * s, 18.0 * s));
        let main_label = hex.bottom() + gap + 18.0 * s + gap;
        let cells = |y: f32, n: usize| (0..n).map(|i| Rect::new(x0 + i as f32 * (swatch + 3.0 * s), y, swatch, swatch)).collect::<Vec<_>>();
        let main = cells(main_label + label, th::SYSTEM_PALETTE.len());
        let favorites_label = main_label + label + swatch + gap;
        let favorites = cells(favorites_label + label, 1 + favorites.min(11));
        PickerLayout { panel, color_box, hue, hex, channels, main_label, main, favorites_label, favorites }
    }

    /// The canvas's cell size and top left cell's corner.
    fn view(&mut self, canvas: Rect, cells: usize) -> ([f32; 2], f32) {
        let cell = canvas.w / cells.max(1) as f32 * self.zoom;
        let span = cell * cells as f32;
        let slack = ((span - canvas.w) / 2.0).max(0.0);
        self.pan = [self.pan[0].clamp(-slack, slack), self.pan[1].clamp(-slack, slack)];
        ([canvas.x + (canvas.w - span) / 2.0 + self.pan[0], canvas.y + (canvas.h - span) / 2.0 + self.pan[1]], cell)
    }

    fn cell_at(&mut self, canvas: Rect, cells: usize, mouse: [f32; 2]) -> Option<(usize, usize)> {
        if !canvas.contains(mouse) {
            return None;
        }
        let (origin, cell) = self.view(canvas, cells);
        let x = ((mouse[0] - origin[0]) / cell).floor();
        let y = ((mouse[1] - origin[1]) / cell).floor();
        (x >= 0.0 && y >= 0.0 && x < cells as f32 && y < cells as f32).then_some((x as usize, y as usize))
    }

    fn paint(&mut self, screen: &Screen, x: usize, y: usize) {
        let Some(erase) = self.painting else {
            return;
        };
        let target = if erase { 0 } else { (0xFF00_0000 | self.rgb()) as i32 };
        let index = self.selected;
        let Some(animation) = self.animation(screen) else {
            return;
        };
        if animation.frames.get(index).is_none_or(|f| f.get_color(x, y) == target) {
            return;
        }
        self.mutate(screen, |a| {
            if let Some(f) = a.frames.get_mut(index) {
                f.set_color(x, y, target);
            }
        });
    }

    /// The slider's track and value box in a settings row.
    fn row_controls(&self, row: Rect) -> (Rect, Rect) {
        let s = self.s;
        let x0 = row.x + 10.0 * s + 74.0 * s;
        let x1 = row.right() - 10.0 * s;
        let field = Rect::new(x1 - 46.0 * s, row.cy() - 8.0 * s, 46.0 * s, 16.0 * s);
        let track = Rect::new(x0, row.cy() - 2.0 * s, (field.x - 6.0 * s - x0).max(1.0), 4.0 * s);
        (track, field)
    }

    fn drag_slider(&self, screen: &Screen, hit: Hit, row: Rect, x: f32) {
        let (track, _) = self.row_controls(row);
        let half = 12.0 * self.s * 1.55 / 2.0;
        let t = ((x - track.x - half) / (track.w - half * 2.0).max(1.0)).clamp(0.0, 1.0);
        match hit {
            Hit::Speed => {
                let ticks = 1 + (t * (MAX_FRAME_TICKS - 1) as f32).round() as i32;
                self.mutate(screen, |a| a.set_animation_speed(MAX_FRAME_TICKS + 1 - ticks));
            }
            _ => {
                let size = 1 + (t * 9.0).round() as i32;
                self.mutate(screen, |a| a.set_size(size as f32));
            }
        }
    }

    // ---- drawing ----

    pub fn draw(&mut self, _host: &dyn ClientHost, ui: &mut Ui, screen: &mut Screen, panel: Rect, s: f32, mouse: [f32; 2], dt: f32) {
        self.s = s;
        self.caret += dt;
        let Some(animation) = self.animation(screen) else {
            return;
        };
        self.selected = self.selected.min(animation.frames.len().saturating_sub(1));
        let size = ui.size();
        let l = self.layout(&animation, panel, size);
        let favorites = hud::favorites();
        let picker = self.picker.then(|| self.picker_layout(&l, size, favorites.len()));
        let over_picker = picker.as_ref().is_some_and(|p| p.panel.contains(mouse));
        let pointer = if over_picker || self.grid_menu { [-1.0, -1.0] } else { mouse };
        surface(ui, l.panel, s);
        let x0 = l.panel.x + PAD * s;
        let name = screen.option(self.option).map_or("", |o| o.name);
        let title = 13.0 * s;
        ui.text(Face::Bold, name, x0, l.preview.y + title * CAP + 0.5 * s, title, th::LABEL);
        // The live preview.
        ui.round(l.preview.x, l.preview.y, l.preview.w, l.preview.h, 8.0 * s, alpha(th::FIELD_TINT, th::FIELD_TINT_ALPHA));
        if let Some(frame) = animation.current_frame() {
            grid_fitted(ui, frame, l.preview.grown(-4.0 * s));
        }
        // The canvas.
        if let Some(frame) = animation.frames.get(self.selected) {
            let cells = frame.width;
            let hover = self.cell_at(l.canvas, cells, pointer);
            let (origin, cell) = self.view(l.canvas, cells);
            let clipped = self.zoom > 1.0;
            if clipped {
                ui.push_clip(l.canvas.x, l.canvas.y, l.canvas.w, l.canvas.h);
            }
            let g = ui.g;
            let snap = |v: f32| (v * g).round() / g;
            let at = |i: usize, axis: usize| snap(origin[axis] + i as f32 * cell);
            let span = |i: usize, n: usize, axis: usize| at(i + n, axis) - at(i, axis);
            ui.rect(at(0, 0), at(0, 1), span(0, cells, 0), span(0, cells, 1), th::GRID_CHECKER_LIGHT);
            for by in 0..cells.div_ceil(4) {
                for bx in 0..cells.div_ceil(4) {
                    if (bx + by) % 2 != 0 {
                        continue;
                    }
                    let (w, h) = (4.min(cells - bx * 4), 4.min(cells - by * 4));
                    ui.rect(at(bx * 4, 0), at(by * 4, 1), span(bx * 4, w, 0), span(by * 4, h, 1), th::GRID_CHECKER_DARK);
                }
            }
            lit_cells(ui, frame, origin[0], origin[1], cell);
            let line = 1.0 / g;
            let line_color = fade(th::LABEL | 0xFF00_0000, 0.10);
            for i in 0..=cells {
                ui.rect(at(i, 0).min(at(cells, 0) - line), at(0, 1), line, span(0, cells, 1), line_color);
                ui.rect(at(0, 0), at(i, 1).min(at(cells, 1) - line), span(0, cells, 0), line, line_color);
            }
            if let Some((x, y)) = hover {
                ui.rect(at(x, 0), at(y, 1), span(x, 1, 0), span(y, 1, 1), fade(th::LABEL | 0xFF00_0000, 0.25));
            }
            let c = cells / 2;
            ring(ui, Rect::new(at(c, 0), at(c, 1), span(c, 1, 0), span(c, 1, 1)), line, fade(th::ACCENT, 0.55));
            if clipped {
                ui.pop_clip();
            }
        }
        // Copy, paste, the counter and Clear.
        let has_clip = CLIPBOARD.lock().is_ok_and(|c| c.is_some());
        for (r, icon, ratio, live) in [(l.copy, ft::ICON_COPY, 0.55, true), (l.paste, ft::ICON_PASTE, 0.55, has_clip)] {
            capsule(ui, r, r.h / 2.0, if live && r.contains(pointer) { 1.0 } else { 0.0 }, s);
            let side = r.h * ratio;
            ui.icon(icon, r.cx() - side / 2.0, r.cy() - side / 2.0, side, fade(th::LABEL, if live { 1.0 } else { 0.35 }));
        }
        capsule(ui, l.clear, l.clear.h / 2.0, if l.clear.contains(pointer) { 1.0 } else { 0.0 }, s);
        label_in(ui, Face::Regular, "Clear", l.clear, (10.0 * s).max(l.clear.h * 0.5), th::LABEL);
        let counter = format!("Frame {} of {}", self.selected + 1, animation.frames.len());
        let cs = 10.0 * s;
        let w = text_width(Face::Regular, &counter, cs);
        ui.text(Face::Regular, &counter, l.panel.cx() - w / 2.0, l.clear.cy() + cs * CAP / 2.0, cs, th::SECONDARY_LABEL);
        // The frames.
        for (i, (r, frame)) in l.thumbs.iter().zip(&animation.frames).enumerate() {
            let a = if i == self.selected { 1.0 } else { 0.45 };
            ui.rect(r.x, r.y, r.w, r.h, fade(th::GRID_CHECKER_DARK, a));
            let cell = r.w / frame.width.max(1) as f32;
            let before = ui.opacity;
            ui.opacity = before * a;
            lit_cells(ui, frame, r.x, r.y, cell);
            ui.opacity = before;
            if i == self.selected {
                ring(ui, r.grown(2.0 * s), s.max(1.0 / ui.g), th::ACCENT);
            }
        }
        for (r, icon, live) in [(l.add, ft::ICON_PLUS, true), (l.remove, ft::ICON_MINUS, animation.frames.len() > 1)] {
            capsule(ui, r, r.h / 2.0, if live && r.contains(pointer) { 1.0 } else { 0.0 }, s);
            let side = r.h * 0.42;
            ui.icon(icon, r.cx() - side / 2.0, r.cy() - side / 2.0, side, fade(th::LABEL, if live { 1.0 } else { 0.35 }));
        }
        // The settings card.
        ui.round(l.card.x, l.card.y, l.card.w, l.card.h, 8.0 * s, alpha(0xFFFFFF, th::tint_alpha(th::CARD_FILL_ALPHA)));
        ui.outline(l.card.x, l.card.y, l.card.w, l.card.h, 8.0 * s, 1.0 / ui.g, alpha(0, 0.08));
        let inset = 10.0 * s;
        let rows = [Some(l.grid_row), Some(l.paint_row), l.speed_row, Some(l.size_row)];
        let labels = ["Grid Size", "Paint Color", "Frame Time", "Pixel Size"];
        let ls = 11.0 * s;
        for (i, (row, text)) in rows.iter().zip(labels).enumerate() {
            let Some(row) = row else {
                continue;
            };
            if i > 0 {
                ui.rect(row.x + inset, row.y, row.w - 2.0 * inset, 1.0 / ui.g, th::SEPARATOR);
            }
            ui.text(Face::Regular, text, row.x + inset, row.cy() + ls * CAP / 2.0, ls, th::LABEL);
        }
        // Grid size.
        let cells = animation.frames.first().map_or(RESOLUTIONS[0], |f| f.width);
        let value = format!("{cells} x {cells}");
        let vs = 10.0 * s;
        let pill_w = text_width(Face::Regular, &value, vs) + 24.0 * s;
        let pill = Rect::new(l.grid_row.right() - inset - pill_w, l.grid_row.cy() - 8.0 * s, pill_w, 16.0 * s);
        capsule(ui, pill, pill.h / 2.0, if l.grid_row.contains(pointer) { 1.0 } else { 0.0 }, s);
        ui.text(Face::Regular, &value, pill.x + 8.0 * s, pill.cy() + vs * CAP / 2.0, vs, th::LABEL);
        ui.icon(ft::ICON_CHEVRON, pill.right() - 13.0 * s, pill.cy() - 4.0 * s, 8.0 * s, th::SECONDARY_LABEL);
        // Paint colour.
        let side = l.paint_row.h * 0.5;
        let swatch = Rect::new(l.paint_row.right() - inset - side, l.paint_row.cy() - side / 2.0, side, side);
        ui.round(swatch.x, swatch.y, side, side, side * 0.3, 0xFF00_0000 | self.rgb());
        ui.outline(swatch.x, swatch.y, side, side, side * 0.3, 1.0 / ui.g, alpha(0, 0.25));
        // The sliders.
        let caret = self.caret.rem_euclid(1.0) < 0.5;
        if let Some(row) = l.speed_row {
            let ticks = (MAX_FRAME_TICKS + 1 - animation.animation_speed).clamp(1, MAX_FRAME_TICKS);
            let (track, field) = self.row_controls(row);
            let held = matches!(self.pressed, Some((Hit::Speed, _)));
            slider(ui, track, (ticks - 1) as f32 / (MAX_FRAME_TICKS - 1) as f32, if held { 1.0 } else { 0.0 }, 12.0, 19.0, s);
            let typed = self.field.as_ref().filter(|f| f.0 == Hit::SpeedField);
            let text = typed.map_or_else(|| if ticks == 1 { "1 tick".to_string() } else { format!("{ticks} ticks") }, |f| f.1.clone());
            value_field(ui, field, &text, 10.0 * s, 5.0 * s, typed.is_some(), caret, th::LABEL);
        }
        {
            let (track, field) = self.row_controls(l.size_row);
            let held = matches!(self.pressed, Some((Hit::Size, _)));
            let px = animation.size.round().clamp(1.0, 10.0);
            slider(ui, track, (px - 1.0) / 9.0, if held { 1.0 } else { 0.0 }, 12.0, 19.0, s);
            let typed = self.field.as_ref().filter(|f| f.0 == Hit::SizeField);
            let text = typed.map_or_else(|| format!("{} px", px as i32), |f| f.1.clone());
            value_field(ui, field, &text, 10.0 * s, 5.0 * s, typed.is_some(), caret, th::LABEL);
        }
        if let Some(p) = &picker {
            self.draw_picker(ui, p, &favorites, mouse);
        }
        if self.grid_menu {
            for (i, r) in self.menu_rects(&l).into_iter().enumerate() {
                if i == 0 {
                    let all = Rect::new(r.x - 4.0 * s, r.y - 4.0 * s, r.w + 8.0 * s, r.h * RESOLUTIONS.len() as f32 + 8.0 * s);
                    surface(ui, all, s);
                }
                if r.contains(mouse) {
                    ui.round(r.x, r.y, r.w, r.h, 6.0 * s, th::selected_row(1.0));
                }
                let n = RESOLUTIONS[i];
                ui.text(Face::Regular, &format!("{n} x {n}"), r.x + 8.0 * s, r.cy() + vs * CAP / 2.0, vs, th::LABEL);
                if n == cells {
                    ui.icon(ft::ICON_CHECK, r.right() - 15.0 * s, r.cy() - 5.0 * s, 10.0 * s, th::ACCENT);
                }
            }
        }
        self.last = Some((l, picker));
    }

    fn menu_rects(&self, l: &Layout) -> Vec<Rect> {
        let s = self.s;
        let w = 82.0 * s;
        let x = l.grid_row.right() - 10.0 * s - w;
        let y = l.grid_row.cy() + 12.0 * s;
        (0..RESOLUTIONS.len()).map(|i| Rect::new(x, y + i as f32 * 20.0 * s, w, 20.0 * s)).collect()
    }

    fn draw_picker(&mut self, ui: &mut Ui, p: &PickerLayout, favorites: &[i32], mouse: [f32; 2]) {
        let s = self.s;
        surface(ui, p.panel, s);
        let b = p.color_box;
        // Saturation across, value down: white to the hue, then black over it.
        let steps = 24;
        let w = b.w / steps as f32;
        for i in 0..steps {
            let sat = (i as f32 + 0.5) / steps as f32;
            let top = 0xFF00_0000 | hsv_rgb(self.hsv[0], sat, 1.0);
            ui.round_gradient(b.x + i as f32 * w, b.y, w + 0.5 / ui.g, b.h, 0.0, top, 0xFF00_0000);
        }
        let knob = [b.x + self.hsv[1] * b.w, b.y + (1.0 - self.hsv[2]) * b.h];
        ui.circle(knob[0], knob[1], 5.0 * s, 0xFFFF_FFFF);
        ui.circle(knob[0], knob[1], 3.5 * s, 0xFF00_0000 | self.rgb());
        let h = p.hue;
        let part = h.w / 36.0;
        for i in 0..36 {
            ui.rect(h.x + i as f32 * part, h.y, part + 0.5 / ui.g, h.h, 0xFF00_0000 | hsv_rgb((i as f32 + 0.5) / 36.0, 1.0, 1.0));
        }
        let kx = h.x + self.hsv[0] * h.w;
        ui.circle(kx, h.cy(), 7.0 * s, 0xFFFF_FFFF);
        ui.circle(kx, h.cy(), 5.0 * s, 0xFF00_0000 | hsv_rgb(self.hsv[0], 1.0, 1.0));
        let caret = self.caret.rem_euclid(1.0) < 0.5;
        let rgb = self.rgb();
        let typed = self.field.as_ref().filter(|f| f.0 == Hit::Hex);
        let hex = typed.map_or_else(|| format!("{rgb:06X}"), |f| f.1.clone());
        value_field(ui, p.hex, &hex, 11.0 * s, 8.0 * s, typed.is_some(), caret, th::LABEL);
        for (i, r) in p.channels.iter().enumerate() {
            let ts = 10.0 * s;
            ui.text(Face::Regular, ["R", "G", "B"][i], r.x - 10.0 * s, r.cy() + ts * CAP / 2.0, ts, th::LABEL);
            let typed = self.field.as_ref().filter(|f| f.0 == Hit::Channel(i));
            let value = typed.map_or_else(|| ((rgb >> (16 - 8 * i)) & 0xFF).to_string(), |f| f.1.clone());
            value_field(ui, *r, &value, ts, 5.0 * s, typed.is_some(), caret, th::LABEL);
        }
        let ls = 9.0 * s;
        ui.text(Face::Regular, "Main", p.color_box.x, p.main_label + 5.0 * s + ls * CAP / 2.0, ls, th::SECONDARY_LABEL);
        ui.text(Face::Regular, "Favorites", p.color_box.x, p.favorites_label + 5.0 * s + ls * CAP / 2.0, ls, th::SECONDARY_LABEL);
        for (r, &c) in p.main.iter().zip(th::SYSTEM_PALETTE.iter()) {
            let r = if r.contains(mouse) { r.grown(1.0 * s) } else { *r };
            ui.round(r.x, r.y, r.w, r.h, r.w * 0.3, 0xFF00_0000 | c);
        }
        for (i, r) in p.favorites.iter().enumerate() {
            let r = if r.contains(mouse) { r.grown(1.0 * s) } else { *r };
            if i == 0 {
                ui.round(r.x, r.y, r.w, r.h, r.w * 0.3, alpha(th::FIELD_TINT, th::FIELD_TINT_ALPHA));
                let side = r.w * 0.6;
                ui.icon(ft::ICON_PLUS, r.cx() - side / 2.0, r.cy() - side / 2.0, side, th::LABEL);
            } else if let Some(&c) = favorites.get(i - 1) {
                ui.round(r.x, r.y, r.w, r.h, r.w * 0.3, 0xFF00_0000 | c as u32);
            }
        }
    }

    // ---- input ----

    /// Applies a picker drag at `mouse`.
    fn drag_colour(&mut self, hit: Hit, p: &PickerLayout, mouse: [f32; 2]) {
        match hit {
            Hit::Box => {
                let b = p.color_box;
                self.hsv[1] = ((mouse[0] - b.x) / b.w).clamp(0.0, 1.0);
                self.hsv[2] = 1.0 - ((mouse[1] - b.y) / b.h).clamp(0.0, 1.0);
            }
            Hit::Hue => self.hsv[0] = ((mouse[0] - p.hue.x) / p.hue.w).clamp(0.0, 0.9999),
            _ => {}
        }
    }

    pub fn mouse_pressed(&mut self, _host: &dyn ClientHost, screen: &mut Screen, mouse: [f32; 2], button: i32) -> PopoverOutcome {
        let Some((l, picker)) = self.last.take() else {
            return PopoverOutcome::Keep;
        };
        let outcome = self.press(screen, &l, picker.as_ref(), mouse, button);
        self.last = Some((l, picker));
        outcome
    }

    fn press(&mut self, screen: &mut Screen, l: &Layout, picker: Option<&PickerLayout>, mouse: [f32; 2], button: i32) -> PopoverOutcome {
        if button != 0 && button != 1 {
            return PopoverOutcome::Keep;
        }
        self.field = None;
        if self.grid_menu {
            for (i, r) in self.menu_rects(l).into_iter().enumerate() {
                if r.contains(mouse) && button == 0 {
                    self.pressed = Some((Hit::GridValue(i), r));
                    return PopoverOutcome::Keep;
                }
            }
            self.grid_menu = false;
            return PopoverOutcome::Keep;
        }
        if let Some(p) = picker {
            if !p.panel.contains(mouse) {
                self.picker = false;
                return PopoverOutcome::Keep;
            }
            let hit = if p.color_box.contains(mouse) {
                Some((Hit::Box, p.color_box))
            } else if p.hue.grown(3.0 * self.s).contains(mouse) {
                Some((Hit::Hue, p.hue))
            } else if p.hex.contains(mouse) {
                self.field = Some((Hit::Hex, format!("{:06X}", self.rgb()), true));
                None
            } else if let Some(i) = p.channels.iter().position(|r| r.contains(mouse)) {
                self.field = Some((Hit::Channel(i), ((self.rgb() >> (16 - 8 * i)) & 0xFF).to_string(), true));
                None
            } else if let Some(i) = p.main.iter().position(|r| r.contains(mouse)) {
                Some((Hit::Main(i), p.main[i]))
            } else {
                p.favorites.iter().position(|r| r.contains(mouse)).map(|i| (Hit::Favorite(i), p.favorites[i]))
            };
            // Only favourites answer a right click, which removes one.
            if let Some((hit, rect)) = hit
                && (button == 0 || matches!(hit, Hit::Favorite(_)))
            {
                if button == 1 {
                    if let Hit::Favorite(i) = hit
                        && i >= 1
                    {
                        hud::remove_favorite(i - 1);
                    }
                    return PopoverOutcome::Keep;
                }
                self.pressed = Some((hit, rect));
                self.drag_colour(hit, p, mouse);
            }
            return PopoverOutcome::Keep;
        }
        if !l.panel.contains(mouse) {
            return PopoverOutcome::Close;
        }
        let Some(animation) = self.animation(screen) else {
            return PopoverOutcome::Close;
        };
        let cells = animation.frames.get(self.selected).map_or(0, |f| f.width);
        if let Some((x, y)) = self.cell_at(l.canvas, cells, mouse) {
            self.painting = Some(button == 1);
            self.paint(screen, x, y);
            return PopoverOutcome::Keep;
        }
        if button != 0 {
            return PopoverOutcome::Keep;
        }
        for (row, track_hit, field_hit) in [(l.speed_row, Hit::Speed, Hit::SpeedField), (Some(l.size_row), Hit::Size, Hit::SizeField)] {
            let Some(row) = row else {
                continue;
            };
            let (track, field) = self.row_controls(row);
            if field.contains(mouse) {
                let value = if field_hit == Hit::SpeedField { MAX_FRAME_TICKS + 1 - animation.animation_speed } else { animation.size.round() as i32 };
                self.field = Some((field_hit, value.to_string(), true));
                return PopoverOutcome::Keep;
            }
            if Rect::new(track.x, row.y, track.w, row.h).contains(mouse) {
                self.pressed = Some((track_hit, row));
                self.drag_slider(screen, track_hit, row, mouse[0]);
                return PopoverOutcome::Keep;
            }
        }
        let hit = if l.copy.contains(mouse) {
            Some((Hit::Copy, l.copy))
        } else if l.paste.contains(mouse) {
            Some((Hit::Paste, l.paste))
        } else if l.clear.contains(mouse) {
            Some((Hit::Clear, l.clear))
        } else if l.add.contains(mouse) {
            Some((Hit::Add, l.add))
        } else if l.remove.contains(mouse) {
            Some((Hit::Remove, l.remove))
        } else if let Some(i) = l.thumbs.iter().position(|r| r.contains(mouse)) {
            Some((Hit::Thumb(i), l.thumbs[i]))
        } else if l.grid_row.contains(mouse) {
            Some((Hit::GridSize, l.grid_row))
        } else if l.paint_row.contains(mouse) {
            Some((Hit::Paint, l.paint_row))
        } else {
            None
        };
        if let Some(hit) = hit {
            self.pressed = Some(hit);
        }
        PopoverOutcome::Keep
    }

    pub fn mouse_released(&mut self, _host: &dyn ClientHost, screen: &mut Screen, mouse: [f32; 2], _button: i32) {
        self.painting = None;
        let Some((hit, rect)) = self.pressed.take() else {
            return;
        };
        if !rect.grown(2.0 * self.s).contains(mouse) {
            return;
        }
        let selected = self.selected;
        let Some(animation) = self.animation(screen) else {
            return;
        };
        match hit {
            Hit::Copy => {
                if let Ok(mut c) = CLIPBOARD.lock() {
                    *c = animation.frames.get(selected).cloned();
                }
            }
            Hit::Paste => {
                let copied = CLIPBOARD.lock().ok().and_then(|c| c.clone());
                if let Some(copied) = copied {
                    self.mutate(screen, |a| {
                        if let Some(f) = a.frames.get_mut(selected) {
                            *f = copied.resized(f.width);
                        }
                    });
                }
            }
            Hit::Clear => self.mutate(screen, |a| {
                if let Some(f) = a.frames.get_mut(selected) {
                    *f = PixelGrid::empty(f.width);
                }
            }),
            Hit::Add => {
                let cells = animation.frames.get(selected).map_or(RESOLUTIONS[0], |f| f.width);
                self.mutate(screen, |a| a.add_frame(PixelGrid::empty(cells)));
                self.selected = animation.frames.len();
            }
            Hit::Remove if animation.frames.len() > 1 => {
                self.mutate(screen, |a| a.remove_frame(selected));
                self.selected = selected.min(animation.frames.len() - 2);
            }
            Hit::Thumb(i) => self.selected = i,
            Hit::GridSize => self.grid_menu = true,
            Hit::GridValue(i) => {
                let cells = RESOLUTIONS[i];
                self.mutate(screen, |a| {
                    for f in &mut a.frames {
                        *f = f.resized(cells);
                    }
                });
                self.grid_menu = false;
                self.zoom = 1.0;
                self.pan = [0.0, 0.0];
            }
            Hit::Paint => self.picker = true,
            Hit::Main(i) => {
                if let Some(&c) = th::SYSTEM_PALETTE.get(i) {
                    self.hsv = rgb_hsv(c & 0x00FF_FFFF);
                }
            }
            Hit::Favorite(0) => hud::add_favorite((0xFF00_0000 | self.rgb()) as i32),
            Hit::Favorite(i) => {
                if let Some(&c) = hud::favorites().get(i - 1) {
                    self.hsv = rgb_hsv(c as u32 & 0x00FF_FFFF);
                }
            }
            _ => {}
        }
    }

    pub fn mouse_dragged(&mut self, _host: &dyn ClientHost, screen: &mut Screen, mouse: [f32; 2]) {
        let Some((l, picker)) = self.last.take() else {
            return;
        };
        if self.painting.is_some() {
            let cells = self.animation(screen).and_then(|a| a.frames.get(self.selected).map(|f| f.width)).unwrap_or(0);
            if let Some((x, y)) = self.cell_at(l.canvas, cells, mouse) {
                self.paint(screen, x, y);
            }
        } else if let Some((hit, rect)) = self.pressed {
            match (hit, picker.as_ref()) {
                (Hit::Speed | Hit::Size, _) => self.drag_slider(screen, hit, rect, mouse[0]),
                (Hit::Box | Hit::Hue, Some(p)) => self.drag_colour(hit, p, mouse),
                _ => {}
            }
        }
        self.last = Some((l, picker));
    }

    pub fn mouse_scrolled(&mut self, screen: &mut Screen, mouse: [f32; 2], vertical: f64) {
        if self.picker || self.grid_menu {
            return;
        }
        let Some((l, picker)) = self.last.take() else {
            return;
        };
        let cells = self.animation(screen).and_then(|a| a.frames.get(self.selected).map(|f| f.width)).unwrap_or(0);
        if cells > 0 && l.canvas.contains(mouse) {
            // Zoom about the pointer: the cell under it stays under it.
            let (origin, cell) = self.view(l.canvas, cells);
            let grid = [(mouse[0] - origin[0]) / cell, (mouse[1] - origin[1]) / cell];
            self.zoom = (self.zoom + vertical as f32 * 0.35).clamp(1.0, MAX_ZOOM);
            let after = l.canvas.w / cells as f32 * self.zoom;
            let centred = l.canvas.x + (l.canvas.w - after * cells as f32) / 2.0;
            let centred_y = l.canvas.y + (l.canvas.h - after * cells as f32) / 2.0;
            self.pan = [mouse[0] - grid[0] * after - centred, mouse[1] - grid[1] * after - centred_y];
        }
        self.last = Some((l, picker));
    }

    pub fn key_pressed(&mut self, _host: &dyn ClientHost, screen: &mut Screen, key: &str) -> PopoverOutcome {
        if let Some((hit, text, all)) = self.field.clone() {
            match key {
                "key.keyboard.escape" | "key.keyboard.enter" | "key.keyboard.keypad.enter" => self.field = None,
                "key.keyboard.backspace" => {
                    let mut text = if all { String::new() } else { text };
                    text.pop();
                    self.type_into(screen, hit, text);
                }
                _ => {}
            }
            return PopoverOutcome::Keep;
        }
        if key == "key.keyboard.escape" {
            if self.grid_menu {
                self.grid_menu = false;
            } else if self.picker {
                self.picker = false;
            } else {
                return PopoverOutcome::Close;
            }
        }
        PopoverOutcome::Keep
    }

    fn type_into(&mut self, screen: &Screen, hit: Hit, text: String) {
        match hit {
            Hit::Hex => {
                let hex = text.trim_start_matches('#');
                if hex.len() == 6
                    && let Ok(v) = u32::from_str_radix(hex, 16)
                {
                    self.hsv = rgb_hsv(v);
                }
            }
            Hit::Channel(i) => {
                if let Ok(v) = text.parse::<u32>() {
                    let shift = 16 - 8 * i;
                    let rgb = (self.rgb() & !(0xFF << shift)) | (v.min(255) << shift);
                    self.hsv = rgb_hsv(rgb);
                }
            }
            Hit::SpeedField => {
                if let Ok(v) = text.parse::<i32>() {
                    let ticks = v.clamp(1, MAX_FRAME_TICKS);
                    self.mutate(screen, |a| a.set_animation_speed(MAX_FRAME_TICKS + 1 - ticks));
                }
            }
            Hit::SizeField => {
                if let Ok(v) = text.parse::<i32>() {
                    self.mutate(screen, |a| a.set_size(v.clamp(1, 10) as f32));
                }
            }
            _ => {}
        }
        self.field = Some((hit, text, false));
    }

    pub fn char_typed(&mut self, screen: &mut Screen, c: char) {
        let Some((hit, text, all)) = self.field.clone() else {
            return;
        };
        let mut text = if all { String::new() } else { text };
        let fits = match hit {
            Hit::Hex => (c.is_ascii_hexdigit() && text.len() < 6) || (c == '#' && text.is_empty()),
            _ => c.is_ascii_digit() && text.len() < 3,
        };
        if fits {
            text.push(c.to_ascii_uppercase());
            self.type_into(screen, hit, text);
        }
    }
}
