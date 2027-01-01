//! Ruler: measures between points, or draws a circle round one.
use crate::editor::form::Hint;
use crate::editor::form;
use super::points::Points;
use crate::api::{Cx, Line, Overlay, Pointer, Tool};
use crate::tools::keep::{Keep, Keeper};
use egui::{Key, Modifiers};
use glam::DVec3;
use serde_json::Value;

#[derive(Clone)]
struct Options {
    /// Blocks from end to end instead of the distance.
    count: bool,
    circle: bool,
    parts: i32,
}
impl Default for Options {
    fn default() -> Self {
        Self { count: true, circle: false, parts: 2 }
    }
}
impl Keep for Options {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("block_count", &mut self.count);
        k.field("circle", &mut self.circle);
        k.field("parts", &mut self.parts);
    }
}
/// Blocks a straight row between two points has, both ends included.
fn count(a: DVec3, b: DVec3) -> i64 {
    (b - a).abs().max_element().round() as i64 + 1
}
/// Yaw and pitch of the way from `a` to `b`, as the game counts them.
fn angles(a: DVec3, b: DVec3) -> (f64, f64) {
    let d = b - a;
    ((-d.x).atan2(d.z).to_degrees() + 0.0, (-d.y).atan2(d.x.hypot(d.z)).to_degrees() + 0.0)
}
#[derive(Default)]
pub struct Ruler {
    o: Options,
    points: Points<()>,
}
/// The strokes of a digit as on a pocket calculator: top, upper left and right, middle, lower
/// left and right, bottom.
const DIGITS: [u8; 10] = [0b1110111, 0b0010010, 0b1011101, 0b1011011, 0b0111010, 0b1101011, 0b1101111, 0b1010010, 0b1111111, 0b1111011];
const STROKES: [[[f64; 2]; 2]; 7] = [[[0.0, 2.0], [1.0, 2.0]], [[0.0, 1.0], [0.0, 2.0]], [[1.0, 1.0], [1.0, 2.0]], [[0.0, 1.0], [1.0, 1.0]], [[0.0, 0.0], [0.0, 1.0]], [[1.0, 0.0], [1.0, 1.0]], [[0.0, 0.0], [1.0, 0.0]]];
impl Ruler {
    fn all(&self) -> Vec<DVec3> {
        self.points.all.iter().map(|p| p.at).collect()
    }
    fn number(&self, n: i64, at: DVec3, out: &mut Overlay) {
        let Some((eye, looks)) = crate::editor::camera::view() else { return };
        let size = ((at - eye).length() * 0.012).clamp(0.12, 6.0);
        let right = looks.cross(DVec3::Y).try_normalize().unwrap_or(DVec3::X);
        let up = right.cross(looks);
        let text = n.to_string();
        let left = -(text.len() as f64 * 1.6 - 0.6) / 2.0;
        for (i, d) in text.bytes().enumerate() {
            for (k, s) in STROKES.iter().enumerate() {
                if DIGITS[usize::from(d - b'0')] >> (6 - k) & 1 == 1 {
                    let [from, to] = s.map(|p| (at + right * (left + i as f64 * 1.6 + p[0]) * size + up * (p[1] + 1.0) * size).to_array());
                    out.lines.push(Line { from, to, rgba: [255, 255, 255, 255], width: -3.0 });
                }
            }
        }
    }
}
impl Tool for Ruler {
    fn id(&self) -> &'static str {
        "ruler"
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Measures the length between points and marks even parts along it. Nothing is placed in the world.", verb: "Set a point", hands: &[("use", "Click to set the next point")] }
    }
    fn name(&self) -> &'static str {
        "Ruler"
    }
    fn settings(&self) -> Value {
        Keeper::save(&mut self.o.clone())
    }
    fn set_settings(&mut self, v: &Value) {
        Keeper::load(&mut self.o, v);
    }
    fn clicks(&self) -> bool {
        true
    }
    fn pressed(&mut self, key: Key, m: Modifiers, cx: &mut Cx<'_>) -> bool {
        if key == Key::Enter && !self.points.all.is_empty() {
            self.points.clear();
            return true;
        }
        self.points.pressed(key, m, cx)
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        form::check(ui, &mut self.o.count, "Count blocks").hint("Shows how many blocks lie on the line. Off, it shows the distance.");
        form::check(ui, &mut self.o.circle, "Circle").hint("Draws the circle round the first point that goes through the second.");
        self.points.options(ui);
        let all = self.all();
        let Some(first) = all.first().copied() else { return };
        let (min, max) = all.iter().fold((first, first), |(a, b), p| (a.min(*p), b.max(*p)));
        let sum = |f: fn(DVec3) -> f64| all.windows(2).map(|w| f(w[1] - w[0])).sum::<f64>();
        let whole = |v: DVec3| format!("{} {} {}", v.x.floor(), v.y.floor(), v.z.floor());
        form::group(ui, "Measured", true, |ui| {
            let mut row = |name: &str, value: String| form::row(ui, name, |ui| ui.monospace(value));
            row("Straight", format!("{:.2}", sum(DVec3::length)));
            row("Along axes", format!("{:.0}", sum(|d| d.abs().element_sum())));
            row("Min", whole(min));
            row("Max", whole(max));
            row("Size", whole(max.floor() - min.floor() + 1.0));
            if let [a, b] = all[..] {
                let (yaw, pitch) = angles(a, b);
                row("Yaw", format!("{yaw:.1}"));
                row("Pitch", format!("{pitch:.1}"));
            }
        });
        if all.len() < 2 {
            return;
        }
        if ui.button("Select center").hint("Selects the block in the middle").clicked() {
            let c = ((min + max) / 2.0).floor().as_ivec3().to_array();
            *cx.selection = crate::world::mask::Selection::of_box(crate::world::Bounds { min: c, max: c });
        }
        form::row(ui, "Parts", |ui| {
            form::Number::new(&mut self.o.parts, 2..=1000, "Parts").bare(ui, ui.scope_id().with("parts"), form::room(ui));
            let n = self.o.parts.max(1);
            if ui.button("Split").hint("Into this many equal parts").clicked() {
                if (n as usize).saturating_mul(all.len() - 1) > 10_000 {
                    return crate::editor::say("These are too many points: at most 10 000");
                }
                self.points.change();
                let mut new = vec![self.points.all[0].clone()];
                for w in all.windows(2) {
                    new.extend((1..=n).map(|i| super::points::Point { at: w[0].lerp(w[1], f64::from(i) / f64::from(n)), more: () }));
                }
                self.points.all = new;
                self.points.select(None);
            }
        });
    }
    fn pointer(&mut self, e: Pointer, _: &mut Cx<'_>) {
        self.points.pointer(&e);
    }
    fn draw(&self, out: &mut Overlay) {
        self.leaves(out);
        self.points.draw(out);
    }
    fn came(&mut self, _: &str, _: &str) {
        self.points = Points::default();
    }
    fn leaves(&self, out: &mut Overlay) {
        let all = self.all();
        if self.o.circle && all.len() > 1 {
            let (c, r) = (all[0], (all[1] - all[0]).length());
            let ring: Vec<DVec3> = (0..=96).map(|i| f64::from(i) / 96.0 * std::f64::consts::TAU).map(|a| c + DVec3::new(a.cos(), 0.0, a.sin()) * r).collect();
            out.lines.extend(ring.windows(2).map(|w| Line { from: w[0].to_array(), to: w[1].to_array(), rgba: [255, 255, 255, 255], width: -2.0 }));
        }
        for w in all.windows(2) {
            out.lines.push(Line { from: w[0].to_array(), to: w[1].to_array(), rgba: [120, 220, 255, 255], width: -3.0 });
            self.number(if self.o.count && !self.o.circle { count(w[0], w[1]) } else { (w[1] - w[0]).length().round() as i64 }, (w[0] + w[1]) / 2.0, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn measures() {
        let (a, b) = (DVec3::new(0.5, 0.5, 0.5), DVec3::new(9.5, 0.5, 3.5));
        assert_eq!(count(a, b), 10);
        let turned = |x, y, z| angles(DVec3::ZERO, DVec3::new(x, y, z));
        // South is 0, west 90, north 180, east -90; down is positive.
        assert!((turned(-1.0, 0.0, 0.0).0 - 90.0).abs() < 1e-9 && (turned(1.0, 0.0, 0.0).0 + 90.0).abs() < 1e-9);
        assert!((turned(0.0, -1.0, 1.0).1 - 45.0).abs() < 1e-9);
    }
}
