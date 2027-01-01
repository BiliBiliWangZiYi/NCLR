//! Elevation: raises, lowers and flattens the ground under a cylinder.
use crate::editor::form::{self, Hint};
use super::columns::Columns;
use super::field::smooth_step;
use crate::api::{Cx, Hit, Overlay};
use crate::tools::brush::{Brush, BrushTool, Canvas, Shape, Touch, Work, circle};
use crate::tools::keep::{Keep, Keeper, choices};
use crate::tuning::terrain as t;
use std::sync::Arc;

choices! {
    pub enum Mode {
        Raise = "Raise",
        Lower = "Lower",
        Flatten = "Flatten" => "Level",
        FlattenUp = "Flatten up" => "Level, only fill",
        FlattenDown = "Flatten down" => "Level, only cut",
    }
}
choices! {
    pub enum Apply {
        Continuous = "Continuously" => "While held",
        Once = "Once" => "Once a stroke",
    }
}
choices! {
    pub enum Falloff {
        Smooth = "Smooth",
        Linear = "Linear",
        Sphere = "Sphere",
        Spike = "Spike",
        Flat = "Flat",
        Heightmap = "Heightmap" => "From a picture",
    }
}
impl Falloff {
    /// 1 in the middle, 0 at the border; `d` the same way round.
    pub fn at(self, d: f32) -> f32 {
        let d = d.clamp(0.0, 1.0);
        match self {
            Falloff::Smooth => smooth_step(1.0 - d),
            Falloff::Linear => 1.0 - d,
            Falloff::Sphere => (1.0 - d * d).sqrt(),
            Falloff::Spike => (1.0 - d) * (1.0 - d),
            Falloff::Flat | Falloff::Heightmap => 1.0,
        }
    }
}
/// The falloff as a small curve.
pub fn curve(ui: &mut egui::Ui, f: impl Fn(f32) -> f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(crate::editor::form::room(ui), 36.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);
    let points = (0..=48).map(|i| {
        let x = i as f32 / 48.0;
        egui::pos2(rect.left() + x * rect.width(), rect.bottom() - 2.0 - f((x * 2.0 - 1.0).abs()).clamp(0.0, 1.0) * (rect.height() - 4.0))
    });
    ui.painter().add(egui::Shape::line(points.collect(), egui::Stroke::new(1.5, ui.visuals().selection.bg_fill)));
}
#[derive(Clone)]
pub struct Elevation {
    brush: Brush,
    mode: Mode,
    apply: Apply,
    /// Blocks a second, or blocks.
    rate: f32,
    amount: f32,
    smoothing: f32,
    falloff: Falloff,
    map: super::heightmap::Choice,
}
impl Default for Elevation {
    fn default() -> Self {
        Self {
            brush: Brush { shape: Shape::Cylinder, radius: t::ELEVATION_RADIUS, height: t::ELEVATION_LIMIT },
            mode: Mode::Raise,
            apply: Apply::Continuous,
            rate: t::ELEVATION_RATE,
            amount: t::ELEVATION_AMOUNT,
            smoothing: t::ELEVATION_SMOOTHING,
            falloff: Falloff::Smooth,
            map: Default::default(),
        }
    }
}
impl Keep for Elevation {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("radius", &mut self.brush.radius);
        k.field("y_limit", &mut self.brush.height);
        k.field("mode", &mut self.mode);
        k.field("apply", &mut self.apply);
        k.field("rate", &mut self.rate);
        k.field("amount", &mut self.amount);
        k.field("smoothing", &mut self.smoothing);
        k.field("falloff", &mut self.falloff);
        k.group("heightmap", &mut self.map);
    }
}
impl BrushTool for Elevation {
    const ID: &'static str = "elevation";
    const ABOUT: crate::api::About = crate::api::About { what: "Raises, lowers or levels the ground in soft hills. The first choice for landscapes.", verb: "Shape", hands: &[("use", "Hold and drag over the ground")] };
    const NAME: &'static str = "Elevation";
    const KEY: Option<egui::Key> = Some(egui::Key::E);
    const HOLDS: bool = true;
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        self.mode.pick(ui, "Mode");
        form::Number::new(&mut self.brush.radius, 1..=t::RADIUS_MAX, "Size").unit("blocks").show(ui);
        match self.apply {
            Apply::Continuous => form::Number::new(&mut self.rate, 0.5..=40.0, "Speed").unit("blocks/s").show(ui),
            Apply::Once => form::Number::new(&mut self.amount, 0.5..=64.0, "Amount").unit("blocks").show(ui),
        };
        self.falloff.combo(ui, "Hill shape");
        if self.falloff == Falloff::Heightmap {
            self.map.options(ui);
        } else {
            curve(ui, |d| self.falloff.at(d));
        }
        let state = form::on(&[(self.apply == Apply::Once, "Once a stroke"), (self.smoothing > 0.0, "Smoothed")], "Standard");
        form::group_with(ui, "More", &state, false, |ui| {
            self.apply.pick(ui, "Apply");
            form::Number::new(&mut self.smoothing, 0.0..=1.0, "Smoothing").percent().hold().show(ui);
            form::Number::new(&mut self.brush.height, 1..=t::RADIUS_MAX, "Reach up and down").show(ui).hint("How far above and below the mouse it looks for ground, in blocks.");
        });
    }
    fn shown(&mut self) -> Option<Brush> {
        None
    }
    fn extra(&self, over: Option<Hit>, out: &mut Overlay) {
        if let Some(h) = over {
            circle(h.pos, self.brush.radius, out);
        }
    }
    fn work(&mut self, at: Hit, _: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        Some(Box::new(Lifting { map: (self.falloff == Falloff::Heightmap).then(|| self.map.get()).flatten(), options: self.clone(), target: at.pos[1] as f32, columns: Columns::default(), begun: false }))
    }
}
struct Lifting {
    options: Elevation,
    map: Option<Arc<super::heightmap::Heightmap>>,
    /// The height the stroke began on, for flattening.
    target: f32,
    columns: Columns,
    /// The first touch has made its step.
    begun: bool,
}
impl Work for Lifting {
    fn name(&self) -> String {
        format!("Elevation: {}", self.options.mode.name())
    }
    fn reach(&self) -> i32 {
        // Upwards everything is in the snapshot.
        self.options.brush.radius + 2
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let o = &self.options;
        let (r, target) = (o.brush.radius, self.target);
        let mut dirty: Vec<(i32, i32)> = Vec::new();
        // Many touches of one step that lie together count as one, for as long as all of them.
        let mut at = 0;
        while at < path.len() {
            let first = path[at];
            let near = path[at..].iter().take_while(|p| (0..3).all(|i| (p.at[i] - first.at[i]).abs() * t::TOUCHES_PER_RADIUS <= r)).count().max(1);
            let seconds: f32 = path[at..at + near].iter().map(|p| p.seconds).sum();
            at += near;
            // A short click makes one step of a block; holding goes on from there.
            let first_step = if std::mem::replace(&mut self.begun, true) { 0.0 } else { 1.0 };
            let map = self.map.as_deref();
            let changed = self.columns.visit(c, first.at, r, o.brush.height, |dx, dz, col| {
                let size = r as f32 + 0.5;
                let shape = match map {
                    Some(m) => m.at(dx as f32 / size, dz as f32 / size),
                    None => o.falloff.at(((dx * dx + dz * dz) as f32).sqrt() / size),
                };
                let before = *col;
                col.weight = col.weight.max(shape);
                // How far a flattening column still has to go.
                let left = target - col.height();
                let way = match o.mode {
                    Mode::Raise => 1.0,
                    Mode::Lower => -1.0,
                    Mode::Flatten => left.signum(),
                    Mode::FlattenUp => f32::from(left > 0.0),
                    Mode::FlattenDown => -f32::from(left < 0.0),
                };
                let flat = !matches!(o.mode, Mode::Raise | Mode::Lower);
                match o.apply {
                    Apply::Continuous => {
                        let far = (o.rate * seconds + first_step) * shape;
                        col.by += way * if flat { far.min(left.abs()) } else { far };
                    }
                    Apply::Once => {
                        let far = o.amount * col.weight;
                        if flat {
                            let all = target - col.base as f32;
                            if all * way > 0.0 {
                                col.by = all.clamp(-far, far);
                            }
                        } else {
                            col.by = way * far;
                        }
                    }
                }
                col.by != before.by || col.weight != before.weight
            });
            if o.smoothing > 0.0 && !changed.is_empty() {
                let part = if o.apply == Apply::Continuous { 1.0 - (1.0 - o.smoothing.min(0.99)).powf(seconds * t::SMOOTHINGS_PER_SECOND) } else { 0.0 };
                if part > 0.0 {
                    self.columns.soften(&changed, part);
                }
            }
            dirty.extend(changed);
        }
        dirty.sort_unstable();
        dirty.dedup();
        self.columns.write(c, &dirty);
    }
    fn end(&mut self, c: &mut Canvas) {
        if self.options.apply == Apply::Once && self.options.smoothing > 0.0 {
            let all: Vec<_> = self.columns.chunks.keys().copied().collect();
            for _ in 0..3 {
                self.columns.soften(&all, self.options.smoothing);
            }
            self.columns.write(c, &all);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{canvas, draw, now, top};
    use super::*;
    use crate::tools::brush::line;
    fn tool(mode: Mode, falloff: Falloff, r: i32) -> Lifting {
        let options = Elevation { mode, falloff, apply: Apply::Once, amount: 6.0, smoothing: 0.0, brush: Brush { radius: r, ..Elevation::default().brush }, ..Default::default() };
        Lifting { options, map: None, target: 40.0, columns: Columns::default(), begun: false }
    }
    #[test]
    fn raised_ground_keeps_its_layers() {
        for (mode, falloff, middle) in [(Mode::Raise, Falloff::Linear, 46), (Mode::Lower, Falloff::Linear, 34), (Mode::Raise, Falloff::Flat, 46)] {
            let mut c = canvas(|_, _| 40);
            draw(&mut tool(mode, falloff, 8), &mut c, &[[0, 40, 0]], 1);
            assert_eq!((top(&c, 0, 0), top(&c, 9, 0)), (middle, 40), "{mode:?}");
            for x in -8..=8 {
                let y = top(&c, x, 0);
                assert_eq!([now(&c, [x, y, 0]), now(&c, [x, y - 1, 0]), now(&c, [x, y - 9, 0])], [2, 1, 1], "{mode:?} {x}");
            }
        }
    }
    #[test]
    fn flattening_ends_at_the_target() {
        let mut c = canvas(|x, _| 40 + x.rem_euclid(5));
        draw(&mut tool(Mode::Flatten, Falloff::Flat, 8), &mut c, &line([0, 40, 0], [20, 42, 0]), 3);
        (-5..=20).for_each(|x| assert_eq!(top(&c, x, 0), 40, "{x}"));
        let mut c = canvas(|x, _| 38 + x.rem_euclid(5));
        draw(&mut tool(Mode::FlattenUp, Falloff::Flat, 8), &mut c, &[[0, 40, 0]], 1);
        (-5..=5i32).for_each(|x| assert_eq!(top(&c, x, 0), 40.max(38 + x.rem_euclid(5)), "{x}"));
    }
    #[test]
    fn a_short_click_is_one_step() {
        for (mode, ground, to) in [(Mode::Raise, 40, 41), (Mode::Lower, 40, 39), (Mode::Flatten, 43, 42), (Mode::FlattenUp, 37, 38), (Mode::FlattenDown, 43, 42), (Mode::Flatten, 40, 40)] {
            for rate in [0.5, 8.0] {
                let mut c = canvas(match ground { 37 => |_, _| 37, 43 => |_, _| 43, _ => |_, _| 40 });
                let mut w = tool(mode, Falloff::Smooth, 10);
                (w.options.apply, w.options.rate, w.options.smoothing) = (Apply::Continuous, rate, Elevation::default().smoothing);
                draw(&mut w, &mut c, &[[0, ground, 0]], 1);
                assert_eq!((top(&c, 0, 0), top(&c, 11, 0)), (to, ground), "{mode:?} at {rate}");
            }
        }
    }
    #[test]
    fn holding_goes_on_and_radius_32_is_quick() {
        let mut c = canvas(|x, z| 40 + (x + z).rem_euclid(3));
        let mut w = tool(Mode::Raise, Falloff::Smooth, 32);
        (w.options.apply, w.options.rate, w.options.smoothing) = (Apply::Continuous, 10.0, 0.5);
        let ms = draw(&mut w, &mut c, &[[0, 41, 0]; 120], 4);
        println!("MS elevation radius 32: worst step {ms:.1}");
        // 120 touches of 16 ms each.
        assert!((57..=62).contains(&top(&c, 0, 0)), "{}", top(&c, 0, 0));
    }
}
