//! Modify: works on the selection. Sweeps it round an axis, copies it in a row or in a circle,
//! or twists it. The axis goes through a point: right click or the gizmo moves it, Enter places.
use crate::editor::form::Hint;
use crate::editor::form;
use super::{Later, commit, ghost_of, question};
use crate::api::{Cx, Ghost, Line, Overlay, Phase, Pointer, Tool};
use crate::editor::widgets::slider;
use crate::gizmo::Gizmo;
use crate::placement::{FETCHED, Take, take};
use crate::tools::keep::{Keep, Keeper, choices};
use crate::tuning::build as t;
use crate::world::clip::{Clip, Resample};
use crate::world::edit::{Builder, Edit, Tile};
use crate::world::states::{States, is};
use crate::world::turn::{Turn, Turner};
use crate::world::{AIR, Bounds, P, block_at};
use egui::{Key, Modifiers};
use glam::{DMat3, DVec3};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

choices! {
    pub enum Mode {
        Revolve = "Revolve" => "Sweep round",
        Translate = "Translate copies" => "Copies in a row",
        Rotate = "Rotate copies" => "Copies in a ring",
        Twist = "Twist",
    }
}
choices! {
    pub enum Axis {
        X = "X",
        Y = "Y",
        Z = "Z",
    }
}
#[derive(Clone, Debug)]
struct Options {
    mode: Mode,
    axis: Axis,
    angle: f32,
    twist: f32,
    /// Of a revolve in all; of rotated copies for each.
    move_by: [f32; 3],
    count: i32,
    /// Times the size of the selection, or blocks.
    relative: bool,
    times: [f32; 3],
    blocks: [i32; 3],
    even: bool,
    step: f32,
    keep: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self { mode: Mode::Revolve, axis: Axis::Y, angle: 360.0, twist: 90.0, move_by: [0.0; 3], count: 3, relative: true, times: [1.0, 0.0, 0.0], blocks: [8, 0, 0], even: true, step: 45.0, keep: false }
    }
}
impl Keep for Options {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("mode", &mut self.mode);
        k.field("axis", &mut self.axis);
        k.field("angle", &mut self.angle);
        k.field("twist", &mut self.twist);
        for (i, a) in ["x", "y", "z"].into_iter().enumerate() {
            k.field(&format!("translation_{a}"), &mut self.move_by[i]);
            k.field(&format!("relative_{a}"), &mut self.times[i]);
        }
        k.field("offset", &mut self.blocks);
        k.field("count", &mut self.count);
        k.field("relative", &mut self.relative);
        k.field("equidistant", &mut self.even);
        k.field("step", &mut self.step);
        k.field("keep_existing", &mut self.keep);
    }
}
/// What the selection held, and where.
#[derive(Clone)]
struct Source {
    clip: Arc<Clip>,
    at: P,
    revision: u64,
}
#[derive(Default)]
pub struct Modify {
    o: Options,
    /// The axis goes through its place; None before there is a selection.
    gizmo: Option<Gizmo>,
    source: Option<Source>,
    /// The selection whose blocks were asked for.
    asked: Option<u64>,
    /// Counts the blocks read, for the preview's question.
    read: u64,
    made: Later<Clip>,
    /// Why nothing is made of the selection.
    trouble: Option<String>,
    /// Only once the mouse or a button of this tool was used does it take Enter.
    empty: bool,
}
fn turn(axis: usize, degrees: f64) -> DMat3 {
    DMat3::from_axis_angle(DVec3::AXES[axis], degrees.to_radians())
}
fn middle(p: P) -> DVec3 {
    DVec3::from_array(p.map(|v| f64::from(v) + 0.5))
}
/// Quarter turns of states, made as they are needed.
struct Turners<'a>(&'a States, HashMap<i32, Turner<'a>>);
impl Turners<'_> {
    fn state(&mut self, axis: usize, degrees: f64, state: u32) -> u32 {
        let n = ((degrees / 90.0).round() as i32).rem_euclid(4);
        let states = self.0;
        self.1.entry(n).or_insert_with(|| Turner::new(Turn::nearest(turn(axis, f64::from(n) * 90.0)), states)).state(state)
    }
}
/// No block is further off than this.
const FAR: i32 = 100_000_000;
/// Blocks [`made`] lays, one over the other too.
fn work(o: &Options, s: &Source, pivot: DVec3) -> f64 {
    let (n, count) = (s.clip.edit.blocks() as f64, f64::from(o.count.max(0)));
    let all = s.clip.size.iter().map(|v| f64::from(*v)).product::<f64>();
    match o.mode {
        Mode::Translate => n * count,
        Mode::Rotate => all * count,
        Mode::Twist => all * 2.0,
        Mode::Revolve => {
            let b = s.clip.bounds(s.at);
            let far = (0..3).filter(|i| *i != o.axis as usize).map(|i| (f64::from(b.min[i]) - pivot[i]).abs().max((f64::from(b.max[i]) + 1.0 - pivot[i]).abs()).powi(2)).sum::<f64>().sqrt();
            // The same block again and again is quicker than another one.
            n * ((f64::from(o.angle).abs().to_radians() * far + DVec3::from_array(o.move_by.map(f64::from)).length()) * 2.2 + 1.0) / 3.0
        }
    }
}
/// What comes of the source, at world coordinates.
fn made(o: &Options, s: &Source, pivot: DVec3, states: &States) -> Edit {
    let axis = o.axis as usize;
    let mut out = Builder::default();
    let mut tiles: HashMap<P, Tile> = HashMap::new();
    let mut all: Vec<(P, u32)> = Vec::new();
    for e in &s.clip.edit.sections {
        all.extend(e.mask.iter().map(|i| (block_at(e.at, i), e.states.get(i))).filter(|(_, b)| !states.is(*b, is::AIR)).map(|(p, b)| (std::array::from_fn(|i| p[i] + s.at[i]), b)));
    }
    let mut copy = |clip: &Clip, at: P| {
        let e = clip.at(at);
        for s in &e.sections {
            for i in s.mask.iter().filter(|i| !states.is(s.states.get(*i), is::AIR)) {
                out.set(block_at(s.at, i), s.states.get(i));
                tiles.remove(&block_at(s.at, i));
            }
        }
        tiles.extend(e.tiles.into_iter().map(|t| (t.pos, t)));
    };
    match o.mode {
        Mode::Translate => {
            let size = s.clip.size;
            for n in (1..=o.count).rev() {
                let by = |i: usize| if o.relative { (f64::from(o.times[i]) * f64::from(size[i]) * f64::from(n)).round() as i32 } else { o.blocks[i].saturating_mul(n) };
                copy(&s.clip, std::array::from_fn(|i| s.at[i].saturating_add(by(i)).clamp(-FAR, FAR)));
            }
        }
        Mode::Rotate => {
            let half = DVec3::from_array(s.clip.size.map(|v| f64::from(v) / 2.0));
            let from = DVec3::from_array(s.at.map(f64::from)) + half - pivot;
            for n in (1..=o.count).rev() {
                let angle = f64::from(n) * if o.even { 360.0 / f64::from(o.count + 1) } else { f64::from(o.step) };
                let m = turn(axis, angle);
                let whole = (angle / 90.0 - (angle / 90.0).round()).abs() < 1e-6;
                let clip = if whole { s.clip.turned(Turn::nearest(m), states) } else { s.clip.formed(m, Resample::Nearest, states) };
                let to = pivot + m * from + DVec3::from_array(o.move_by.map(f64::from)) * f64::from(n);
                let corner = to - DVec3::from_array(clip.size.map(|v| f64::from(v) / 2.0));
                copy(&clip, (corner + 0.25).floor().as_ivec3().to_array().map(|v| v.clamp(-FAR, FAR)));
            }
        }
        Mode::Revolve => {
            let mut turners = Turners(states, HashMap::new());
            let far = all.iter().map(|(p, _)| { let mut d = middle(*p) - pivot; d[axis] = 0.0; d.length() }).fold(0.5, f64::max);
            let angle = f64::from(o.angle);
            let way = DVec3::from_array(o.move_by.map(f64::from));
            // Steps of less than half a block at the rim.
            let steps = ((angle.abs().to_radians() * far + way.length()) * 2.2).ceil().max(1.0);
            let steps = steps as u32;
            // The first to come stays: the selection itself is not turned.
            for n in 0..=steps {
                let part = f64::from(n) / f64::from(steps);
                let (m, by) = (turn(axis, angle * part), way * part);
                for (p, state) in &all {
                    let q = (pivot + m * (middle(*p) - pivot) + by + 1e-7).floor().as_ivec3().to_array();
                    if out.get(q).is_none() {
                        out.set(q, turners.state(axis, angle * part, *state));
                    }
                }
            }
        }
        Mode::Twist => {
            let mut turners = Turners(states, HashMap::new());
            let there: HashMap<P, u32> = all.iter().copied().collect();
            all.iter().for_each(|(p, _)| out.set(*p, AIR));
            let (size, (u, v)) = (s.clip.size, ((axis + 1) % 3, (axis + 2) % 3));
            for layer in 0..size[axis] {
                let angle = f64::from(o.twist) * f64::from(layer) / f64::from((size[axis] - 1).max(1));
                let (m, back) = (turn(axis, angle), turn(axis, -angle));
                // Where the corners of the layer come to.
                let corner = |a: i32, b: i32| {
                    let mut c = DVec3::ZERO;
                    (c[axis], c[u], c[v]) = (f64::from(s.at[axis] + layer) + 0.5, f64::from(s.at[u] + a * size[u]), f64::from(s.at[v] + b * size[v]));
                    pivot + m * (c - pivot)
                };
                let c = [corner(0, 0), corner(0, 1), corner(1, 0), corner(1, 1)];
                let (lo, hi) = c.iter().fold((c[0], c[0]), |(l, h), p| (l.min(*p), h.max(*p)));
                for a in lo[u].floor() as i32..=hi[u].floor() as i32 {
                    for b in lo[v].floor() as i32..=hi[v].floor() as i32 {
                        let mut q = [0; 3];
                        (q[axis], q[u], q[v]) = (s.at[axis] + layer, a, b);
                        let from = (pivot + back * (middle(q) - pivot) + 1e-7).floor().as_ivec3().to_array();
                        if let Some(state) = there.get(&from) {
                            out.set(q, turners.state(axis, angle, *state));
                        }
                    }
                }
            }
        }
    }
    let tiles = tiles.into_values().filter(|t| out.get(t.pos).is_some()).collect();
    Edit { tiles, ..out.finish(o.mode.name()) }
}
impl Modify {
    /// The selection's blocks, asked for anew when it changes.
    fn look(&mut self, cx: &mut Cx<'_>) {
        self.empty = cx.selection.is_empty();
        let Some(b) = cx.selection.bounds() else {
            (self.source, self.asked, self.gizmo) = (None, None, None);
            return;
        };
        let now = cx.selection.revision;
        if self.asked.is_some()
            && let Some((clip, at)) = FETCHED.lock().unwrap_or_else(|e| e.into_inner()).take()
        {
            let revision = self.asked.take().unwrap_or(now);
            self.read += 1;
            self.source = Some(Source { clip, at, revision });
        }
        if self.asked.is_none() && self.source.as_ref().is_none_or(|s| s.revision != now) {
            if self.source.as_ref().is_none_or(|s| s.clip.bounds(s.at) != b) || self.gizmo.is_none() {
                self.gizmo = Some(Gizmo::full(self::mean(b).to_array(), false, false));
            }
            self.asked = Some(now);
            take(cx, Take::Fetch, false);
        }
    }
    fn pivot(&self) -> DVec3 {
        self.gizmo.as_ref().map_or(DVec3::ZERO, |g| DVec3::from_array(g.at))
    }
    fn update(&mut self, cx: &mut Cx<'_>) {
        self.look(cx);
        let Some(s) = self.source.clone() else { return };
        let (o, pivot, states) = (self.o.clone(), self.pivot(), cx.states.clone());
        self.trouble = crate::editor::too_large(work(&o, &s, pivot), t::COPIED);
        if self.trouble.is_some() {
            return;
        }
        self.made.ask(question(&(&o, self.read, pivot)), false, move || ghost_of(made(&o, &s, pivot, &states)));
    }
    fn place(&mut self, cx: &mut Cx<'_>) {
        let Some(s) = self.source.clone() else { return };
        let q = question(&(&self.o, self.read, self.pivot()));
        let work = work(&self.o, &s, self.pivot());
        if let Some(why) = crate::editor::too_large(work, t::COPIED) {
            return crate::editor::say(why);
        }
        let edit = match self.made.now().filter(|_| self.made.is(q)) {
            Some(c) => c.edit.clone(),
            None if work > crate::tuning::SMALL_CLIP * 10.0 => return crate::editor::say(crate::editor::MAKING),
            None => made(&self.o, &s, self.pivot(), cx.states),
        };
        // What is made of the selection does not stay inside it.
        let selection = std::mem::take(cx.selection);
        commit(cx, self.o.mode.name(), edit, self.o.keep, false, None);
        *cx.selection = selection;
        if self.o.mode == Mode::Twist {
            // Its blocks are others now.
            self.source = None;
        }
    }
}
fn mean(b: Bounds) -> DVec3 {
    DVec3::from_array(std::array::from_fn(|i| f64::from(b.min[i] + b.max[i] + 1) / 2.0))
}
impl Tool for Modify {
    fn id(&self) -> &'static str {
        "modify"
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Turns, repeats or twists copies of the selection round a point. Use it for towers, stairs and wheels.", verb: "Set the middle", hands: &[("use", "Click to set the point it turns round")] }
    }
    fn name(&self) -> &'static str {
        "Modify"
    }
    fn settings(&self) -> Value {
        Keeper::save(&mut self.o.clone())
    }
    fn set_settings(&mut self, v: &Value) {
        Keeper::load(&mut self.o, v);
    }
    fn pressed(&mut self, key: Key, m: Modifiers, cx: &mut Cx<'_>) -> bool {
        if key == Key::Enter && m == Modifiers::NONE && self.source.is_some() && !cx.selection.is_empty() {
            self.place(cx);
            return true;
        }
        key == Key::Enter && m == Modifiers::NONE && self.source.take().is_some()
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        self.update(cx);
        if self.empty {
            form::note(ui, "First select the blocks to copy or turn, with one of the select tools.");
        }
        let o = &mut self.o;
        o.mode.combo(ui, "Mode");
        if o.mode != Mode::Translate {
            o.axis.pick(ui, "Axis");
        }
        let three = |ui: &mut egui::Ui, name: &str, v: &mut [f32; 3]| {
            form::numbers(ui, name, v, f32::MIN..=f32::MAX, 0.05);
        };
        match o.mode {
            Mode::Revolve => {
                slider(ui, &mut o.angle, -360.0..=360.0, "Angle").hint("How far round it goes, in degrees. 360 is a full circle.");
                three(ui, "Move along", &mut o.move_by);
            }
            Mode::Twist => _ = slider(ui, &mut o.twist, -720.0..=720.0, "Angle"),
            Mode::Translate | Mode::Rotate => {
                slider(ui, &mut o.count, 1..=32, "Copies");
            }
        }
        if o.mode == Mode::Translate {
            form::pick(ui, "Distance in", &mut o.relative, &[(true, "Sizes"), (false, "Blocks")]);
            if o.relative {
                three(ui, "Distance", &mut o.times);
            } else {
                form::numbers(ui, "Distance", &mut o.blocks, i32::MIN..=i32::MAX, 0.1);
            }
        }
        if o.mode == Mode::Rotate {
            form::check(ui, &mut o.even, "Even circle").hint("Spreads the copies evenly over a full circle.");
            if !o.even {
                slider(ui, &mut o.step, -180.0..=180.0, "Angle");
            }
            three(ui, "Move along", &mut o.move_by);
        }
        form::check(ui, &mut o.keep, "Keep existing blocks").hint("Leaves the blocks that are there and fills only air.");
        if o.mode != Mode::Translate
            && let Some(g) = &mut self.gizmo
        {
            form::numbers(ui, "Turns round", &mut g.at, f64::MIN..=f64::MAX, 0.05);
            if let Some(b) = cx.selection.bounds()
                && ui.button("To the middle").clicked()
            {
                g.at = mean(b).to_array();
            }
        }
        if let Some(t) = &self.trouble {
            form::problem(ui, t);
        }
        if form::primary(ui, self.source.is_some() && !cx.history.busy, "Apply", "confirm").clicked() {
            self.place(cx);
        }
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        if self.o.mode != Mode::Translate
            && let Some(g) = &mut self.gizmo
            && !g.pointer(&e)
            && e.phase == Phase::Press
            && let Some(h) = e.hit
        {
            g.at = middle(h.pos).to_array();
        }
        self.update(cx);
    }
    fn draw(&self, out: &mut Overlay) {
        if self.empty || self.source.is_none() {
            return;
        }
        if let Some(clip) = self.made.now().filter(|c| self.trouble.is_none() && !c.edit.sections.is_empty()) {
            out.ghosts.push(Ghost::new(clip, [0; 3]));
        }
        if let (Some(g), true) = (&self.gizmo, self.o.mode != Mode::Translate) {
            let (at, a) = (DVec3::from_array(g.at), DVec3::AXES[self.o.axis as usize] * 64.0);
            out.lines.push(Line { from: (at - a).to_array(), to: (at + a).to_array(), rgba: [61, 127, 217, 255], width: 2.0 });
            g.draw(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::states::sample;
    fn source(at: P, size: P) -> Source {
        let mut b = Builder::default();
        (0..size[0]).for_each(|x| (0..size[1]).for_each(|y| (0..size[2]).for_each(|z| b.set([x, y, z], 1))));
        Source { clip: Arc::new(Clip { edit: b.finish(""), size, entities: vec![], biomes: None }), at, revision: 0 }
    }
    fn has(e: &Edit, p: P) -> Option<u32> {
        e.sections.iter().find(|s| s.at == crate::world::section_of(p) && s.mask.get(crate::world::index_in(p))).map(|s| s.states.get(crate::world::index_in(p)))
    }
    #[test]
    fn a_post_becomes_a_ring() {
        let s = source([10, 0, 0], [2, 3, 1]);
        let e = made(&Options::default(), &s, DVec3::new(0.5, 0.0, 0.5), &sample());
        for (x, z) in [(10, 0), (11, 0), (-10, 0), (0, 10), (0, -11), (7, 7), (-7, 7)] {
            assert_eq!(has(&e, [x, 1, z]), Some(1), "{x} {z}");
        }
        assert_eq!((has(&e, [8, 1, 0]), has(&e, [0, 3, 10])), (None, None));
        // No holes: every block between the two circles.
        for x in -12..=12i32 {
            for z in -12..=12i32 {
                let r = f64::from(x * x + z * z).sqrt();
                assert!(!(10.0..=11.0).contains(&r) || has(&e, [x, 2, z]) == Some(1), "{x} {z}");
            }
        }
    }
    #[test]
    fn copies_and_twists() {
        let s = source([4, 0, 0], [2, 1, 1]);
        let o = Options { mode: Mode::Translate, count: 2, times: [2.0, 1.0, 0.0], ..Default::default() };
        let e = made(&o, &s, DVec3::ZERO, &sample());
        assert_eq!((has(&e, [8, 1, 0]), has(&e, [13, 2, 0]), e.blocks()), (Some(1), Some(1), 4));
        let o = Options { mode: Mode::Rotate, count: 3, ..Default::default() };
        let e = made(&o, &s, DVec3::new(0.5, 0.5, 0.5), &sample());
        assert_eq!((has(&e, [-5, 0, 0]), has(&e, [0, 0, 4]), has(&e, [0, 0, -5]), e.blocks()), (Some(1), Some(1), Some(1), 6));
        let o = Options { mode: Mode::Twist, twist: 90.0, ..Default::default() };
        let e = made(&o, &source([0, 0, 0], [9, 5, 1]), DVec3::new(4.5, 2.5, 0.5), &sample());
        assert_eq!((has(&e, [0, 0, 0]), has(&e, [0, 4, 0]), has(&e, [4, 4, 4]), has(&e, [4, 4, -4])), (Some(1), Some(AIR), Some(1), Some(1)));
    }
}
