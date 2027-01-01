//! The user's own pattern: squares painted by hand, the light and dark of a picture, or a formula.
use super::formula::{CALLS, Formula};
use crate::editor::form::{self, Hint};
use crate::editor::theme;
use egui::{Rect, Sense, Stroke, StrokeKind, Ui, vec2};
use serde_json::{Value, json};
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum By {
    Drawn,
    Formula,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Own {
    pub by: By,
    /// Squares to a side, and how light each is, row by row.
    side: usize,
    cells: Vec<u8>,
    text: String,
    /// What `text` says; kept from before while it is wrong.
    formula: Formula,
    trouble: Option<String>,
}
/// Squares to a side a drawing can have.
const SIDES: [usize; 3] = [8, 16, 32];
/// Pictures are brought to this.
const PICTURE: usize = 64;
/// The shades to paint with, dark to light.
const SHADES: [u8; 5] = [0, 64, 128, 192, 255];
const FORMULA: &str = "fract(dist(x, z) + angle(x, z))";
/// Drawings to start from: a name and how light a square is, of `n` to a side.
type Start = (&'static str, fn(usize, usize, usize) -> u8);
const STARTS: [Start; 9] = [
    ("Herringbone", |x, y, n| {
        // Bricks of 2 by 1, turned by turns: a brick is known by its first square.
        let w = n / 8;
        let (a, b) = (x / w, y / w);
        let (a, b) = match (a + 8 - b) % 4 {
            0 | 3 => (a, b),
            1 => ((a + 7) % 8, b),
            _ => (a, (b + 7) % 8),
        };
        SHADES[(a * 2 + b * 3 + a / 3) % 5]
    }),
    ("Basket weave", |x, y, n| {
        let q = n / 4;
        let strip = if (x / q + y / q).is_multiple_of(2) { y % q } else { x % q };
        SHADES[strip * 4 / q.max(1) % 5]
    }),
    ("Tiles", |x, y, n| if x % (n / 2) == 0 || y % (n / 2) == 0 { 0 } else { 192 + (x / (n / 2) + y / (n / 2)) as u8 % 2 * 63 }),
    ("Diagonal", |x, y, n| SHADES[(x + y) % n * 5 / n]),
    ("Zigzag", |x, y, n| { let h = n / 2; SHADES[((x % h).min(h - x % h) + y) % n * 5 / n] }),
    ("Diamonds", |x, y, n| { let h = n / 2; SHADES[((x % n).abs_diff(h) + (y % n).abs_diff(h)).min(n - 1) * 5 / n] }),
    ("Circles", |x, y, n| { let d = |v: usize| v as f32 + 0.5 - n as f32 / 2.0; SHADES[((d(x).hypot(d(y)) / n as f32 * 8.0) as usize).min(4)] }),
    ("Cross", |x, y, n| { let near = |v: usize| (v * 2 + 1).abs_diff(n) < n / 3; if near(x) || near(y) { 255 } else { 0 } }),
    ("Empty", |_, _, _| 0),
];
/// Formulas to start from.
const FORMULAS: [(&str, &str); 6] = [
    ("Spiral", FORMULA),
    ("Waves", "0.5 + 0.25 * (sin(x * 6) + sin(z * 6))"),
    ("Diagonal stripes", "fract(x + z)"),
    ("Islands", "noise(x, y, z) * 0.7 + noise(x * 3, y * 3, z * 3) * 0.3"),
    ("Old paving", "if(edges(x, 0, z) < 0.08, 0, 0.2 + 0.8 * cells(x, 0, z))"),
    ("Sprinkles", "if(rand(x * 12, y * 12, z * 12) > 0.9, 1, 0.3)"),
];
impl Default for Own {
    fn default() -> Self {
        let mut own = Self { by: By::Drawn, side: 16, cells: vec![], text: FORMULA.into(), formula: Formula::read(FORMULA).expect("the first formula is right"), trouble: None };
        own.start(STARTS[0].1);
        own
    }
}
impl Own {
    fn start(&mut self, f: fn(usize, usize, usize) -> u8) {
        self.cells = (0..self.side * self.side).map(|i| f(i % self.side, i / self.side, self.side)).collect();
    }
    /// Drawings count in squares, formulas in patches.
    pub fn at(&self, flat: [f64; 2], p: [f64; 3], seed: u64) -> f32 {
        match self.by {
            By::Drawn => {
                let [x, y] = flat.map(|v| (v.floor() as i64).rem_euclid(self.side as i64) as usize);
                f32::from(self.cells[y * self.side + x]) / 255.0
            }
            By::Formula => self.formula.at(p, seed),
        }
    }
    pub fn save(&self) -> Value {
        let cells: String = self.cells.iter().map(|c| format!("{c:02x}")).collect();
        json!({ "by": if self.by == By::Drawn { "drawn" } else { "formula" }, "side": self.side, "cells": cells, "formula": self.text })
    }
    pub fn load(&mut self, v: &Value) {
        match v["by"].as_str() {
            Some("drawn") => self.by = By::Drawn,
            Some("formula") => self.by = By::Formula,
            _ => {}
        }
        if let (Some(side), Some(cells)) = (v["side"].as_u64(), v["cells"].as_str()) {
            let read: Option<Vec<u8>> = cells.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
            if let Some(read) = read.filter(|r| (1..=PICTURE as u64).contains(&side) && r.len() as u64 == side * side) {
                (self.side, self.cells) = (side as usize, read);
            }
        }
        if let Some(t) = v["formula"].as_str() {
            self.write(t.into());
        }
    }
    fn write(&mut self, text: String) {
        match Formula::read(&text) {
            Ok(f) => (self.formula, self.trouble) = (f, None),
            Err(e) => self.trouble = Some(e),
        }
        self.text = text;
    }
    /// Another number of squares, the drawing kept as well as it goes.
    fn resize(&mut self, side: usize) {
        let old = self.side;
        self.cells = (0..side * side).map(|i| self.cells[i / side * old / side * old + i % side * old / side]).collect();
        self.side = side;
    }
    /// The light and dark of a picture, from its darkest to its lightest part.
    fn picture(&mut self, file: &std::path::Path) -> Result<(), String> {
        let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
        let ([w, h], rgba) = crate::tools::build::fetch::decode(&bytes)?.levels.swap_remove(0);
        let (w, h) = (w as usize, h as usize);
        // The middle of a picture that is no square.
        let edge = w.min(h);
        let n = PICTURE.min(edge);
        let (left, top) = ((w - edge) / 2, (h - edge) / 2);
        let mut grey = Vec::with_capacity(n * n);
        for (y, x) in (0..n * n).map(|i| (i / n, i % n)) {
            let (mut sum, mut many) = (0.0f32, 0.0f32);
            for py in y * edge / n..((y + 1) * edge / n).max(y * edge / n + 1) {
                for px in x * edge / n..((x + 1) * edge / n).max(x * edge / n + 1) {
                    let p = &rgba[((top + py) * w + left + px) * 4..][..4];
                    sum += (0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2])) * f32::from(p[3]) / 255.0;
                    many += 1.0;
                }
            }
            grey.push(sum / many);
        }
        let (low, high) = grey.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        self.cells = grey.iter().map(|v| ((v - low) / (high - low).max(1.0) * 255.0) as u8).collect();
        (self.side, self.by) = (n, By::Drawn);
        Ok(())
    }
    pub fn options(&mut self, ui: &mut Ui) {
        form::pick(ui, "Made by", &mut self.by, &[(By::Drawn, "Drawing"), (By::Formula, "Formula")]);
        match self.by {
            By::Drawn => self.draw(ui),
            By::Formula => self.written(ui),
        }
    }
    fn draw(&mut self, ui: &mut Ui) {
        let t = theme::now();
        let shade_id = egui::Id::unique("buildedit own shade");
        let mut shade = ui.data(|d| d.get_temp::<u8>(shade_id)).unwrap_or(255);
        let wide = form::room(ui);
        let swatch = 26.0;
        let size = (wide - swatch - 10.0).min(200.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
            let one = size / self.side as f32;
            for (i, c) in self.cells.iter().enumerate() {
                let at = rect.min + vec2((i % self.side) as f32 * one, (i / self.side) as f32 * one);
                ui.painter().rect_filled(Rect::from_min_size(at, vec2(one, one)), 0.0, egui::Color32::from_gray(24 + (f32::from(*c) * 0.85) as u8));
            }
            if self.side <= 16 {
                for i in 1..self.side {
                    let line = Stroke::new(1.0, egui::Color32::from_black_alpha(70));
                    ui.painter().vline(rect.left() + i as f32 * one, rect.y_range(), line);
                    ui.painter().hline(rect.x_range(), rect.top() + i as f32 * one, line);
                }
            }
            ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, t.line), StrokeKind::Outside);
            let cell = |p: egui::Pos2| [((p.x - rect.left()) / one).floor() as i32, ((p.y - rect.top()) / one).floor() as i32];
            let inside = |c: [i32; 2]| c.iter().all(|v| (0..self.side as i32).contains(v)).then(|| c[1] as usize * self.side + c[0] as usize);
            if let Some(p) = r.interact_pointer_pos() {
                if ui.input(|i| i.pointer.secondary_down()) {
                    if let Some(i) = inside(cell(p)) {
                        shade = self.cells[i];
                    }
                } else if ui.input(|i| i.pointer.primary_down()) {
                    // Nothing is left out when the mouse is quick.
                    let from = p - ui.input(|i| i.pointer.delta());
                    let steps = ((p - from).length() / one * 2.0).ceil().clamp(1.0, 200.0) as usize;
                    let hit: Vec<usize> = (0..=steps).filter_map(|k| inside(cell(from + (p - from) * (k as f32 / steps as f32)))).collect();
                    hit.into_iter().for_each(|i| self.cells[i] = shade);
                }
            }
            r.explain("Drawing", "", "Paint the squares: dark ones become the first block of the mix, light ones the last. Right click takes the shade of a square. It repeats on all sides.");
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for (i, s) in SHADES.iter().enumerate() {
                    let (rect, r) = ui.allocate_exact_size(vec2(swatch, swatch), Sense::click());
                    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, shade == *s, format!("Shade {}", i + 1)));
                    if r.clicked() {
                        shade = *s;
                    }
                    ui.painter().rect(rect, 4.0, egui::Color32::from_gray(24 + (f32::from(*s) * 0.85) as u8), if shade == *s { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, t.line) }, StrokeKind::Inside);
                    r.hint("The shade to paint with. The darkest is the first block of the mix, the lightest the last.");
                }
            });
        });
        ui.data_mut(|d| d.insert_temp(shade_id, shade));
        let mut start = None;
        form::halves(ui, |ui| {
            let r = ui.button("Start from...").hint("Puts a ready-made drawing there, to change it as you like.");
            egui::Popup::menu(&r).show(|ui| {
                form::entries(ui);
                for (name, f) in STARTS {
                    if ui.button(name).clicked() {
                        start = Some(f);
                    }
                }
            });
        }, |ui| {
            let r = ui.button("Picture...").hint("Takes the light and dark of a picture from this computer (PNG, JPEG or WebP).");
            static FILE: Mutex<Option<crate::files::pick::Pick>> = Mutex::new(None);
            egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(330.0).show(|ui| {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 8)).show(ui, |ui| {
                    let home = std::env::home_dir().unwrap_or_default();
                    let from = Some(home.join("Pictures")).filter(|p| p.is_dir()).unwrap_or(home);
                    let file = FILE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().show(ui, &from, &["png", "jpg", "jpeg", "webp"]);
                    if let Some(file) = file {
                        if let Err(e) = self.picture(&file) {
                            crate::editor::say(e);
                        }
                        ui.close();
                    }
                });
            });
        });
        if let Some(f) = start {
            if !SIDES.contains(&self.side) {
                self.side = 16;
            }
            self.start(f);
        }
        let mut side = self.side;
        let named = SIDES.map(|s| (s, match s { 8 => "8", 16 => "16", _ => "32" }));
        if form::pick(ui, "Squares", &mut side, &named) {
            self.resize(side);
        }
    }
    fn written(&mut self, ui: &mut Ui) {
        let mut text = self.text.clone();
        let r = form::text(ui, "own formula", &mut text, "fract(x + z)");
        if r.hint("Gives a value from 0 to 1 for each place: 0 is the first block of the mix, 1 the last. x, y and z count patches.").changed() {
            self.write(text);
        }
        if let Some(e) = &self.trouble {
            form::problem(ui, e.clone());
        }
        form::halves(ui, |ui| {
            let r = ui.button("Examples...").hint("Puts a ready-made formula there, to change it as you like.");
            egui::Popup::menu(&r).show(|ui| {
                form::entries(ui);
                for (name, f) in FORMULAS {
                    if ui.button(name).clicked() {
                        self.write(f.into());
                    }
                }
            });
        }, |ui| {
            let r = ui.button("What can I use?").hint("Lists the signs and functions a formula can have.");
            egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(320.0).show(|ui| {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    form::note(ui, "x, y, z: the place, counted in patches. + - * / % ^ < > ( ) and pi.");
                    for (name, n, what) in CALLS {
                        ui.label(egui::RichText::new(format!("{name}({})", ["x", "x, z", "x, y, z"][n - 1])).monospace());
                        form::note(ui, what);
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drawings_repeat_and_are_kept() {
        for (name, f) in STARTS {
            for side in SIDES {
                let mut own = Own { side, ..Own::default() };
                own.start(f);
                assert_eq!(own.cells.len(), side * side);
                assert!(name == "Empty" || own.cells.iter().any(|c| *c != own.cells[0]), "{name} {side}");
                assert_eq!(own.at([-1.0, 0.0], [0.0; 3], 0), own.at([side as f64 - 1.0, side as f64], [0.0; 3], 0));
                let mut back = Own::default();
                back.load(&own.save());
                assert_eq!(back, own);
                own.resize(16);
                assert_eq!(own.cells.len(), 256);
            }
        }
        for (name, f) in FORMULAS {
            let mut own = Own::default();
            own.write(f.into());
            assert_eq!(own.trouble, None, "{name}");
        }
        let mut own = Own::default();
        own.load(&json!({ "side": 9999, "cells": "zz", "formula": "x +" }));
        assert!(own.cells.len() == 256 && own.trouble.is_some());
    }
}
