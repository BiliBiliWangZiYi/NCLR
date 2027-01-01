//! Lasso selection: a loop drawn on the screen takes the blocks seen through it.
use crate::editor::form;
use super::{join, joins};
use crate::api::{Cx, Line, Overlay, Phase, Pointer, Tool};
use crate::tuning::{EDITOR_REACH, LASSO_STEP};
use crate::world::blocks::Reader;
use crate::world::mask::{Join, Selection};
use crate::world::states::is;
use crate::world::{Bounds, P};
use glam::DVec3;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Lasso {
    join: Join,
    /// Blocks taken behind the first one seen.
    depth: i32,
    include_non_solid: bool,
    /// The loop's directions from the camera, and the camera.
    drawn: Vec<DVec3>,
    /// The last of them still follows the mouse: the end of a straight side.
    loose: bool,
    from: DVec3,
    found: Option<Arc<Mutex<Option<Selection>>>>,
}
/// Even-odd rule on a plane before the camera.
fn inside(p: [f64; 2], loop_: &[[f64; 2]]) -> bool {
    let mut on = false;
    for (i, a) in loop_.iter().enumerate() {
        let b = loop_[(i + 1) % loop_.len()];
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            on = !on;
        }
    }
    on
}
/// The blocks a ray goes through, until `f` says stop.
pub fn walk(from: DVec3, dir: DVec3, reach: f64, mut f: impl FnMut(P) -> bool) {
    let mut at: P = from.to_array().map(|v| v.floor() as i32);
    let step: [i32; 3] = std::array::from_fn(|i| if dir[i] < 0.0 { -1 } else { 1 });
    let each: [f64; 3] = std::array::from_fn(|i| (1.0 / dir[i]).abs());
    let mut next: [f64; 3] = std::array::from_fn(|i| {
        let edge = f64::from(at[i]) + if step[i] > 0 { 1.0 } else { 0.0 };
        if dir[i] == 0.0 { f64::INFINITY } else { (edge - from[i]) / dir[i] }
    });
    loop {
        if !f(at) {
            return;
        }
        let i = if next[0] <= next[1] && next[0] <= next[2] { 0 } else if next[1] <= next[2] { 1 } else { 2 };
        if next[i] > reach {
            return;
        }
        at[i] += step[i];
        next[i] += each[i];
    }
}
impl Lasso {
    /// The mouse went on. While Shift is down one straight side follows it; letting go of Shift
    /// leaves a corner there.
    fn follow(&mut self, d: DVec3, straight: bool) {
        if straight && self.loose {
            self.drawn.pop();
        }
        self.loose = straight;
        if straight || self.drawn.last().is_none_or(|l| l.dot(d) < 0.999_995) {
            self.drawn.push(d);
        }
    }
    fn find(&mut self, cx: &mut Cx<'_>) {
        let middle = self.drawn.iter().sum::<DVec3>().normalize_or(DVec3::Z);
        let right = middle.cross(DVec3::Y).normalize_or(DVec3::X);
        let up = right.cross(middle);
        let loop_: Vec<[f64; 2]> = self.drawn.iter().filter(|d| d.dot(middle) > 0.05).map(|d| [d.dot(right) / d.dot(middle), d.dot(up) / d.dot(middle)]).collect();
        if loop_.len() < 3 {
            return;
        }
        let (from, depth, all) = (self.from, self.depth, self.include_non_solid);
        let reach = EDITOR_REACH as i32;
        let at = from.to_array().map(|v| v as i32);
        let blocks = cx.game.snapshot(Bounds { min: [at[0] - reach, -2048, at[2] - reach], max: [at[0] + reach, 2047, at[2] + reach] });
        let states = cx.states.clone();
        let found = Arc::new(Mutex::new(None));
        self.found = Some(found.clone());
        std::thread::spawn(move || {
            let of = |k: usize| (loop_.iter().map(|p| p[k]).fold(f64::MAX, f64::min), loop_.iter().map(|p| p[k]).fold(f64::MIN, f64::max));
            let ((x0, x1), (y0, y1)) = (of(0), of(1));
            // No more rays than a large screen has points.
            let step = LASSO_STEP.max(((x1 - x0) * (y1 - y0) / 4e6).sqrt());
            let rows = ((y1 - y0) / step) as usize + 1;
            let part = rows / 8 + 1;
            let row = |n: usize| {
                let (mut out, mut read, mut last) = (Selection::default(), Reader::new(&*blocks), None);
                for y in n * part..((n + 1) * part).min(rows) {
                    let y = y0 + y as f64 * step;
                    for x in 0..=((x1 - x0) / step) as usize {
                        let x = x0 + x as f64 * step;
                        if !inside([x, y], &loop_) {
                            continue;
                        }
                        let mut left = None;
                        walk(from, (middle + right * x + up * y).normalize(), 512.0, |p| {
                            let s = read.get(p);
                            let hit = if all { !states.is(s, is::AIR) } else { states.is(s, is::SOLID) };
                            if left.is_none() && !hit {
                                return true;
                            }
                            let n = left.get_or_insert(depth);
                            if hit && last.replace(p) != Some(p) && !out.contains(p) {
                                out.insert(p);
                            }
                            *n -= 1;
                            *n >= 0
                        });
                    }
                }
                out
            };
            let mut out = Selection::default();
            std::thread::scope(|s| {
                let parts: Vec<_> = (0..8).map(|n| s.spawn(move || row(n))).collect();
                parts.into_iter().filter_map(|p| p.join().ok()).for_each(|p| out.join(p, Join::Add));
            });
            *found.lock().unwrap_or_else(|e| e.into_inner()) = Some(out);
        });
    }
    fn poll(&mut self, cx: &mut Cx<'_>) {
        let done = self.found.as_ref().and_then(|f| f.lock().unwrap_or_else(|e| e.into_inner()).take());
        if let Some(s) = done {
            self.found = None;
            join(cx, s, self.join);
        }
    }
}
impl Tool for Lasso {
    fn id(&self) -> &'static str {
        "lasso_select"
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Selects everything inside a loop you draw on the screen. Good for picking one building or tree out of many.", verb: "Draw a loop", hands: &[("use", "Hold and draw round the blocks")] }
    }
    fn name(&self) -> &'static str {
        "Lasso select"
    }
    fn key(&self) -> Option<egui::Key> {
        Some(egui::Key::L)
    }
    fn every_move(&self) -> bool {
        true
    }
    fn settings(&self) -> Value {
        json!({ "join": self.join as u8, "depth": self.depth, "non_solid": self.include_non_solid })
    }
    fn set_settings(&mut self, v: &Value) {
        self.join = [Join::Replace, Join::Add, Join::Subtract, Join::Intersect][v["join"].as_u64().unwrap_or(1).min(3) as usize];
        self.depth = v["depth"].as_i64().unwrap_or(0).clamp(0, i64::from(i32::MAX)) as i32;
        self.include_non_solid = v["non_solid"].as_bool().unwrap_or(false);
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        joins(ui, &mut self.join);
        form::Number::new(&mut self.depth, 0..=64, "Depth").unit("blocks").show(ui);
        form::check(ui, &mut self.include_non_solid, "Plants and water too");
        form::note(ui, "Hold Alt for a straight side, and let go of it to set a corner.");
        self.poll(cx);
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        self.poll(cx);
        let d = DVec3::from_array(e.ray.dir);
        match e.phase {
            Phase::Press => (self.drawn, self.from, self.loose) = (vec![d], DVec3::from_array(e.ray.from), false),
            Phase::Drag if !self.drawn.is_empty() => self.follow(d, e.modifiers.alt),
            Phase::Release => {
                self.find(cx);
                self.drawn.clear();
            }
            Phase::Cancel => self.drawn.clear(),
            _ => {}
        }
    }
    fn draw(&self, out: &mut Overlay) {
        for (i, a) in self.drawn.iter().enumerate() {
            let b = self.drawn[(i + 1) % self.drawn.len()];
            let at = |d: DVec3| (self.from + d * 0.5).to_array();
            out.lines.push(Line { from: at(*a), to: at(b), rgba: [255, 255, 255, if i + 1 == self.drawn.len() { 90 } else { 255 }], width: 3.0 });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn letting_go_of_shift_leaves_a_corner() {
        let d = |x: f64| DVec3::new(x, 0.0, 1.0).normalize();
        let mut l = Lasso { drawn: vec![d(0.0)], ..Default::default() };
        for (x, shift) in [(0.1, true), (0.2, true), (0.2, false), (0.3, true), (0.4, true), (0.4, false), (0.5, false)] {
            l.follow(d(x), shift);
        }
        assert_eq!(l.drawn, [0.0, 0.2, 0.4, 0.5].map(d));
    }
    #[test]
    fn a_ray_walks_every_block_once() {
        let mut seen = vec![];
        walk(DVec3::new(0.5, 0.5, 0.5), DVec3::new(-1.0, 0.0, 0.0), 3.0, |p| {
            seen.push(p[0]);
            true
        });
        assert_eq!(seen, [0, -1, -2, -3]);
        assert!(inside([0.5, 0.5], &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]) != inside([0.2, 0.9], &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]));
    }
}
