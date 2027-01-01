//! Freehand selection: a brush over the blocks.
use crate::editor::form;
use super::{join, joins};
use crate::api::{Cx, Overlay, Phase, Pointer, Region, Tool};
use crate::tools::brush::{Brush, Shape, Swept, Touch, line};
use crate::tuning::terrain::{PREVIEWED, STROKE_SECTIONS};
use crate::world::P;
use crate::world::blocks::Reader;
use crate::world::mask::{Join, Mask, Selection};
use crate::world::states::is;
use serde_json::{Value, json};

pub struct Freehand {
    join: Join,
    shape: Shape,
    radius: i32,
    air: bool,
    /// The stroke, where it was last, and its faces.
    stroke: Option<(Swept, Selection, P)>,
    shown: Option<Region>,
    /// The brush under the mouse: what it was made for.
    brush: Option<(Shape, i32, Region)>,
    over: Option<P>,
}
impl Default for Freehand {
    fn default() -> Self {
        Self { join: Join::Add, shape: Shape::Sphere, radius: 3, air: false, stroke: None, shown: None, brush: None, over: None }
    }
}
impl Freehand {
    fn brush(&self) -> Brush {
        Brush { shape: self.shape, radius: self.radius, height: self.radius }
    }
    /// The stroke goes on to `p`.
    fn draw_to(&mut self, p: P) {
        let Some((swept, all, last)) = self.stroke.as_mut().filter(|s| s.0.far.len() <= STROKE_SECTIONS) else { return };
        let path: Vec<Touch> = line(*last, p).into_iter().map(|at| Touch { at, face: [0, 1, 0], seconds: 0.0 }).collect();
        let mut new = Selection::default();
        swept.add(&path).into_iter().for_each(|m| new.put(m.at, m.new));
        all.join(new, Join::Add);
        *last = p;
        self.shown = Some(Region::of(all, Region::BRUSH));
    }
}
impl Tool for Freehand {
    fn id(&self) -> &'static str {
        "freehand_select"
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Paints a selection with a round brush. Use it for shapes a box cannot follow.", verb: "Select", hands: &[("use", "Hold and drag to select")] }
    }
    fn name(&self) -> &'static str {
        "Freehand select"
    }
    fn key(&self) -> Option<egui::Key> {
        Some(egui::Key::N)
    }
    fn settings(&self) -> Value {
        json!({ "join": self.join as u8, "shape": self.shape as u8, "radius": self.radius, "air": self.air })
    }
    fn set_settings(&mut self, v: &Value) {
        self.join = [Join::Replace, Join::Add, Join::Subtract, Join::Intersect][v["join"].as_u64().unwrap_or(1).min(3) as usize];
        self.shape = [Shape::Sphere, Shape::Cube, Shape::Octahedron][v["shape"].as_u64().unwrap_or(0).min(2) as usize];
        self.radius = v["radius"].as_i64().unwrap_or(3).clamp(0, i64::from(i32::MAX)) as i32;
        self.air = v["air"].as_bool().unwrap_or(false);
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        joins(ui, &mut self.join);
        form::pick(ui, "Shape", &mut self.shape, &[(Shape::Sphere, "Sphere"), (Shape::Cube, "Cube"), (Shape::Octahedron, "Octahedron")]);
        form::Number::new(&mut self.radius, 0..=32, "Size").unit("blocks").show(ui);
        form::check(ui, &mut self.air, "Include air");
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        self.over = e.hit.map(|h| h.pos);
        match (e.phase, self.over) {
            (Phase::Press, Some(p)) => {
                if let Some(why) = self.brush().too_large() {
                    return crate::editor::say(why);
                }
                self.stroke = Some((Swept::new(self.brush()), Selection::default(), p));
                self.draw_to(p);
            }
            (Phase::Drag, Some(p)) => {
                if self.stroke.as_ref().is_some_and(|s| s.2 != p) {
                    self.draw_to(p);
                }
            }
            (Phase::Release, _) => {
                self.shown = None;
                let Some((_, mut s, _)) = self.stroke.take() else { return };
                if !self.air && let Some(b) = s.bounds() {
                    let blocks = cx.game.snapshot(b);
                    let mut read = Reader::new(&*blocks);
                    let all: Vec<_> = s.sections().map(|(at, m)| (at, (**m).clone())).collect();
                    for (at, m) in all {
                        let mut kept = Mask::EMPTY;
                        m.iter().filter(|&i| !cx.states.is(read.get(crate::world::block_at(at, i)), is::AIR)).for_each(|i| kept.set(i, true));
                        s.put(at, kept);
                    }
                }
                join(cx, s, self.join);
            }
            (Phase::Cancel, _) => (self.stroke, self.shown) = (None, None),
            _ => {}
        }
        if self.over.is_some() && !self.brush.as_ref().is_some_and(|b| (b.0, b.1) == (self.shape, self.radius)) {
            // A very large one is only its box.
            let s = if f64::from(self.radius).powi(3) > PREVIEWED { Selection::default() } else { self.brush().blocks([0; 3]) };
            self.brush = Some((self.shape, self.radius, Region::of(&s, Region::BRUSH)));
        }
    }
    fn draw(&self, out: &mut Overlay) {
        match (&self.shown, &self.brush, self.over) {
            (Some(r), ..) => out.regions.push(r.clone()),
            (None, Some(b), Some(at)) if b.2.quads.is_empty() => {
                let b = self.brush().bounds(at);
                out.cuboid(b.min.map(f64::from), b.max.map(|v| f64::from(v) + 1.0), [255; 4], 2.0);
            }
            (None, Some(b), Some(at)) => out.regions.push(Region { at, ..b.2.clone() }),
            _ => {}
        }
    }
}
