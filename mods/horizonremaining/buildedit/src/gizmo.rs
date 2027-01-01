//! Handles in the world: arrows along the axes, squares for two axes, a middle for all, rings to
//! turn and knobs behind the arrows' tips to scale. Moves go by whole blocks, or by [`Gizmo::grid`].
//!
//! All of it is as large on the screen however far, and is hit by how near the mouse is on the
//! screen: a hand needs about 15 points to each side.
use crate::api::{Line, Overlay, Phase, Pointer, Shape};
use crate::editor::camera;
use glam::{DQuat, DVec3};
use std::cell::Cell;

pub mod shapes;

thread_local!(static FOUND: Cell<bool> = const { Cell::new(false) });
/// Something the left button takes hold of is under the mouse, whatever the button does elsewhere.
pub fn find() {
    FOUND.set(true);
}
/// Whether anything was found since the last call.
pub fn found() -> bool {
    FOUND.take()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Arrow(usize),
    /// The two axes other than this one.
    Plane(usize),
    Middle,
    Ring(usize),
    Knob(usize),
}
/// What a ring or a knob did since the last look.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Change {
    /// Degrees round an axis (of the gizmo), positive by the right-hand rule.
    Turn(usize, f64),
    /// Blocks added to the size along an axis since the button went down.
    Scale(usize, f64),
}

#[derive(Clone, Default)]
pub struct Gizmo {
    pub at: [f64; 3],
    pub turns: bool,
    pub scales: bool,
    /// Only its middle, until it is taken.
    pub folded: bool,
    /// Axes whose arrows point the other way.
    pub back: [bool; 3],
    /// Rings go in steps of so many degrees; Alt goes without. (Shift takes the player down.)
    pub step: f64,
    /// How its axes stand; as the world's at first.
    pub turned: DQuat,
    /// The same at the start of a drag.
    from: DQuat,
    /// Moves and sizes go in steps of so many blocks; 0 lets them go freely.
    pub grid: f64,
    held: Option<(Part, DVec3)>,
    over: Option<Part>,
    /// Of the drag so far, what `change` has given out already.
    given: f64,
    change: Option<Change>,
}
/// In arrow lengths: the squares' sides, the rings and the knobs.
const PLANE: (f64, f64) = (0.3, 0.52);
const RING: f64 = 1.08;
const KNOB: f64 = 1.28;
/// Where an arrow's head begins, for the mouse.
const NECK: f64 = 0.78;
/// Points on a screen 900 high: the arrows' length, and how near the mouse has to come.
const LENGTH: f64 = 140.0;
const SHAFT: f64 = 15.0;
const HEAD: f64 = 22.0;
const NODE: f64 = 20.0;
const HOOP: f64 = 11.0;
const EDGE: f64 = 5.0;
const RGB: [[u8; 3]; 3] = [[240, 60, 76], [126, 208, 40], [48, 132, 255]];
/// How it looks, in points: the lines, a head's length and half its width, half of the middle, of a
/// lone handle and of the knobs, and how much smaller a square is than what the mouse finds.
const THIN: f64 = 2.0;
const POINT: (f64, f64) = (17.0, 5.5);
const CORE: f64 = 5.0;
const NUB: f64 = 4.5;
const KNOT: f64 = 5.0;
const INSET: f64 = 4.0;
/// What is left of the other parts while one is held.
const ASIDE: f64 = 0.22;

/// How the camera sees a gizmo: from where, and what a point on the screen is in blocks there.
struct Sight {
    eye: DVec3,
    /// From the eye to the middle, of length 1.
    way: DVec3,
    point: f64,
}
impl Gizmo {
    pub fn full(at: [f64; 3], turns: bool, scales: bool) -> Self {
        Self { at, turns, scales, step: 15.0, grid: 1.0, ..Default::default() }
    }
    pub fn held(&self) -> bool {
        self.held.is_some()
    }
    pub fn let_go(&mut self) {
        (self.held, self.over, self.given, self.change) = (None, None, 0.0, None);
    }
    /// The mouse is on one of its parts.
    pub fn over(&self) -> bool {
        self.over.is_some()
    }
    /// The mouse is on something nearer.
    pub fn leave(&mut self) {
        self.over = None;
    }
    /// What a ring or knob did since the last call.
    pub fn change(&mut self) -> Option<Change> {
        self.change.take()
    }
    fn snap(&self, v: f64) -> f64 {
        if self.grid > 0.0 { (v / self.grid).round() * self.grid } else { v }
    }
    fn stands(&self) -> DQuat {
        if self.held.is_some() { self.from } else { self.turned }
    }
    fn axis(&self, axis: usize) -> DVec3 {
        self.stands() * self.way(axis)
    }
    fn way(&self, axis: usize) -> DVec3 {
        if self.back[axis] { -DVec3::AXES[axis] } else { DVec3::AXES[axis] }
    }
    /// In its own axes.
    fn own(&self, p: DVec3) -> DVec3 {
        let p = self.stands().inverse() * p;
        DVec3::from_array(std::array::from_fn(|i| if self.back[i] { -p[i] } else { p[i] }))
    }
    fn shift(&mut self, axis: usize, by: f64) {
        self.at = (DVec3::from_array(self.at) + self.axis(axis) * by).to_array();
    }
    fn sight(&self, eye: DVec3) -> Sight {
        let to = DVec3::from_array(self.at) - eye;
        let far = to.length().max(0.01);
        Sight { eye, way: to / far, point: far * camera::span() / 900.0 }
    }
    /// An arrow that points at the eye or away from it is a dot nobody can pull.
    fn stretched(&self, s: &Sight, axis: usize) -> bool {
        self.axis(axis).dot(s.way).abs() < 0.96
    }
    /// A square or ring seen from its edge is a line.
    fn faces(&self, s: &Sight, axis: usize) -> bool {
        self.axis(axis).dot(s.way).abs() > 0.16
    }
    /// Where the ray is closest to an axis; None where it runs along it or away.
    fn along(&self, e: &Pointer, axis: usize) -> Option<f64> {
        let (d, a) = (DVec3::from_array(e.ray.dir), self.axis(axis));
        let w = DVec3::from_array(e.ray.from) - DVec3::from_array(self.at);
        let b = a.dot(d);
        let t = (a.dot(w) - b * d.dot(w)) / (1.0 - b * b);
        let s = d.dot(a * t - w);
        (1.0 - b * b > 1e-4 && s > 0.0 && s < crate::tuning::EDITOR_REACH).then_some(t)
    }
    /// The ray on the plane through the middle, from the middle.
    fn on(&self, e: &Pointer, normal: DVec3) -> Option<DVec3> {
        let (d, w) = (DVec3::from_array(e.ray.dir), DVec3::from_array(e.ray.from) - DVec3::from_array(self.at));
        let t = -w.dot(normal) / d.dot(normal);
        (t.is_finite() && t > 0.0 && t < crate::tuning::EDITOR_REACH).then(|| w + d * t)
    }
    /// The part under the mouse, and how near it is: 0 on it, 1 where it ends.
    fn under(&self, e: &Pointer) -> Option<(Part, f64)> {
        let s = self.sight(DVec3::from_array(e.ray.from));
        let (dir, long) = (DVec3::from_array(e.ray.dir), LENGTH * s.point);
        let middle = DVec3::from_array(self.at) - s.eye;
        // Points on the screen between the mouse and a place, from the middle.
        let off = |p: DVec3| {
            let v = middle + p;
            let t = v.dot(dir);
            if t > 0.0 { (v - dir * t).length() / (t * camera::span() / 900.0) } else { f64::MAX }
        };
        let mut all = vec![];
        let at = off(DVec3::ZERO);
        // The middle comes first where arrows begin.
        all.push((Part::Middle, if at < NODE * 0.65 { 0.0 } else { at / NODE }));
        if !self.folded {
            for i in 0..3 {
                let a = self.axis(i);
                if self.stretched(&s, i) {
                    if let Some(t) = self.along(e, i) {
                        let t = (t / long).clamp(0.0, 1.0);
                        all.push((Part::Arrow(i), off(a * t * long) / if t > NECK - 0.05 { HEAD } else { SHAFT }));
                    }
                    if self.scales {
                        all.push((Part::Knob(i), off(a * KNOB * long) / HEAD));
                    }
                }
                let Some(p) = self.on(e, a).filter(|_| self.faces(&s, i)) else { continue };
                let q = self.own(p) / long;
                let out = (0..3).filter(|&k| k != i).map(|k| (PLANE.0 - q[k]).max(q[k] - PLANE.1).max(0.0)).fold(0.0, f64::max) * LENGTH;
                all.push((Part::Plane(i), 0.3 + 0.7 * out / EDGE));
                if self.turns && p.dot(s.way) <= 0.05 * long {
                    all.push((Part::Ring(i), 0.1 + 0.9 * (p.length() - RING * long).abs() / s.point / HOOP));
                }
            }
        }
        all.into_iter().filter(|p| p.1 < 1.0).min_by(|a, b| a.1.total_cmp(&b.1))
    }
    /// How near the mouse is, to choose between several: below 1 it can be taken.
    pub fn near(&self, e: &Pointer) -> Option<f64> {
        self.under(e).map(|u| u.1)
    }
    /// Points on the screen between two places, seen from the last frame's camera.
    pub fn apart(&self, a: [f64; 3], b: [f64; 3]) -> f64 {
        let Some((eye, _)) = camera::view() else { return f64::MAX };
        let way = |p: [f64; 3]| (DVec3::from_array(p) - eye).normalize_or_zero();
        way(a).angle_between(way(b)) / camera::span() * 900.0
    }
    fn angle(&self, axis: usize, p: DVec3) -> f64 {
        let p = self.own(p);
        p[(axis + 2) % 3].atan2(p[(axis + 1) % 3]).to_degrees()
    }
    /// True while the gizmo has the mouse; it moves `at` in whole blocks.
    pub fn pointer(&mut self, e: &Pointer) -> bool {
        match e.phase {
            Phase::Hover => {
                self.over = self.under(e).map(|u| u.0);
                if self.over.is_some() {
                    find();
                }
                false
            }
            Phase::Press => {
                self.from = self.turned;
                self.held = self.under(e).and_then(|(p, _)| {
                    let start = match p {
                        Part::Arrow(i) | Part::Knob(i) => self.axis(i) * self.along(e, i)?,
                        Part::Plane(i) | Part::Ring(i) => self.on(e, self.axis(i))?,
                        // Kept at the same distance: the plane that faced the camera at the press.
                        Part::Middle => DVec3::from_array(e.ray.dir),
                    };
                    Some((p, start))
                });
                self.given = 0.0;
                self.held.is_some()
            }
            Phase::Drag => {
                let Some((part, start)) = self.held else { return false };
                match part {
                    Part::Arrow(i) => {
                        if let Some(t) = self.along(e, i) {
                            self.shift(i, self.snap(t - start.dot(self.axis(i))));
                        }
                    }
                    Part::Plane(i) => {
                        if let Some(p) = self.on(e, self.axis(i)) {
                            let by = self.own(p - start);
                            (0..3).filter(|&k| k != i).for_each(|k| self.shift(k, self.snap(by[k])));
                        }
                    }
                    Part::Middle => {
                        if let Some(p) = self.on(e, start) {
                            (0..3).for_each(|k| self.at[k] += self.snap(p[k]));
                        }
                    }
                    Part::Ring(i) => {
                        if let Some(p) = self.on(e, self.axis(i)) {
                            let all = self.angle(i, p) - self.angle(i, start);
                            let all = (all - self.given + 180.0).rem_euclid(360.0) - 180.0 + self.given;
                            let to = if e.modifiers.alt || self.step <= 0.0 { all } else { (all / self.step).round() * self.step };
                            if to != self.given {
                                self.change = Some(Change::Turn(i, to - self.given));
                                self.given = to;
                            }
                        }
                    }
                    Part::Knob(i) => {
                        let to = self.along(e, i).map_or(self.given, |t| self.snap(t - start.dot(self.axis(i))));
                        if to != self.given {
                            self.change = Some(Change::Scale(i, to));
                            self.given = to;
                        }
                    }
                }
                true
            }
            Phase::Release | Phase::Cancel => self.held.take().is_some(),
        }
    }
    pub fn draw(&self, out: &mut Overlay) {
        let Some((eye, _)) = camera::view() else { return };
        let (s, at) = (self.sight(eye), DVec3::from_array(self.at));
        let long = LENGTH * s.point;
        let active = self.held.map(|h| h.0).or(self.over);
        // One plain colour: the part under the mouse is brighter, and while one is held the others
        // step back. `clear` is how well its place can be seen.
        let look = |p: Part, rgb: [u8; 3], clear: f64| {
            let live = active == Some(p);
            let [r, g, b] = if live { rgb.map(|v| v + (255 - v) / 10 * 3) } else { rgb };
            let aside = if self.held.is_some() && !live { ASIDE } else { 1.0 };
            ([r, g, b, (255.0 * clear * aside) as u8], if live { 1.0 } else { 0.0 })
        };
        // How near the eye each part is, in arrow lengths, to draw the nearest last.
        let mut parts: Vec<(f64, Shape)> = Vec::with_capacity(16);
        let near = |p: DVec3| -p.dot(s.way);
        for (i, rgb) in RGB.into_iter().enumerate().filter(|_| !self.folded) {
            let (a, u, v) = (self.turned * self.way(i), self.turned * self.way((i + 1) % 3), self.turned * self.way((i + 2) % 3));
            let ahead = a.dot(s.way).abs();
            if self.turns && self.faces(&s, i) {
                let (rgba, more) = look(Part::Ring(i), rgb, 1.0);
                // The half in front: round the point nearest the eye, as far as the mouse finds it.
                let (x, y) = (-u.dot(s.way), -v.dot(s.way));
                let (to, wide) = (y.atan2(x), (-0.05 / RING / x.hypot(y).max(1e-9)).clamp(-1.0, 1.0).acos());
                // Nothing of the ball it lies on is nearer, only a knob outside of it.
                parts.push((1.0, Shape::Arc { at, u: u * RING * long, v: v * RING * long, from: to - wide, to: to + wide, width: THIN + more, rgba }));
            }
            if self.faces(&s, i) {
                // Seen from its edge it goes slowly, not at once.
                let (rgba, _) = look(Part::Plane(i), rgb, 0.85 * ((ahead - 0.16) / 0.12).clamp(0.2, 1.0));
                let (l, h) = (PLANE.0 + INSET / LENGTH, PLANE.1 - INSET / LENGTH);
                parts.push((near((u + v) * (l + h) / 2.0), Shape::Square { at: at + (u + v) * l * long, u: u * (h - l) * long, v: v * (h - l) * long, rgba }));
            }
            let held = self.held.is_some_and(|h| h.0 == Part::Arrow(i));
            if held {
                out.lines.push(Line { from: (at - a * long * 40.0).to_array(), to: (at + a * long * 40.0).to_array(), rgba: [rgb[0], rgb[1], rgb[2], 150], width: -(1.0 * camera::points()) as f32 });
            }
            if self.stretched(&s, i) || held {
                let clear = if held { 1.0 } else { ((0.96 - ahead) / 0.06).clamp(0.3, 1.0) };
                let (rgba, more) = look(Part::Arrow(i), rgb, clear);
                parts.push((near(a * 0.5), Shape::Arrow { from: at + a * CORE * s.point, tip: at + a * long, width: THIN + more, head: (POINT.0 + 2.0 * more, POINT.1 + more), rgba }));
                if self.scales {
                    let (rgba, more) = look(Part::Knob(i), rgb, clear);
                    let near = near(a);
                    parts.push((near + near.signum(), Shape::Knob { at: at + a * KNOB * long, half: KNOT + more, round: false, rim: false, rgba }));
                }
            }
        }
        parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.shapes.extend(parts.into_iter().map(|p| p.1));
        // Always whole: everything turns round it.
        let (rgba, more) = look(Part::Middle, [255; 3], 1.0);
        let rgba = if more > 0.0 { [61, 127, 217, rgba[3]] } else { rgba };
        out.shapes.push(Shape::Knob { at, half: if self.folded { NUB } else { CORE } + more, round: !self.folded, rim: true, rgba });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(phase: Phase, x: f64, y: f64) -> Pointer {
        Pointer { phase, ray: crate::api::Ray { from: [0.0, 0.0, -10.0], dir: DVec3::new(x, y, 10.0).normalize().to_array() }, hit: None, modifiers: Default::default() }
    }
    /// Points on the screen in blocks at the gizmo.
    fn point() -> f64 {
        Gizmo::default().sight(DVec3::new(0.0, 0.0, -10.0)).point
    }
    #[test]
    fn an_arrow_is_dragged_along_its_axis() {
        let (mut g, p) = (Gizmo::full([0.0; 3], false, false), point());
        assert!(!g.pointer(&e(Phase::Press, -70.0 * p, 0.0)));
        assert!(g.pointer(&e(Phase::Press, 70.0 * p, 0.0)));
        g.pointer(&e(Phase::Drag, 70.0 * p + 5.2, 0.0));
        assert_eq!(g.at, [5.0, 0.0, 0.0]);
    }
    #[test]
    fn a_hand_that_is_not_exact_takes_the_part_it_means() {
        let (g, p) = (Gizmo::full([0.0; 3], false, false), point());
        let under = |x: f64, y: f64| g.under(&e(Phase::Press, x * p, y * p)).map(|u| u.0);
        for off in [-13.0, 0.0, 13.0] {
            assert_eq!(under(80.0, off), Some(Part::Arrow(0)), "shaft, {off} beside");
            assert_eq!(under(130.0, off * 1.4), Some(Part::Arrow(0)), "head, {off} beside");
            assert_eq!(under(off, 80.0), Some(Part::Arrow(1)));
            assert_eq!(under(off * 0.7, off * 0.7), Some(Part::Middle));
        }
        assert_eq!(under(158.0, 0.0), Some(Part::Arrow(0)), "beyond the tip");
        assert_eq!(under(57.0, 57.0), Some(Part::Plane(2)));
        assert_eq!((under(-60.0, 0.0), under(200.0, 0.0)), (None, None));
        // The arrow that points away is a dot in the middle: it is not taken by mistake.
        assert!(!g.stretched(&g.sight(DVec3::new(0.0, 0.0, -10.0)), 2));
    }
    #[test]
    fn an_arrow_that_points_back_is_pulled_that_way() {
        let (mut g, p) = (Gizmo { back: [true, false, false], ..Gizmo::full([0.0; 3], false, false) }, point());
        assert!(!g.pointer(&e(Phase::Press, 80.0 * p, 0.0)));
        assert!(g.pointer(&e(Phase::Press, -80.0 * p, 0.0)));
        g.pointer(&e(Phase::Drag, -80.0 * p - 3.0, 0.0));
        assert_eq!(g.at, [-3.0, 0.0, 0.0]);
        g.pointer(&e(Phase::Release, 0.0, 0.0));
        g.at = [0.0; 3];
        let m = 0.4 * LENGTH * p;
        assert!(g.pointer(&e(Phase::Press, -m, m)));
        g.pointer(&e(Phase::Drag, -m + 2.0, m + 1.0));
        assert_eq!(g.at, [2.0, 1.0, 0.0]);
    }
    #[test]
    fn folded_there_is_only_the_middle() {
        let (g, p) = (Gizmo { folded: true, ..Gizmo::full([0.0; 3], true, true) }, point());
        assert_eq!(g.under(&e(Phase::Press, 80.0 * p, 0.0)), None);
        assert_eq!(g.under(&e(Phase::Press, 12.0 * p, 0.0)).map(|u| u.0), Some(Part::Middle));
    }
    #[test]
    fn a_ring_turns_in_steps_and_a_square_moves_two_ways() {
        let (mut g, p) = (Gizmo::full([0.0; 3], true, false), point());
        let r = RING * LENGTH * p;
        assert!(g.pointer(&e(Phase::Press, -r, 0.0)));
        g.pointer(&e(Phase::Drag, 0.0, -r));
        assert_eq!(g.change(), Some(Change::Turn(2, 90.0)));
        g.pointer(&e(Phase::Release, 0.0, -r));
        let m = 0.4 * LENGTH * p;
        assert!(g.pointer(&e(Phase::Press, m, m)));
        g.pointer(&e(Phase::Drag, m + 3.0, m + 2.0));
        assert_eq!(g.at, [3.0, 2.0, 0.0]);
    }
}
