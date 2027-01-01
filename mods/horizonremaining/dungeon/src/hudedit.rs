//! Moving and sizing what the HUD shows, after NoammAddons' editor.

use crate::cfg::change;
use crate::gui::Want;
use crate::hud::{self, ELEMENTS, Element};
use crate::pen::{Pen, Rect, WHITE, accent, faded, inside, rgba};
use std::collections::HashMap;

const NEAR: f32 = 5.0;
const GUIDE: u32 = rgba(255, 220, 60, 255);
const BAND: u32 = rgba(80, 140, 255, 255);

#[derive(Default)]
pub struct Editor {
    /// Those chosen, the first leads.
    chosen: Vec<&'static str>,
    /// Where the pointer was, and where each was.
    drag: Option<([f32; 2], Vec<(&'static str, [f32; 2])>)>,
    band: Option<[f32; 2]>,
    guides: [Vec<f32>; 2],
    grid: bool,
    snap: bool,
    step: u32,
    sure: bool,
    boxes: HashMap<&'static str, Rect>,
    size: [f32; 2],
    mouse: [f32; 2],
}
fn overlap(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}
impl Editor {
    fn step(&self) -> f32 {
        if self.step == 0 { 10.0 } else { self.step as f32 }
    }
    fn buttons(&self) -> [(Rect, String); 5] {
        let (c, y) = (self.size[0] / 2.0, self.size[1] - 40.0);
        [
            ([c - 160.0, y, 80.0, 20.0], if self.snap { "§aSnap: ON" } else { "§7Snap: OFF" }.to_owned()),
            ([c - 75.0, y, 80.0, 20.0], if self.grid { format!("§aGrid: ON §7({}px)", self.step()) } else { "§7Grid: OFF".to_owned() }),
            ([c + 10.0, y, 35.0, 20.0], "§7-".to_owned()),
            ([c + 50.0, y, 35.0, 20.0], "§7+".to_owned()),
            ([c + 90.0, y, 70.0, 20.0], if self.sure { "§c§lConfirm?" } else { "§cReset" }.to_owned()),
        ]
    }
    fn shown() -> impl Iterator<Item = &'static Element> {
        ELEMENTS.iter().copied().flatten().filter(|e| (e.on)())
    }
    pub fn draw(&mut self, pen: &mut Pen) {
        (self.size, self.mouse) = (pen.size(), pen.mouse);
        let [w, h] = self.size;
        let lead = accent();
        self.follow();
        if self.grid {
            let step = self.step();
            for n in 0..=(w / step) as u32 {
                pen.rect([n as f32 * step, 0.0, 1.0, h], rgba(255, 255, 255, 30));
            }
            for n in 0..=(h / step) as u32 {
                pen.rect([0.0, n as f32 * step, w, 1.0], rgba(255, 255, 255, 30));
            }
            pen.rect([0.0, h / 2.0, w, 1.0], WHITE);
            pen.rect([w / 2.0, 0.0, 1.0, h], WHITE);
        }
        for element in Self::shown() {
            let [x, y, scale] = hud::placed(element);
            let own = self.chosen.contains(&element.id);
            if let Some(kept) = self.boxes.get(element.id).copied() {
                let lit = pen.over(kept) || (own && self.drag.is_some());
                pen.rect(kept, rgba(10, 10, 10, 150));
                for y in [kept[1], kept[1] + kept[3] - 1.0] {
                    pen.rect([kept[0], y, kept[2], 1.0], if lit { lead } else { rgba(255, 255, 255, 40) });
                }
            }
            let [wide, tall] = pen.moved([x, y], scale, |pen| hud::draw(element, pen, true)).unwrap_or([20.0, 9.0]).map(|n| n * scale);
            let left = if element.centred { x - wide / 2.0 } else { x };
            self.boxes.insert(element.id, [left, y, wide, tall]);
            if own {
                pen.border([left - 1.0, y - 1.0, wide + 2.0, tall + 2.0], lead, 1.0);
            }
        }
        for at in &self.guides[0] {
            pen.rect([*at, 0.0, 1.0, h], GUIDE);
        }
        for at in &self.guides[1] {
            pen.rect([0.0, *at, w, 1.0], GUIDE);
        }
        if let Some(band) = self.banded() {
            pen.rect(band, faded(BAND, 40.0));
            pen.border(band, BAND, 1.0);
        }
        if let [id] = self.chosen[..] && let Some(element) = Self::shown().find(|e| e.id == id) {
            self.tell(pen, element);
        }
        for (rect, label) in self.buttons() {
            let over = pen.over(rect);
            pen.rect(rect, if over { rgba(45, 45, 45, 220) } else { rgba(30, 30, 30, 200) });
            pen.border(rect, rgba(60, 60, 60, 255), 1.0);
            pen.middle(&label, [rect[0] + rect[2] / 2.0, rect[1] + 6.0], if over { lead } else { WHITE }, 1.0);
        }
    }
    fn tell(&self, pen: &mut Pen, element: &Element) {
        let [x, y, scale] = hud::placed(element);
        let fields = [("X", format!("{x:.0}")), ("Y", format!("{y:.0}")), ("Scale", format!("{scale:.1}"))];
        let wide = pen.width(element.name) + 18.0 + fields.iter().map(|f| pen.width(f.0) + 46.0).sum::<f32>();
        let mut at = (self.size[0] - wide) / 2.0;
        pen.rect([at, 8.0, wide, 20.0], rgba(15, 15, 15, 200));
        pen.rect([at, 26.0, wide, 2.0], accent());
        at = pen.text(element.name, [at + 4.0, 14.0], accent()) + 10.0;
        for (label, value) in fields {
            at = pen.text(&format!("§7{label}"), [at, 14.0], WHITE) + 4.0;
            pen.rect([at, 11.0, 34.0, 14.0], rgba(30, 30, 30, 200));
            pen.middle(&value, [at + 17.0, 14.0], WHITE, 1.0);
            at += 42.0;
        }
    }
    fn banded(&self) -> Option<Rect> {
        let [x, y] = self.band?;
        let [mx, my] = self.mouse;
        Some([x.min(mx), y.min(my), (mx - x).abs(), (my - y).abs()])
    }
    fn follow(&mut self) {
        let Some(([fx, fy], origins)) = &self.drag else { return };
        let mut by = [self.mouse[0] - fx, self.mouse[1] - fy];
        self.guides = Default::default();
        let Some((lead, from)) = origins.first() else { return };
        if self.grid {
            let step = self.step();
            by = std::array::from_fn(|n| ((from[n] + by[n]) / step).round() * step - from[n]);
        } else if self.snap && let Some(own) = self.boxes.get(lead) {
            let element = Self::shown().find(|e| e.id == *lead);
            // The box is where the last frame drew it: moved to where it goes now.
            let kept = element.map(hud::placed).unwrap_or_default();
            for axis in 0..2 {
                let at = own[axis] - kept[axis] + from[axis] + by[axis];
                let edges = [at, at + own[axis + 2] / 2.0, at + own[axis + 2]];
                let others = Self::shown().filter(|e| !self.chosen.contains(&e.id)).filter_map(|e| self.boxes.get(e.id));
                let targets = std::iter::once(self.size[axis] / 2.0).chain(others.flat_map(|b| [b[axis], b[axis] + b[axis + 2] / 2.0, b[axis] + b[axis + 2]]));
                let best = targets.flat_map(|t| edges.map(|e| (t - e, t))).filter(|t| t.0.abs() <= NEAR).min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
                if let Some((more, guide)) = best {
                    by[axis] += more;
                    self.guides[axis].push(guide);
                }
            }
        }
        let mut c = change();
        for (id, [x, y]) in origins {
            let Some(element) = ELEMENTS.iter().copied().flatten().find(|e| e.id == *id) else { continue };
            let scale = c.huds.get(*id).map_or(1.0, |h| h[2]);
            let _ = element;
            c.huds.insert((*id).to_owned(), [(x + by[0]).round(), (y + by[1]).round(), scale]);
        }
        c.dirty = true;
    }
    fn at(&self, mouse: [f32; 2]) -> Option<&'static Element> {
        Self::shown().filter(|e| self.boxes.get(e.id).is_some_and(|b| inside(*b, mouse))).last()
    }
    pub fn press(&mut self, mouse: [f32; 2], button: i32, shift: bool, wants: &mut Vec<Want>) {
        self.mouse = mouse;
        if let Some(n) = self.buttons().iter().position(|b| inside(b.0, mouse)) {
            wants.push(Want::Click(1.0));
            let step = self.step() as u32;
            match n {
                0 => self.snap = !self.snap,
                1 => self.grid = !self.grid,
                2 => (self.step, self.grid) = (step.saturating_sub(5).max(5), true),
                3 => (self.step, self.grid) = ((step + 5).min(50), true),
                _ if self.sure => {
                    let mut c = change();
                    c.huds.clear();
                    c.dirty = true;
                }
                _ => {}
            }
            self.sure = n == 4 && !self.sure;
            return;
        }
        if button != 0 {
            return;
        }
        let Some(element) = self.at(mouse) else {
            if !shift {
                self.chosen.clear();
            }
            self.band = Some(mouse);
            return;
        };
        if self.chosen.contains(&element.id) && shift {
            self.chosen.retain(|c| *c != element.id);
            return;
        }
        if !self.chosen.contains(&element.id) && !shift {
            self.chosen.clear();
        }
        self.chosen.retain(|c| *c != element.id);
        self.chosen.insert(0, element.id);
        let origins = self.chosen.iter().filter_map(|id| Self::shown().find(|e| e.id == *id)).map(|e| (e.id, [hud::placed(e)[0], hud::placed(e)[1]])).collect();
        self.drag = Some((mouse, origins));
    }
    pub fn release(&mut self) {
        if let Some(band) = self.banded() {
            for element in Self::shown().filter(|e| self.boxes.get(e.id).is_some_and(|b| overlap(*b, band))) {
                if !self.chosen.contains(&element.id) {
                    self.chosen.push(element.id);
                }
            }
        }
        (self.band, self.drag, self.guides) = (None, None, Default::default());
    }
    fn change_all(&self, ids: &[&'static str], with: impl Fn(&mut [f32; 3])) {
        for element in Self::shown().filter(|e| ids.contains(&e.id)) {
            let mut at = hud::placed(element);
            with(&mut at);
            let mut c = change();
            c.huds.insert(element.id.to_owned(), at);
            c.dirty = true;
        }
    }
    pub fn wheel(&mut self, mouse: [f32; 2], up: f32) {
        let ids = match self.at(mouse) {
            Some(e) if !self.chosen.contains(&e.id) => vec![e.id],
            _ => self.chosen.clone(),
        };
        if !ids.is_empty() {
            self.change_all(&ids, |at| at[2] = ((at[2] * 10.0 + up.signum()).round() / 10.0).clamp(0.3, 5.0));
        } else if self.grid {
            self.step = (self.step() + up.signum() * 5.0).clamp(5.0, 50.0) as u32;
        }
    }
    pub fn key(&mut self, name: &str, shift: bool) {
        let far = if shift { 10.0 } else { 1.0 };
        let [x, y] = match name {
            "left" => [-far, 0.0],
            "right" => [far, 0.0],
            "up" => [0.0, -far],
            "down" => [0.0, far],
            _ => return,
        };
        self.change_all(&self.chosen, |at| (at[0], at[1]) = (at[0] + x, at[1] + y));
    }
}