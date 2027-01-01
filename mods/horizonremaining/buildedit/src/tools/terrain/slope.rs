//! Slope: a first click sets the target, dragging elsewhere builds a ramp towards it.
use crate::editor::form::Hint;
use crate::editor::{form, theme};
use super::columns::Columns;
use super::field::smooth_step;
use crate::api::{Cx, Hit, Line, Overlay};
use crate::tools::brush::{Brush, BrushTool, Canvas, Shape, Touch, Work, circle};
use crate::tools::keep::{Keep, Keeper, choices};
use crate::tuning::terrain as t;
use crate::world::P;

choices! {
    pub enum Form {
        Plane = "Plane",
        Cone = "Cone",
    }
}
#[derive(Clone)]
pub struct Slope {
    brush: Brush,
    sharpness: f32,
    form: Form,
    target: Option<P>,
    over: Option<P>,
    /// Where the stroke began: it fixes the slope.
    from: Option<P>,
}
impl Default for Slope {
    fn default() -> Self {
        Self { brush: Brush { shape: Shape::Cylinder, radius: t::RADIUS, height: t::ELEVATION_LIMIT }, sharpness: 0.5, form: Form::Plane, target: None, over: None, from: None }
    }
}
impl Keep for Slope {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("radius", &mut self.brush.radius);
        k.field("height", &mut self.brush.height);
        k.field("sharpness", &mut self.sharpness);
        k.field("form", &mut self.form);
    }
}
/// The ramp's height above a place: `a` is the target, `b` the other end.
fn height(form: Form, a: P, b: P, x: f32, z: f32) -> f32 {
    let (dx, dz) = ((b[0] - a[0]) as f32, (b[2] - a[2]) as f32);
    let long = (dx * dx + dz * dz).sqrt();
    if long < 0.5 {
        return a[1] as f32;
    }
    let (x, z) = (x - a[0] as f32, z - a[2] as f32);
    let along = match form {
        Form::Plane => (x * dx + z * dz) / long,
        Form::Cone => (x * x + z * z).sqrt(),
    };
    // Level beyond both ends.
    a[1] as f32 + (b[1] - a[1]) as f32 * (along / long).clamp(0.0, 1.0)
}
impl BrushTool for Slope {
    const ID: &'static str = "slope";
    const ABOUT: crate::api::About = crate::api::About { what: "Builds an even ramp from the place you click first to where you drag.", verb: "Slope", hands: &[("use", "Click the start, then drag along")] };
    const NAME: &'static str = "Slope";
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        form::Number::new(&mut self.brush.radius, 1..=t::RADIUS_MAX, "Size").unit("blocks").show(ui);
        form::Number::new(&mut self.sharpness, 0.0..=1.0, "Sharpness").percent().hold().show(ui);
        form::Number::new(&mut self.brush.height, 1..=t::RADIUS_MAX, "Reach up and down").show(ui).hint("How far above and below the mouse it looks for ground, in blocks.");
        self.form.pick(ui, "Form");
        ui.add_space(theme::GAP);
        let Some(a) = self.target else {
            form::note(ui, &format!("Click with the {} where the slope should end, then hold and drag from its other end.", crate::editor::keys::using().1));
            return;
        };
        ui.label(format!("Target {} {} {}", a[0], a[1], a[2]));
        if let Some(b) = self.from.or(self.over) {
            let (up, far) = (a[1] - b[1], (((a[0] - b[0]).pow(2) + (a[2] - b[2]).pow(2)) as f32).sqrt());
            ui.label(format!("Height difference {up}"));
            ui.label(format!("Angle {:.1}°", (up as f32).atan2(far).to_degrees()));
            ui.label(format!("Distance {far:.1}"));
        }
        if ui.button("Clear target").hint("Enter and Delete do the same.").clicked() {
            self.target = None;
        }
    }
    fn pressed(&mut self, key: egui::Key, _: egui::Modifiers, _: &mut Cx<'_>) -> bool {
        matches!(key, egui::Key::Enter | egui::Key::Delete | egui::Key::Backspace) && self.target.take().is_some()
    }
    fn marks(&self) -> bool {
        self.target.is_none()
    }
    fn hover(&mut self, h: Option<Hit>, _: &mut Cx<'_>) {
        self.over = h.map(|h| h.pos);
    }
    fn shown(&mut self) -> Option<Brush> {
        None
    }
    fn work(&mut self, at: Hit, _: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        let Some(target) = self.target else {
            self.target = Some(at.pos);
            return None;
        };
        self.from = Some(at.pos);
        Some(Box::new(Ramp { options: self.clone(), target, from: at.pos, columns: Columns::default() }))
    }
    fn done(&mut self) {
        self.from = None;
    }
    fn extra(&self, over: Option<Hit>, out: &mut Overlay) {
        if let Some(h) = over {
            circle(h.pos, self.brush.radius, out);
        }
        let Some(a) = self.target else { return };
        let point = |x: f32, y: f32, z: f32| [f64::from(x) + 0.5, f64::from(y) + 1.05, f64::from(z) + 0.5];
        out.cuboid(a.map(|v| f64::from(v) - 0.02), a.map(|v| f64::from(v) + 1.02), [61, 127, 217, 255], 2.0);
        let Some(over) = self.over else { return };
        let b = self.from.unwrap_or(over);
        let line = |from, to, rgba, width| Line { from, to, rgba, width };
        let at = |p: P| point(p[0] as f32, p[1] as f32, p[2] as f32);
        let corner = point(b[0] as f32, a[1] as f32, b[2] as f32);
        out.lines.extend([line(at(a), at(b), [61, 127, 217, 255], 2.0), line(at(a), corner, [255, 255, 255, 140], 1.0), line(corner, at(b), [255, 255, 255, 140], 1.0)]);
        // Its three lengths, where they are.
        let (up, far) = (a[1] - b[1], (((a[0] - b[0]).pow(2) + (a[2] - b[2]).pow(2)) as f64).sqrt());
        if far >= 1.0 {
            let half = |p: [f64; 3], q: [f64; 3]| std::array::from_fn(|i| (p[i] + q[i]) / 2.0);
            let note = crate::editor::measure::note;
            note(half(at(a), at(b)), format!("{:.1}\u{b0}", f64::from(up).atan2(far).to_degrees()));
            note(half(at(a), corner), format!("{far:.1}"));
            if up != 0 {
                note(half(corner, at(b)), up.abs().to_string());
            }
        }
        // The ramp round the mouse as a grid.
        let step = (self.brush.radius / 4).max(t::SLOPE_GRID);
        let r = self.brush.radius / step * step + step;
        let ramp = |x: i32, z: i32| point(x as f32, height(self.form, a, b, x as f32, z as f32), z as f32);
        let middle = [over[0].div_euclid(step) * step, over[2].div_euclid(step) * step];
        for i in (-r..=r).step_by(step as usize) {
            for j in (-r..r).step_by(step as usize) {
                let (x, z) = (middle[0], middle[1]);
                out.lines.push(line(ramp(x + i, z + j), ramp(x + i, z + j + step), [90, 170, 255, 200], 1.0));
                out.lines.push(line(ramp(x + j, z + i), ramp(x + j + step, z + i), [90, 170, 255, 200], 1.0));
            }
        }
    }
}
struct Ramp {
    options: Slope,
    target: P,
    from: P,
    columns: Columns,
}
impl Work for Ramp {
    fn name(&self) -> String {
        "Slope".into()
    }
    fn reach(&self) -> i32 {
        self.options.brush.radius + 2
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let r = self.options.brush.radius;
        // Sharpness 1 has no soft border.
        let soft = 1.0 - self.options.sharpness.clamp(0.0, 1.0);
        let mut dirty = Vec::new();
        let mut last: Option<P> = None;
        for (i, p) in path.iter().enumerate() {
            if last.is_some_and(|l| l == p.at || i + 1 < path.len() && (0..3).all(|k| (l[k] - p.at[k]).abs() * t::TOUCHES_PER_RADIUS < r)) {
                continue;
            }
            last = Some(p.at);
            let (form, a, b) = (self.options.form, self.target, self.from);
            dirty.extend(self.columns.visit(c, p.at, r, self.options.brush.height, |dx, dz, col| {
                let d = ((dx * dx + dz * dz) as f32).sqrt() / (r as f32 + 0.5);
                let w = if soft < 1e-3 { 1.0 } else { smooth_step((1.0 - d) / soft) };
                let more = w > col.weight;
                if more {
                    col.weight = w;
                    col.by = (height(form, a, b, (p.at[0] + dx) as f32, (p.at[2] + dz) as f32) - col.base as f32) * w;
                }
                more
            }));
        }
        dirty.sort_unstable();
        dirty.dedup();
        self.columns.write(c, &dirty);
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{canvas, draw, top};
    use super::*;
    use crate::tools::brush::line;
    #[test]
    fn ramps_reach_their_target() {
        for form in [Form::Plane, Form::Cone] {
            let mut c = canvas(|x, _| if x > 40 { 60 } else { 40 });
            let options = Slope { sharpness: 1.0, form, brush: Brush { radius: 6, height: 30, ..Slope::default().brush }, ..Default::default() };
            let mut w = Ramp { options, target: [41, 60, 0], from: [1, 40, 0], columns: Columns::default() };
            draw(&mut w, &mut c, &line([1, 40, 0], [40, 40, 0]), 5);
            for (x, y) in [(1, 40), (21, 50), (31, 55), (40, 60)] {
                assert!((top(&c, x, 0) - y).abs() <= 1, "{form:?} {x}: {}", top(&c, x, 0));
            }
            assert_eq!(top(&c, 20, 8), 40);
        }
    }
}
