//! Gradient painter: a run of blocks, each with its share, over a whole wall or floor, over the
//! selection, or under a brush. Where the area is known its two ends are shown to be pulled, and
//! nothing is painted before Enter.
use super::materials::Paint;
use super::ramp::{Ramp, Run};
use crate::api::{Cx, Hit, Line, Overlay, Phase, Pointer, Shape};
use crate::editor::form::{self, Hint, Number};
use crate::tools::brush::{Brush, BrushTool, Canvas, Look, Swept, Touch, Work, sections_of};
use crate::tools::build::points::Points;
use crate::tools::build::{Later, question};
use crate::tools::keep::{Keep, Keeper, choices};
use crate::tools::surface::{Found, Surface};
use crate::world::mask::{Join, Selection};
use crate::world::{Bounds, P, block_at};
use egui::Key;
use glam::DVec3;
use std::sync::Arc;

choices! {
    /// What is covered.
    pub enum Area {
        Surface = "Whole surface",
        Brush = "Brush",
        Selection = "Selection",
    }
}
choices! {
    /// Which way the blocks change.
    pub enum Way {
        Middle = "Outwards",
        Height = "Upwards",
        Side = "Sideways",
        Stroke = "Along stroke",
        Plane = "Between points",
        Sphere = "Round a point",
    }
}
choices! {
    pub enum Beyond {
        Clamp = "Go on",
        Stop = "Stop",
        Repeat = "Repeat",
        Mirror = "Back and forth",
    }
}
choices! {
    /// The heights an upward gradient spans.
    pub enum Span {
        Itself = "By itself",
        Own = "Own heights",
    }
}
/// What was clicked, and which way was up and right then.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pin {
    at: P,
    face: P,
    up: P,
    right: P,
}
/// What is worked out for a whole area, on threads.
#[derive(Default)]
struct Whole {
    found: Later<Found>,
    look: Later<Look>,
    /// The ends for `found`, unless they are being chosen.
    ends: Option<[DVec3; 2]>,
    /// There is something to show and to paint.
    on: bool,
}
pub struct GradientPainter {
    brush: Brush,
    ramp: Ramp,
    area: Area,
    way: Way,
    beyond: Beyond,
    span: Span,
    heights: [i32; 2],
    /// Of one run along a stroke.
    long: f32,
    /// Strokes grow together instead of painting over each other.
    merge: bool,
    paint: Paint,
    surface: Surface,
    ends: Points<()>,
    /// The end that follows the mouse.
    carried: Option<usize>,
    /// Where a line from start to end is being pulled from.
    pulled: Option<Hit>,
    over: Option<P>,
    /// The surface that was clicked; it waits for Enter.
    pin: Option<Pin>,
    /// The surface under the mouse.
    aim: Option<Pin>,
    /// Painted from here: nothing is shown before the mouse goes elsewhere.
    quiet: Option<P>,
    /// What the ends were last put for.
    fitted: u64,
    whole: Whole,
    /// A colour for each block, for the line between the points.
    inks: Vec<(u32, [u8; 4])>,
}
impl Default for GradientPainter {
    fn default() -> Self {
        Self {
            brush: Brush::default(),
            ramp: Ramp::default(),
            area: Area::Surface,
            way: Way::Height,
            beyond: Beyond::Clamp,
            span: Span::Itself,
            heights: [64, 80],
            long: 24.0,
            merge: true,
            paint: Paint { surface: true, ..Default::default() },
            surface: Surface::default(),
            ends: Points::default(),
            carried: None,
            pulled: None,
            over: None,
            pin: None,
            aim: None,
            quiet: None,
            fitted: 0,
            whole: Whole::default(),
            inks: vec![],
        }
    }
}
/// What is being worked out stays with the original.
impl Clone for GradientPainter {
    fn clone(&self) -> Self {
        Self {
            brush: self.brush,
            ramp: self.ramp.clone(),
            area: self.area,
            way: self.way,
            beyond: self.beyond,
            span: self.span,
            heights: self.heights,
            long: self.long,
            merge: self.merge,
            paint: self.paint,
            surface: self.surface,
            ..Self::default()
        }
    }
}
impl Keep for GradientPainter {
    fn keep(&mut self, k: &mut Keeper) {
        self.brush.keep(k);
        self.ramp.keep(k);
        k.field("covers", &mut self.area);
        k.field("direction", &mut self.way);
        k.field("beyond_the_ends", &mut self.beyond);
        k.field("heights", &mut self.span);
        k.field("from_to_y", &mut self.heights);
        k.field("stroke_length", &mut self.long);
        k.field("merge_strokes", &mut self.merge);
        self.paint.keep(k);
        self.surface.keep(k);
    }
}
fn middle(p: P) -> DVec3 {
    DVec3::from_array(p.map(|v| f64::from(v) + 0.5))
}
/// The ends of a gradient over all of `b`, on its first and its last blocks.
fn fit(b: Bounds, way: Way, up: P, right: P) -> [DVec3; 2] {
    let mid: [f64; 3] = std::array::from_fn(|i| f64::from(b.min[i] + b.max[i] + 1) / 2.0);
    let size = b.size();
    let along = |d: P| (0..3).find(|i| d[*i] != 0).unwrap_or(1);
    let ends = |d: P| {
        let i = along(d);
        let (low, high) = (f64::from(b.min[i]) + 0.5, f64::from(b.max[i]) + 0.5);
        let (mut from, mut to) = (mid, mid);
        (from[i], to[i]) = if d[i] > 0 { (low, high) } else { (high, low) };
        if low == high {
            to[i] += f64::from(d[i]);
        }
        [from, to].map(DVec3::from_array)
    };
    match way {
        Way::Middle => {
            let longer = if size[along(right)] >= size[along(up)] { right } else { up };
            [DVec3::from_array(mid), ends(longer)[1]]
        }
        Way::Side => ends(right),
        _ => ends(up),
    }
}
impl GradientPainter {
    /// Its ends are chosen with two clicks.
    fn points(&self) -> bool {
        matches!(self.way, Way::Plane | Way::Sphere)
    }
    fn both(&self) -> Option<[DVec3; 2]> {
        match self.ends.all[..] {
            [ref a, ref b] => Some([a.at, b.at]),
            _ => None,
        }
    }
    /// The line being pulled, once it is one.
    fn line(&self) -> Option<[DVec3; 2]> {
        let (from, to) = (middle(self.pulled?.pos), middle(self.over?));
        (from.distance(to) >= 2.0).then_some([from, to])
    }
    fn other_end(from: DVec3, b: Bounds, up: P, right: P) -> DVec3 {
        let seen = crate::editor::camera::view().map_or(f64::MAX, |v| (v.0.distance(from) * 0.4).round().max(6.0));
        let far = |d: P| (0..3).find(|i| d[*i] != 0).map_or(0.0, |i| if d[i] > 0 { f64::from(b.max[i]) + 0.5 - from[i] } else { from[i] - f64::from(b.min[i]) - 0.5 }).min(seen);
        let back = |d: P| d.map(|v| -v);
        let ways = [up, right, back(right), back(up)];
        let best = ways.into_iter().fold(up, |a, d| if far(d) > far(a) + 0.5 { d } else { a });
        from + DVec3::from_array(best.map(f64::from)) * far(best).max(1.0)
    }
    /// An end itself was taken: it goes along with the mouse, over the blocks.
    fn carries(&mut self, e: &Pointer) -> bool {
        if e.phase == Phase::Press && self.ends.all.len() == 2 {
            self.carried = self.ends.under(e);
            if self.carried.is_some() {
                self.ends.select(self.carried);
                return true;
            }
        }
        let Some(i) = self.carried else { return false };
        match (e.phase, e.hit) {
            (Phase::Drag, Some(h)) if self.ends.under(e) != Some(i) => {
                self.ends.all[i].at = middle(h.pos);
                self.ends.follow();
            }
            (Phase::Drag, _) => {}
            _ => self.carried = None,
        }
        true
    }
    /// A press for a line between two points; true while it is about that.
    fn draws(&mut self, e: &Pointer, cx: &mut Cx<'_>) -> bool {
        let Some(from) = self.pulled else { return false };
        match e.phase {
            Phase::Release => {
                if let Some([a, b]) = self.line() {
                    self.ends = Points::default();
                    self.ends.add(a);
                    self.ends.add(b);
                } else if self.ends.all.len() == 2 {
                    crate::editor::say("Drag the points Start and End. Delete takes them away");
                } else {
                    self.ends.add(middle(from.pos));
                    if self.area == Area::Brush {
                        let [_, right] = Self::turned(from.face, cx);
                        self.ends.add(middle(from.pos) + DVec3::from_array(right.map(f64::from)) * f64::from((self.brush.radius * 3).clamp(8, 48)).max((crate::editor::camera::view().map_or(0.0, |v| v.0.distance(middle(from.pos))) * 0.25).round().min(96.0)));
                    }
                    crate::editor::say(if self.area == Area::Brush { "Drag Start and End, then hold and sweep to paint between them" } else { "Drag Start and End to where you want them. Enter paints" });
                }
                self.pulled = None;
            }
            Phase::Cancel | Phase::Hover => self.pulled = None,
            _ => {}
        }
        true
    }
    /// The ways that make sense for the area.
    fn settle_way(&mut self) {
        self.way = match (self.area, self.way) {
            (Area::Brush, Way::Side) => Way::Plane,
            (Area::Surface | Area::Selection, Way::Stroke) => Way::Height,
            (_, w) => w,
        };
    }
    /// Lets go of what was clicked.
    fn clear(&mut self) {
        (self.pin, self.pulled, self.carried, self.fitted) = (None, None, None, 0);
        self.ends = Points::default();
        self.whole.ends = None;
    }
    /// The way up and right on a side of a block as the camera sees it: on floors, up is away.
    fn turned(face: P, cx: &Cx<'_>) -> [P; 2] {
        let yaw = f64::from(cx.camera.yaw).to_radians();
        let ahead: P = match face {
            [0, _, 0] if yaw.sin().abs() > yaw.cos().abs() => [-yaw.sin().signum() as i32, 0, 0],
            [0, _, 0] => [0, 0, yaw.cos().signum() as i32],
            f => f.map(|v| -v),
        };
        [if face[1] == 0 { [0, 1, 0] } else { ahead }, [-ahead[2], 0, ahead[0]]]
    }
    fn pin_at(h: Hit, cx: &Cx<'_>) -> Pin {
        let [up, right] = Self::turned(h.face, cx);
        Pin { at: h.pos, face: h.face, up, right }
    }
    /// Once a frame and more: looks for the area, puts the ends and works the preview out.
    fn update(&mut self, cx: &mut Cx<'_>) {
        self.settle_way();
        self.whole.on = false;
        let marks = (cx.history.runs, cx.history.busy, crate::world::history::world(), cx.dimension);
        // The area, and which one it is.
        let (area, which, up, right) = match self.area {
            Area::Brush => return,
            Area::Selection => {
                let Some(b) = cx.selection.bounds() else { return };
                let [up, right] = Self::turned(if b.min[1] == b.max[1] { [0, 1, 0] } else { [0, 0, 0] }, cx);
                let [_, side] = Self::turned([0, 1, 0], cx);
                let up = if b.min[1] == b.max[1] { up } else { [0, 1, 0] };
                let _ = right;
                (Arc::new(Found { blocks: cx.selection.clone(), bounds: Some(b) }), question(&(b, cx.selection.count())), up, side)
            }
            Area::Surface => {
                let Some(p) = self.pin.or(self.aim).filter(|p| self.pin.is_some() || self.quiet != Some(p.at)) else { return };
                self.quiet = None;
                self.ramp.blocks.find(cx.states);
                let own = self.ramp.blocks.states();
                let same = question(&(p.face, self.surface, &own, marks));
                // Another block of the surface that is known needs no search.
                let known = self.pin.is_none() && self.fitted == same && self.whole.found.now().is_some_and(|f| f.blocks.contains(p.at));
                let which = question(&(p.at, same));
                if !known && !self.whole.found.is(which) {
                    let around = self.surface.around(p.at, p.face);
                    let (blocks, states, surface) = (cx.game.snapshot(Bounds { min: around.min.map(|v| v - 2), max: around.max.map(|v| v + 2) }), cx.states.clone(), self.surface);
                    self.whole.found.ask(which, false, move || surface.find(&*blocks, &states, p.at, p.face, &own));
                    if !self.whole.found.is(which) {
                        return;
                    }
                }
                if self.pin.is_none() {
                    self.fitted = same;
                }
                let Some(f) = self.whole.found.now().filter(|f| f.bounds.is_some()) else { return };
                let n = question(&(f.bounds, f.blocks.count(), same));
                (f, n, p.up, p.right)
            }
        };
        let Some(b) = area.bounds else { return };
        let set = self.pin.is_some() || self.area == Area::Selection;
        if self.points() {
            // One click sets both: from there to where the area goes on the furthest, but in sight.
            if self.pulled.is_none() && let [ref a] = self.ends.all[..] {
                let from = a.at;
                self.ends.add(Self::other_end(from, b, up, right));
            }
            self.whole.ends = self.line().or_else(|| self.both());
        } else if set {
            // Put once; from then on they are the user's.
            let fits = question(&(b, self.way, which, up, right));
            if self.fitted != fits || self.ends.all.len() != 2 {
                self.fitted = fits;
                self.ends = Points::default();
                fit(b, self.way, up, right).into_iter().for_each(|p| self.ends.add(p));
            }
            self.whole.ends = self.both();
        } else {
            self.whole.ends = Some(fit(b, self.way, up, right));
        }
        let Some(ends) = self.whole.ends else { return };
        let Some(mut work) = self.over_all(&area.blocks, b, ends, cx) else { return };
        self.whole.on = true;
        let q = question(&(which, ends, marks, serde_json::to_string(&Keeper::save(&mut self.clone())).ok(), cx.selection.bounds(), cx.selection.count(), cx.mask.as_ref().map(|m| Arc::as_ptr(m).cast::<()>() as usize)));
        if !self.whole.look.is(q) {
            let mut canvas = Self::canvas(&area.blocks, b, cx);
            self.whole.look.ask(q, false, move || {
                work.step(&mut canvas, &[Touch { at: b.min, face: [0, 1, 0], seconds: 0.0 }]);
                canvas.look()
            });
        }
    }
    fn canvas(area: &Selection, b: Bounds, cx: &Cx<'_>) -> Canvas {
        let mut c = Canvas::over(cx, Bounds { min: b.min.map(|v| v - 2), max: b.max.map(|v| v + 2) });
        let mut all = area.clone();
        if let Some(own) = &c.selection {
            all.join((**own).clone(), Join::Intersect);
        }
        c.selection = Some(Arc::new(all));
        c
    }
    /// The work for a whole area.
    fn over_all(&mut self, _: &Selection, b: Bounds, ends: [DVec3; 2], cx: &Cx<'_>) -> Option<Painting> {
        self.ramp.blocks.find(cx.states);
        let run = self.ramp.run();
        let round = matches!(self.way, Way::Sphere | Way::Middle);
        let paint = Paint { surface: self.paint.surface && self.area == Area::Selection, ..self.paint };
        (!run.parts.is_empty()).then(|| Painting { swept: Swept::new(self.brush), paint, run, beyond: self.beyond, place: Place::Points { round, ends: ends.map(|p| p.as_vec3().to_array()) }, whole: Some(b) })
    }
    /// Enter: what is shown is painted.
    fn paint_all(&mut self, cx: &mut Cx<'_>) -> bool {
        if cx.history.busy {
            crate::editor::say("Still building the last one, a moment");
            return true;
        }
        self.update(cx);
        let area = match self.area {
            Area::Brush => return false,
            Area::Selection => cx.selection.clone(),
            Area::Surface => match self.whole.found.now().filter(|_| self.pin.is_some() && self.whole.on) {
                Some(f) => f.blocks.clone(),
                None => return false,
            },
        };
        let (Some(b), Some(ends), true) = (area.bounds(), self.whole.ends.filter(|_| !self.points() || self.ends.all.len() == 2), self.whole.on) else { return false };
        let Some(mut work) = self.over_all(&area, b, ends, cx) else { return false };
        let mut canvas = Self::canvas(&area, b, cx);
        cx.history.attempt(canvas.blocks.clone(), cx.dimension, move |_| {
            work.step(&mut canvas, &[Touch { at: b.min, face: [0, 1, 0], seconds: 0.0 }]);
            Ok(canvas.edit(&work.name()))
        });
        self.quiet = self.over;
        if self.area == Area::Surface {
            self.clear();
        }
        self.whole.on = false;
        true
    }
    /// The heights an upward one goes over from `y`.
    fn rises(&self, y: i32, selection: Option<Bounds>) -> [f32; 2] {
        let [a, b] = match (self.span, selection) {
            (Span::Own, _) => self.heights,
            (Span::Itself, Some(b)) => [b.min[1], b.max[1]],
            (Span::Itself, None) => [y - self.brush.tall(), y + self.brush.tall()],
        };
        if b < a { [a as f32 + 1.0, b as f32] } else { [a as f32, b as f32 + 1.0] }
    }
    fn place(&self, y: i32, selection: Option<Bounds>) -> Option<Place> {
        Some(match self.way {
            Way::Middle => Place::Middle(self.merge),
            Way::Height => Place::Height(self.rises(y, selection)),
            Way::Stroke => Place::Stroke { long: self.long.max(1.0), path: vec![], gone: 0.0 },
            Way::Plane | Way::Sphere | Way::Side => {
                let [a, b] = self.both()?;
                Place::Points { round: self.way == Way::Sphere, ends: [a, b].map(|p| p.as_vec3().to_array()) }
            }
        })
    }
    fn painting(&self, y: i32, selection: Option<Bounds>, whole: Option<Bounds>) -> Option<Painting> {
        let run = self.ramp.run();
        if run.parts.is_empty() {
            return None;
        }
        Some(Painting { swept: Swept::new(self.brush), paint: self.paint, run, beyond: self.beyond, place: self.place(y, selection)?, whole })
    }
    /// What the two sides of the bar are.
    fn sides(&self) -> (&'static str, &'static str) {
        let floor = self.area != Area::Brush && self.pin.or(self.aim).is_some_and(|p| p.face[1] != 0) && self.area == Area::Surface;
        match self.way {
            Way::Middle => ("Middle", "Edge"),
            Way::Height if floor => ("Near", "Far"),
            Way::Height => ("Bottom", "Top"),
            Way::Side => ("Left", "Right"),
            Way::Stroke | Way::Plane => ("Start", "End"),
            Way::Sphere => ("Centre", "Outside"),
        }
    }
    /// What belongs to the way chosen.
    fn direction(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let before = self.way;
        if self.area == Area::Brush {
            form::pictures(ui, "Direction", &mut self.way, &[
                (Way::Plane, "ramp_points", "Two points", "From one point to another. Click the start, then hold at the end and sweep over all that should be painted."),
                (Way::Height, "ramp_height", "Upwards", "From low to high: for walls, towers and cliffs."),
                (Way::Stroke, "ramp_stroke", "Along stroke", "Changes along the way you paint, for paths and rivers."),
                (Way::Middle, "ramp_middle", "Outwards", "From the middle of the brush to its edge."),
                (Way::Sphere, "ramp_round", "Round a point", "In rings round one point. Click the middle, then how far they reach."),
            ]);
        } else {
            form::pictures(ui, "Direction", &mut self.way, &[
                (Way::Height, "ramp_height", "Up", "From the bottom of a wall to its top. On a floor it runs away from you."),
                (Way::Side, "ramp_side", "Sideways", "From left to right, as you look at it."),
                (Way::Middle, "ramp_middle", "Outwards", "From the middle to the edges."),
                (Way::Plane, "ramp_points", "Two points", "Click where it starts, then where it ends. It can run at any slant."),
                (Way::Sphere, "ramp_round", "Round a point", "In rings round one point. Click the middle, then how far they reach."),
            ]);
        }
        if self.way != before {
            let pin = self.pin;
            self.clear();
            // Ways that fit by themselves stay on the surface.
            self.pin = pin.filter(|_| !self.points());
        }
        match self.way {
            Way::Middle if self.area == Area::Brush => _ = form::check(ui, &mut self.merge, "Strokes join").hint("Where strokes meet, the block nearer to the middle of one stays."),
            Way::Height if self.area == Area::Brush => {
                self.span.pick(ui, "Heights");
                if self.span == Span::Own {
                    Number::new(&mut self.heights[0], -64..=320, "First block at Y").show(ui).hint("The height at which the gradient starts.");
                    Number::new(&mut self.heights[1], -64..=320, "Last block at Y").show(ui).hint("The height at which the gradient ends.");
                } else {
                    form::note(ui, match cx.selection.bounds() {
                        Some(b) => format!("As high as the selection: Y {} to {}.", b.min[1], b.max[1]),
                        None => "As high as the brush where you start. With a selection it takes the selection's height.".into(),
                    });
                }
            }
            Way::Stroke => _ = Number::new(&mut self.long, 2.0..=128.0, "Length").unit("blocks").decimals(0).least(1.0).show(ui).hint("How many blocks of the way it takes from the first block to the last."),
            _ => {}
        }
    }
    /// What to do next, and the button that paints.
    fn next(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let brush = self.area == Area::Brush;
        if brush && !self.points() {
            return;
        }
        let button = crate::editor::keys::using().1;
        let words = match (self.area, self.ends.all.len()) {
            (Area::Selection, _) if cx.selection.is_empty() => "Select the blocks first, with Box select for example.".to_owned(),
            (Area::Surface, 0) if !self.points() => "Point at a wall or floor: it shows on all of it. Click to take it.".into(),
            (_, 0) => "Click once: a Start and an End appear. Drag them to where you want them.".into(),
            (Area::Brush, _) => format!("Drag Start and End. Hold the {button} and sweep to paint between them. Enter when you are done."),
            _ => "Drag Start and End, by the points or their arrows. Enter paints.".into(),
        };
        form::note(ui, words);
        let (mut paint, mut drop) = (false, false);
        if !brush {
            let ready = self.whole.on && self.both().is_some() && !cx.history.busy;
            ui.horizontal(|ui| {
                paint = form::primary(ui, ready, "Paint it", "confirm").clicked();
                if self.pin.is_some() {
                    drop = form::quiet(ui, "Cancel").hint("Lets go of this surface. Nothing is painted.").clicked();
                }
            });
        } else if !self.ends.all.is_empty() {
            drop = form::quiet(ui, "Remove points").hint("Takes the points away. The next click sets the start anew.").clicked();
        }
        if paint {
            self.paint_all(cx);
        }
        if drop {
            self.clear();
        }
    }
    /// The ends as numbers.
    fn numbers(&mut self, ui: &mut egui::Ui) {
        let names = if matches!(self.way, Way::Sphere | Way::Middle) { ["Centre", "Outside"] } else { ["Start", "End"] };
        let Some([a, b]) = self.both() else { return };
        form::group_with(ui, "Ends", &format!("{} blocks", a.distance(b).round()), false, |ui| {
            let mut far = a.distance(b) as f32;
            if Number::new(&mut far, 1.0..=256.0, "Length").unit("blocks").decimals(0).least(1.0).show(ui).hint("How many blocks it takes from the first block to the last. Shorter with Repeat makes stripes.").changed()
                && let Some(way) = (b - a).try_normalize()
            {
                self.ends.all[1].at = a + way * f64::from(far.max(1.0));
                self.ends.follow();
            }
            for (i, name) in names.into_iter().enumerate() {
                let p = &mut self.ends.all[i];
                let mut at = p.at.floor().to_array().map(|v| v as i32);
                if form::numbers(ui, name, &mut at, i32::MIN..=i32::MAX, 0.1) {
                    p.at = DVec3::from_array(at.map(|v| f64::from(v) + 0.5));
                    self.ends.follow();
                }
            }
        });
    }
    /// Clicks for a whole area.
    fn click_area(&mut self, e: &Pointer, cx: &mut Cx<'_>) {
        if self.area == Area::Selection && cx.selection.is_empty() {
            if e.phase == Phase::Press {
                crate::editor::say("Select blocks first, or choose Whole surface");
            }
            return;
        }
        if e.phase == Phase::Hover {
            self.aim = e.hit.map(|h| Self::pin_at(h, cx));
        }
        if self.draws(e, cx) || self.carries(e) {
            return;
        }
        // The arrows and points that are there come first.
        if self.ends.all.len() == 2 && self.ends.take(e) {
            return;
        }
        let (Phase::Press, Some(h)) = (e.phase, e.hit) else { return };
        let same = self.pin.is_some_and(|p| p.face == h.face) && self.whole.found.now().is_some_and(|f| f.blocks.contains(h.pos));
        if self.points() {
            if self.area == Area::Surface && !same {
                self.clear();
                self.pin = Some(Self::pin_at(h, cx));
            }
            self.pulled = Some(h);
        } else if self.area == Area::Surface {
            // A click on the same surface changes nothing: its ends may have been pulled.
            if !same {
                self.clear();
                self.pin = Some(Self::pin_at(h, cx));
            }
        }
    }
    /// Clicks for the points of the brush; false lets the brush have it.
    fn click_brush(&mut self, e: &Pointer, cx: &mut Cx<'_>) -> bool {
        if self.draws(e, cx) || self.carries(e) || self.ends.all.len() == 2 && self.ends.take(e) {
            return true;
        }
        if self.ends.all.len() < 2 {
            self.pulled = e.hit.filter(|_| e.phase == Phase::Press);
            return true;
        }
        if e.phase == Phase::Press {
            self.ends.select(None);
        }
        false
    }
}
impl BrushTool for GradientPainter {
    const ID: &'static str = "gradient_painter";
    const ABOUT: crate::api::About = crate::api::About { what: "Covers a wall, a floor or what you brush over with blocks that run into each other, in flat layers or mixed.", verb: "Paint", hands: &[("use", "Click a wall or floor, or hold and drag with the brush")] };
    const NAME: &'static str = "Gradient painter";
    const TRIES: bool = true;
    const LISTS: bool = true;
    fn brush(&mut self) -> &mut Brush {
        &mut self.brush
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let before = self.area;
        form::pictures(ui, "Covers", &mut self.area, &[
            (Area::Surface, "cover_whole", "Whole surface", "One click takes all of the wall, floor or ceiling you point at."),
            (Area::Brush, "cover_brush", "Brush", "Paints where you hold and drag."),
            (Area::Selection, "cover_box", "Selection", "Covers all blocks you have selected."),
        ]);
        if self.area != before {
            self.clear();
        }
        self.settle_way();
        match self.area {
            Area::Brush => self.brush.main(ui),
            Area::Surface => crate::tools::surface::within(ui, cx),
            Area::Selection => {}
        }
        self.direction(ui, cx);
        self.next(ui, cx);
        ui.add_space(6.0);
        let sides = self.sides();
        self.ramp.blocks(ui, cx, sides);
        self.numbers(ui);
        if self.area != Area::Brush || self.way != Way::Middle {
            self.beyond.combo(ui, "Beyond the ends");
        }
        self.ramp.meeting(ui);
        match self.area {
            Area::Surface => self.surface.options(ui),
            Area::Brush => _ = self.brush.shape.show(ui),
            Area::Selection => {}
        }
        self.paint.options_of(ui, self.area != Area::Surface);
        if form::learn::learns() {
            return;
        }
        let run = self.ramp.run();
        if self.inks.iter().map(|i| i.0).ne(run.parts.iter().map(|p| p.state)) {
            let states: Vec<u32> = run.parts.iter().map(|p| p.state).collect();
            let faces = crate::editor::thumbnail::tiles(cx, &states);
            self.inks = states.into_iter().zip(faces).map(|(s, f)| {
                let mean = |c: usize| (f.iter().map(|p| u32::from(p[c])).sum::<u32>() / f.len() as u32) as u8;
                (s, [mean(0), mean(1), mean(2), 255])
            }).collect();
        }
        self.update(cx);
    }
    #[cfg(test)]
    fn ends(&self) -> Vec<DVec3> {
        self.ends.all.iter().map(|p| p.at).collect()
    }
    fn marks(&self) -> bool {
        self.area == Area::Surface || self.points() && self.ends.all.len() < 2
    }
    fn takes(&mut self, e: &Pointer, cx: &mut Cx<'_>) -> bool {
        self.over = e.hit.map(|h| h.pos);
        if self.area != Area::Brush {
            self.click_area(e, cx);
            self.update(cx);
            return true;
        }
        self.points() && self.click_brush(e, cx)
    }
    fn pressed(&mut self, key: Key, m: egui::Modifiers, cx: &mut Cx<'_>) -> bool {
        // Enter paints what is shown; with nothing to paint it puts the points away.
        if key == Key::Enter {
            let left = self.pin.is_some() || self.points() && !self.ends.all.is_empty();
            return self.paint_all(cx) || left && { self.clear(); true };
        }
        let remove = matches!(key, Key::Delete | Key::Backspace);
        if remove && self.area == Area::Surface && self.pin.is_some() {
            self.clear();
            return true;
        }
        if remove && self.points() && !self.ends.all.is_empty() {
            self.clear();
            return true;
        }
        // Undo belongs to what was painted.
        !remove && self.ends.all.len() == 2 && self.ends.selected.is_some() && !m.command && key != Key::E && self.ends.pressed(key, m, cx)
    }
    fn work(&mut self, at: Hit, cx: &mut Cx<'_>) -> Option<Box<dyn Work>> {
        self.ramp.blocks.find(cx.states);
        if self.ramp.run().parts.is_empty() {
            crate::editor::say("Add a block to the gradient first");
        }
        self.painting(at.pos[1], cx.selection.bounds(), None).map(|w| Box::new(w) as Box<dyn Work>)
    }
    fn extra(&self, _: Option<Hit>, out: &mut Overlay) {
        let brush = self.area == Area::Brush;
        if brush && !self.points() {
            return;
        }
        if self.whole.on && let Some(l) = self.whole.look.now() {
            Look::clone(&l).draw(out);
        }
        let ends = if brush {
            self.line().or_else(|| self.both())
        } else {
            self.whole.ends.filter(|_| !self.ends.all.is_empty() || self.pulled.is_some())
        };
        if let Some([a, b]) = ends {
            // The line shows the blocks in their colours.
            let run = Run { blend: super::materials::Blend::Nearest, wave: 0.0, ..self.ramp.run() };
            for p in &run.parts {
                let ink = self.inks.iter().find(|i| i.0 == p.state).map_or([84, 146, 236, 255], |i| i.1);
                let (from, to) = p.span();
                let at = |v: f32| a.lerp(b, f64::from(v)).to_array();
                out.lines.push(Line { from: at(from), to: at(to), rgba: ink, width: -7.0 });
            }
        }
        // Their names stand beside them.
        if let Some([a, b]) = ends {
            let round = matches!(self.way, Way::Sphere | Way::Middle);
            // As far above on the screen from near and from far.
            let eye = crate::editor::camera::view().map(|v| v.0);
            let above = |p: DVec3| DVec3::Y * eye.map_or(1.0, |e| e.distance(p) * 0.04);
            for p in [a, b] {
                // Large enough to look like something to take hold of.
                out.shapes.push(Shape::Knob { at: p, half: 8.0, round: true, rim: true, rgba: [61, 127, 217, 255] });
                out.shapes.push(Shape::Knob { at: p, half: 4.0, round: true, rim: false, rgba: [255; 4] });
            }
            for (p, name) in [(a, if round { "Centre" } else { "Start" }), (b, if round { "Outside" } else { "End" })] {
                crate::editor::measure::note((p + above(p)).to_array(), name.into());
            }
        }
        self.ends.draw(out);
    }
}
/// Where a block lies along the gradient.
enum Place {
    /// From the middle of the brush; joined with the rest of the stroke or not.
    Middle(bool),
    Height([f32; 2]),
    Stroke { long: f32, path: Vec<(P, f32)>, gone: f32 },
    Points { round: bool, ends: [[f32; 3]; 2] },
}
struct Painting {
    swept: Swept,
    paint: Paint,
    run: Run,
    beyond: Beyond,
    place: Place,
    /// Not where the brush goes, but all of this.
    whole: Option<Bounds>,
}
impl Beyond {
    fn within(self, v: f32) -> Option<f32> {
        match self {
            Beyond::Clamp => Some(v.clamp(0.0, 1.0)),
            Beyond::Stop => (0.0..=1.0).contains(&v).then_some(v),
            Beyond::Repeat => Some(v.rem_euclid(1.0)),
            Beyond::Mirror => {
                let v = v.rem_euclid(2.0);
                Some(if v > 1.0 { 2.0 - v } else { v })
            }
        }
    }
}
impl Place {
    fn at(&self, p: P) -> f32 {
        let c = p.map(|v| v as f32 + 0.5);
        match self {
            Place::Middle(_) => 0.0,
            Place::Height([a, b]) => (c[1] - a) / (b - a),
            Place::Stroke { long, path, .. } => {
                let far = |q: P| (0..3).map(|i| (q[i] - p[i]) as f32).map(|v| v * v).sum::<f32>();
                path.iter().min_by(|a, b| far(a.0).total_cmp(&far(b.0))).map_or(0.0, |(_, d)| d / long)
            }
            Place::Points { round, ends: [a, b] } => {
                let way: [f32; 3] = std::array::from_fn(|i| b[i] - a[i]);
                let d: [f32; 3] = std::array::from_fn(|i| c[i] - a[i]);
                let long = way.iter().map(|v| v * v).sum::<f32>().max(1.0);
                if *round { (d.iter().map(|v| v * v).sum::<f32>() / long).sqrt() } else { (0..3).map(|i| d[i] * way[i]).sum::<f32>() / long }
            }
        }
    }
}
impl Work for Painting {
    fn name(&self) -> String {
        "Gradient painter".into()
    }
    fn reach(&self) -> i32 {
        self.swept.brush.radius.max(self.swept.brush.tall()) + 2
    }
    fn step(&mut self, c: &mut Canvas, path: &[Touch]) {
        let (paint, beyond) = (self.paint, self.beyond);
        if let Some(b) = self.whole {
            let (place, run) = (&self.place, &self.run);
            let middle: [f32; 3] = std::array::from_fn(|i| (b.min[i] + b.max[i]) as f32 / 2.0);
            let half = b.size().map(|n| n as f32 / 2.0);
            let sections: Vec<_> = sections_of(&b).collect();
            c.each(&sections, |s| *s, true, |h, s, _| {
                for p in (0..4096).map(|i| block_at(s, i)).filter(|p| b.contains(*p)) {
                    let v = match place {
                        Place::Middle(_) => (0..3).map(|i| ((p[i] as f32 - middle[i]) / half[i]).powi(2)).sum::<f32>().sqrt(),
                        other => other.at(p),
                    };
                    if let Some(v) = beyond.within(v) {
                        paint.apply(h, p, |_| run.at(v, p));
                    }
                }
            });
            return;
        }
        if let Place::Stroke { path: all, gone, .. } = &mut self.place {
            for t in path {
                if let Some((last, _)) = all.last() {
                    *gone += (0..3).map(|i| ((t.at[i] - last[i]) as f32).powi(2)).sum::<f32>().sqrt();
                }
                all.push((t.at, *gone));
            }
            // Far behind there is nothing new to paint.
            let keep = self.swept.brush.radius as usize * 4 + path.len() + 32;
            all.drain(..all.len().saturating_sub(keep));
        }
        let run = &self.run;
        match &self.place {
            Place::Middle(true) => {
                let moved = self.swept.add(path);
                let far = &self.swept.far;
                c.each(&moved, |m| m.at, false, |h, s, _| {
                    for (i, v) in far[&s].iter().enumerate().filter(|v| *v.1 < 1.0) {
                        let p = block_at(s, i);
                        paint.apply(h, p, |_| run.at(*v, p));
                    }
                });
            }
            Place::Middle(false) => {
                let mut now = Swept::new(self.swept.brush);
                let moved = now.add(path);
                c.each(&moved, |m| m.at, true, |h, s, m| {
                    for i in m.new.iter() {
                        let p = block_at(s, i);
                        paint.apply(h, p, |_| run.at(now.far[&s][i], p));
                    }
                });
            }
            place => {
                let moved = self.swept.add(path);
                c.each(&moved, |m| m.at, true, |h, s, m| {
                    for i in m.new.iter() {
                        let p = block_at(s, i);
                        if let Some(v) = beyond.within(place.at(p)) {
                            paint.apply(h, p, |_| run.at(v, p));
                        }
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{canvas, draw, now};
    use super::super::materials::Blend;
    use super::*;
    use crate::tools::brush::line;
    use crate::tools::keep::{BlockList, Chosen};
    fn tool(way: Way, radius: i32) -> GradientPainter {
        let states = crate::world::states::sample();
        let mut t = GradientPainter { way, brush: Brush { radius, ..Default::default() }, ..Default::default() };
        t.ramp.blocks = BlockList(vec![(Chosen::new(1, &states), 1.0), (Chosen::new(3, &states), 1.0)]);
        t.ramp.blend = Blend::Nearest;
        t
    }
    #[test]
    fn it_works_without_any_points() {
        let mut c = canvas(|_, _| 40);
        draw(&mut tool(Way::Middle, 9).painting(40, None, None).unwrap(), &mut c, &line([0, 40, 0], [20, 40, 0]), 4);
        assert_eq!([now(&c, [10, 40, 0]), now(&c, [10, 40, 4]), now(&c, [10, 40, 6]), now(&c, [10, 40, 10])], [1, 1, 3, 2]);
        // Along the way, over and over.
        let mut t = tool(Way::Stroke, 2);
        (t.long, t.beyond) = (8.0, Beyond::Repeat);
        let mut c = canvas(|_, _| 40);
        draw(&mut t.painting(40, None, None).unwrap(), &mut c, &line([0, 40, 0], [20, 40, 0]), 3);
        assert_eq!([1, 6, 9, 14].map(|x| now(&c, [x, 40, 0])), [1, 3, 1, 3]);
    }
    #[test]
    fn upwards_spans_the_selection_and_a_whole_one_is_filled_at_once() {
        let b = Bounds { min: [0, 31, 0], max: [15, 40, 15] };
        let mut t = tool(Way::Height, 3);
        t.paint.surface = false;
        assert_eq!((t.rises(50, Some(b)), t.rises(50, None)), ([31.0, 41.0], [47.0, 54.0]));
        let mut c = canvas(|_, _| 40);
        draw(&mut t.painting(40, Some(b), Some(b)).unwrap(), &mut c, &[[0, 31, 0]], 1);
        assert_eq!([30, 31, 35, 36, 40].map(|y| now(&c, [5, y, 5])), [1, 1, 1, 3, 3]);
    }
    #[test]
    fn between_two_points_it_runs_from_end_to_end() {
        let mut t = tool(Way::Plane, 40);
        t.ends.add(DVec3::new(0.5, 40.5, 0.5));
        t.ends.add(DVec3::new(20.5, 40.5, 0.5));
        t.beyond = Beyond::Stop;
        let mut c = canvas(|_, _| 40);
        draw(&mut t.painting(40, None, None).unwrap(), &mut c, &[[0, 40, 0]], 1);
        assert_eq!([-1, 0, 9, 11, 20, 21].map(|x| now(&c, [x, 40, 0])), [2, 1, 1, 3, 3, 2]);
        t.way = Way::Sphere;
        t.beyond = Beyond::Clamp;
        let mut c = canvas(|_, _| 40);
        draw(&mut t.painting(40, None, None).unwrap(), &mut c, &[[0, 40, 0]], 1);
        assert_eq!([now(&c, [0, 40, 9]), now(&c, [0, 40, 30])], [1, 3]);
    }
}
