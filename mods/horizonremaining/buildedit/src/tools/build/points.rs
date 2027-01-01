//! Points set with the mouse, one of them with a gizmo, and their own undo: for paths, surfaces
//! and the ruler.
use crate::api::{Cx, Overlay, Phase, Pointer, Ray};
use crate::editor::{form, theme};
use crate::gizmo::Gizmo;
use crate::world::history::{Fate, History};
use egui::{Key, Modifiers};
use glam::DVec3;

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Point<T> {
    /// The middle of its block.
    pub at: DVec3,
    pub more: T,
}
type State<T> = (Vec<Point<T>>, Option<usize>);
#[derive(Clone)]
enum Step<T> {
    Points(State<T>),
    /// Blocks were placed by this run of the history and the points stayed: the step is the editor's.
    Blocks(u64),
}
/// The points as they were before a run placed them, until it is known what became of it.
#[derive(Clone)]
struct Before<T> {
    run: u64,
    state: State<T>,
    undo: Vec<Step<T>>,
    redo: Vec<Step<T>>,
}
/// Who takes a step back or forward.
#[derive(PartialEq, Debug)]
enum Whose {
    Points,
    Editor,
    /// There is none.
    Nobody,
}
#[derive(Clone)]
pub struct Points<T> {
    pub all: Vec<Point<T>>,
    pub selected: Option<usize>,
    gizmo: Gizmo,
    /// As they were before the change going on.
    before: Option<State<T>>,
    undo: Vec<Step<T>>,
    redo: Vec<Step<T>>,
    /// What undo brings back was placed in the world by this run.
    placed: Option<u64>,
    waits: Option<Before<T>>,
    /// The points that came back because they changed nothing.
    refused: Option<Vec<Point<T>>>,
}
impl<T> Default for Points<T> {
    fn default() -> Self {
        Self { all: vec![], selected: None, gizmo: Gizmo::full([0.0; 3], false, false), before: None, undo: vec![], redo: vec![], placed: None, waits: None, refused: None }
    }
}
/// How far off the point the ray goes, as part of the distance; and the distance.
fn off(ray: &Ray, at: DVec3) -> (f64, f64) {
    let w = at - DVec3::from_array(ray.from);
    let along = w.dot(DVec3::from_array(ray.dir));
    if along <= 0.0 {
        return (f64::MAX, f64::MAX);
    }
    (w.cross(DVec3::from_array(ray.dir)).length() / along, along)
}
/// The nearest of `points` under the mouse that the ground does not hide.
pub fn seen(e: &Pointer, points: impl Iterator<Item = DVec3>) -> Option<usize> {
    let ground = e.hit.map_or(f64::MAX, |h| (DVec3::from_array(h.point) - DVec3::from_array(e.ray.from)).length());
    let under = points.enumerate().map(|(i, p)| (i, off(&e.ray, p))).filter(|(_, (o, d))| (*o < 0.012 || o * d < 0.35) && *d < ground + 1.5);
    under.min_by(|a, b| a.1.1.total_cmp(&b.1.1)).map(|u| u.0)
}
impl<T: Clone + Default + PartialEq> Points<T> {
    /// To be called before anything changes; undo comes back here.
    pub fn change(&mut self) {
        self.undo.push(Step::Points((self.all.clone(), self.selected)));
        self.redo.clear();
        self.placed = None;
        if self.undo.len() > 500 {
            self.undo.remove(0);
        }
    }
    /// Enter for points that changed nothing the last time puts them away.
    pub fn enough(&mut self) -> bool {
        let again = self.refused.take().is_some_and(|r| r == self.all) && !self.all.is_empty();
        if again {
            self.clear();
        }
        again
    }
    /// They were placed: undo of the world and of the points go back together.
    pub fn placed(&mut self, run: u64) {
        self.wait(run);
        self.clear();
        self.redo.clear();
        self.undo.drain(..self.undo.len().saturating_sub(1));
        self.placed = Some(run);
    }
    /// They were placed and stay: undo takes the blocks away before it goes on with the points.
    pub fn kept(&mut self, run: u64) {
        self.wait(run);
        self.undo.push(Step::Blocks(run));
        self.redo.clear();
        self.placed = None;
    }
    fn wait(&mut self, run: u64) {
        self.waits = Some(Before { run, state: (self.all.clone(), self.selected), undo: self.undo.clone(), redo: self.redo.clone() });
    }
    /// Once a frame: a run that placed nothing (the selection or the mask let nothing through)
    /// gives the points back, unless others were set meanwhile.
    pub fn settle(&mut self, history: &History) {
        let Some(b) = self.waits.take_if(|b| history.fate(b.run) != Fate::Going) else { return };
        if history.fate(b.run) == Fate::Done {
            return;
        }
        if self.placed == Some(b.run) {
            ((self.all, self.selected), self.undo, self.redo, self.placed) = (b.state, b.undo, b.redo, None);
            self.refused = Some(self.all.clone());
            self.follow();
        } else {
            self.undo.retain(|s| !matches!(s, Step::Blocks(r) if *r == b.run));
        }
    }
    pub fn clear(&mut self) {
        if !self.all.is_empty() {
            self.change();
            self.all.clear();
            self.selected = None;
        }
    }
    pub fn select(&mut self, i: Option<usize>) {
        self.selected = i.filter(|i| *i < self.all.len());
        self.follow();
    }
    /// The gizmo stands at the selected point.
    pub fn follow(&mut self) {
        if let Some(p) = self.selected.and_then(|i| self.all.get(i)) {
            self.gizmo.at = p.at.to_array();
        }
    }
    /// Behind the selected one.
    pub fn add(&mut self, at: DVec3) {
        self.change();
        let i = self.selected.map_or(self.all.len(), |i| i + 1).min(self.all.len());
        self.all.insert(i, Point { at, more: T::default() });
        self.select(Some(i));
    }
    /// Another point in the place of the selected (or last) one, to be pulled away.
    pub fn extrude(&mut self) {
        let Some(at) = self.selected.or(self.all.len().checked_sub(1)).and_then(|i| self.all.get(i)).map(|p| p.at) else { return };
        self.add(at);
    }
    pub fn remove(&mut self, i: usize) {
        if i < self.all.len() {
            self.change();
            self.all.remove(i);
            self.select(self.all.len().checked_sub(1).map(|last| i.saturating_sub(1).min(last)));
        }
    }
    /// `depth` as [`History::depth`]: blocks the editor has taken back by itself (its History
    /// window, its menu) are no step any more, and under newer steps of its own they wait.
    fn step(&mut self, back: bool, depth: impl Fn(u64, bool) -> Option<usize>) -> Whose {
        loop {
            let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
            match from.pop() {
                None => return Whose::Nobody,
                Some(Step::Blocks(run)) => match depth(run, back) {
                    Some(0) => {
                        to.push(Step::Blocks(run));
                        return Whose::Editor;
                    }
                    Some(_) => {
                        from.push(Step::Blocks(run));
                        return Whose::Editor;
                    }
                    None => {}
                },
                Some(Step::Points(s)) => {
                    let old = (std::mem::replace(&mut self.all, s.0), std::mem::replace(&mut self.selected, s.1));
                    to.push(Step::Points(old));
                    self.follow();
                    return Whose::Points;
                }
            }
        }
    }
    /// The mouse: the gizmo first, then a point to select, then a new one where it points.
    pub fn pointer(&mut self, e: &Pointer) {
        if !self.take(e) && e.phase == Phase::Press && let Some(h) = e.hit {
            self.add(DVec3::from_array(h.pos.map(|v| f64::from(v) + 0.5)));
        }
    }
    /// [`Points::pointer`] that sets no new point; true if the gizmo or a point took the mouse.
    pub fn take(&mut self, e: &Pointer) -> bool {
        if self.selected.is_some() {
            let was = self.gizmo.held();
            let took = self.gizmo.pointer(e);
            if took && !was && self.gizmo.held() {
                self.before = Some((self.all.clone(), self.selected));
            }
            if took && let Some(p) = self.selected.and_then(|i| self.all.get_mut(i)) {
                p.at = DVec3::from_array(self.gizmo.at);
            }
            if was && !self.gizmo.held() {
                match self.before.take() {
                    Some(b) if e.phase == Phase::Cancel => (self.all, self.selected) = b,
                    Some(b) if b.0 != self.all => {
                        self.undo.push(Step::Points(b));
                        self.redo.clear();
                    }
                    _ => {}
                }
                self.follow();
            }
            if took {
                return true;
            }
        }
        if e.phase == Phase::Hover && self.over(e) {
            crate::gizmo::find();
        }
        let found = if e.phase == Phase::Press { seen(e, self.all.iter().map(|p| p.at)) } else { None };
        if found.is_some() {
            self.select(found);
        }
        found.is_some()
    }
    /// The point under the mouse.
    pub fn under(&self, e: &Pointer) -> Option<usize> {
        seen(e, self.all.iter().map(|p| p.at))
    }
    /// A click there would take a point, not set one.
    pub fn over(&self, e: &Pointer) -> bool {
        seen(e, self.all.iter().map(|p| p.at)).is_some()
    }
    /// Delete, the extrude key, undo and redo, and the arrow keys.
    pub fn pressed(&mut self, key: Key, m: Modifiers, cx: &Cx<'_>) -> bool {
        if self.all.is_empty() && self.undo.is_empty() && self.redo.is_empty() {
            return false;
        }
        match key {
            Key::Z | Key::Y if m.command => return self.undo_key(key == Key::Z && !m.shift, cx.history) == Whose::Points,
            Key::E if m == Modifiers::NONE => self.extrude(),
            Key::Delete | Key::Backspace => match self.selected {
                Some(i) => self.remove(i),
                None => return false,
            },
            Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight | Key::PageUp | Key::PageDown => {
                let Some(i) = self.selected else { return false };
                let yaw = f64::from(cx.camera.yaw).to_radians();
                let ahead = if yaw.sin().abs() > yaw.cos().abs() { DVec3::X * -yaw.sin().signum() } else { DVec3::Z * yaw.cos().signum() };
                let right = DVec3::new(-ahead.z, 0.0, ahead.x);
                self.change();
                self.all[i].at += match key {
                    Key::ArrowUp => ahead,
                    Key::ArrowDown => -ahead,
                    Key::ArrowRight => right,
                    Key::ArrowLeft => -right,
                    Key::PageUp => DVec3::Y,
                    _ => -DVec3::Y,
                };
                self.follow();
            }
            _ => return false,
        }
        true
    }
    fn undo_key(&mut self, back: bool, history: &History) -> Whose {
        let depth = |run, back| history.depth(run, back);
        // Still on its way: the editor's undo waits for it too.
        if history.busy && self.waits.is_some() {
            return Whose::Editor;
        }
        if let Some(run) = self.placed.filter(|_| back) {
            let at = depth(run, true);
            // Something newer goes first.
            if at.is_some_and(|n| n > 0) {
                return Whose::Editor;
            }
            // The points come back, and the editor takes the blocks away, if it has not yet.
            self.placed = None;
            self.step(true, depth);
            self.redo.clear();
            return if at.is_some() { Whose::Editor } else { Whose::Points };
        }
        self.step(back, depth)
    }
    pub fn draw(&self, out: &mut Overlay) {
        for (i, p) in self.all.iter().enumerate() {
            let on = self.selected == Some(i);
            out.node(p.at, on);
        }
        if self.selected.is_some() {
            self.gizmo.draw(out);
        }
    }
    /// The points in a row to choose from, the position of the selected one, and "Remove".
    /// Returns the selected one to show more of it.
    pub fn options(&mut self, ui: &mut egui::Ui) -> Option<usize> {
        ui.add_space(theme::GAP);
        form::row(ui, &match self.all.len() { 1 => "1 point".to_owned(), n => format!("{n} points") }, |ui| {
            let small = |ui: &mut egui::Ui, on: bool, icon, name, what| ui.add_enabled_ui(on, |ui| form::small(ui, icon, name, what).clicked()).inner;
            // Only the points: steps of the world are left out here.
            if small(ui, !self.undo.is_empty(), "undo", "Undo", "Takes back the last change to the points.") {
                self.step(true, |_, _| None);
            }
            if small(ui, !self.redo.is_empty(), "redo", "Redo", "Makes the change to the points again that was taken back.") {
                self.step(false, |_, _| None);
            }
            if small(ui, !self.all.is_empty(), "delete", "Remove all points", "Takes away every point, to start over.") {
                self.clear();
            }
        });
        let mut to = self.selected;
        ui.horizontal_wrapped(|ui| {
            for i in 0..self.all.len().min(200) {
                if crate::editor::form::chosen(ui, to == Some(i), format!("{}", i + 1)).clicked() {
                    to = Some(i);
                }
            }
        });
        if to != self.selected {
            self.select(to);
        }
        let i = self.selected?;
        let mut at = self.all.get(i)?.at - 0.5;
        let mut moved = false;
        let gone = form::row(ui, &format!("Point {}", i + 1), |ui| form::small(ui, "close", "Remove this point", "Takes the point out; the ones beside it are joined.").clicked());
        // In a row of their own: a place like -1234 has to be read whole.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let wide = ((form::room(ui) - 8.0) / 3.0).clamp(24.0, 98.0).floor();
            for (axis, v) in at.as_mut().iter_mut().enumerate() {
                let r = form::number_field(ui, ui.scope_id().with(("point", i, axis)), wide, ["x", "y", "z"][axis], v, -3e7..=3e7, 1.0);
                if r.drag_started() || r.gained_focus() {
                    self.change();
                }
                moved |= r.changed();
            }
        });
        if moved {
            self.all[i].at = at.round() + 0.5;
            self.follow();
        }
        if gone.inner {
            self.remove(i);
        }
        self.selected.filter(|i| *i < self.all.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn points_come_and_go_and_undo() {
        let mut p: Points<()> = Points::default();
        p.add(DVec3::splat(0.5));
        p.add(DVec3::splat(9.5));
        p.select(Some(0));
        p.extrude();
        assert_eq!(p.all.iter().map(|p| p.at.x).collect::<Vec<_>>(), [0.5, 0.5, 9.5]);
        assert_eq!(p.selected, Some(1));
        p.remove(2);
        p.remove(1);
        assert_eq!(p.selected, Some(0));
        let none = |_, _| None;
        (0..3).for_each(|_| assert_eq!(p.step(true, none), Whose::Points));
        assert_eq!(p.all.len(), 2);
        assert_eq!(p.step(false, none), Whose::Points);
        assert_eq!(p.all.len(), 3);
        // A ray at the point selects it, one beside it adds another.
        let ray = |x: f64| Pointer { phase: Phase::Press, ray: Ray { from: [x, 0.5, -20.0], dir: [0.0, 0.0, 1.0] }, hit: Some(crate::api::Hit { pos: [x as i32, 0, 30], face: [0, 0, -1], point: [x, 0.5, 30.0] }), modifiers: Default::default() };
        p.select(None);
        p.pointer(&ray(0.5));
        assert_eq!((p.selected, p.all.len()), (Some(0), 3));
        p.select(None);
        p.pointer(&ray(40.5));
        assert_eq!(p.all.len(), 4);
        // Placed as a copy: the first undo is the editor's, the next one a point's.
        p.kept(7);
        let there = |_, _| Some(0);
        assert_eq!((p.step(true, there), p.all.len()), (Whose::Editor, 4));
        assert_eq!((p.step(false, there), p.step(true, there)), (Whose::Editor, Whose::Editor));
        assert_eq!((p.step(true, there), p.all.len()), (Whose::Points, 3));
        // The editor has undone the blocks from its window: the points go on by themselves.
        p.kept(8);
        assert_eq!((p.step(true, none), p.all.len()), (Whose::Points, 2));
    }
    #[test]
    fn a_run_that_places_nothing_gives_the_points_back() {
        use crate::world::edit::Edit;
        use crate::world::history::{Kind, Stats};
        use crate::world::mask::Selection;
        let edit = |x| Edit::fill("", &Selection::of_box(crate::world::Bounds::of([x, 0, 0], [x, 0, 0])), 1);
        let (mut p, mut h): (Points<()>, _) = (Points::default(), History::default());
        for x in 0..3 {
            p.add(DVec3::new(f64::from(x), 0.0, 0.0));
        }
        h.run(edit(0), "a");
        p.placed(h.runs);
        p.settle(&h);
        assert!(p.all.is_empty());
        h.refused("nothing to change".into(), Some(Kind::Do));
        p.settle(&h);
        assert_eq!((p.all.len(), p.undo.len(), p.selected), (3, 3, Some(2)));
        // This one is done; another edit on top is undone first, then both go back together.
        h.run(edit(0), "a");
        p.placed(h.runs);
        h.done(edit(0), Edit::default(), Kind::Do, Stats::default());
        p.settle(&h);
        assert!(p.all.is_empty());
        h.run(edit(5), "a");
        h.done(edit(5), Edit::default(), Kind::Do, Stats::default());
        assert_eq!((p.undo_key(true, &h), p.all.len()), (Whose::Editor, 0));
        h.undo("a");
        h.done(edit(5), Edit::default(), Kind::Undo, Stats::default());
        assert_eq!((p.undo_key(true, &h), p.all.len()), (Whose::Editor, 3));
        // Undone from the History window: then only the points come back.
        h.undo("a");
        h.done(edit(0), Edit::default(), Kind::Undo, Stats::default());
        h.run(edit(0), "a");
        p.placed(h.runs);
        h.done(edit(0), Edit::default(), Kind::Do, Stats::default());
        p.settle(&h);
        h.undo("a");
        h.done(edit(0), Edit::default(), Kind::Undo, Stats::default());
        assert_eq!((p.undo_key(true, &h), p.all.len()), (Whose::Points, 3));
    }
}
