//! The builder tools of the slot right of the hotbar: Move, Clone, Stack, Smear, Extrude, Erase and
//! Setup Symmetry. Left click sets corner 1, right click corner 2, the wheel starts the action,
//! right click confirms, left click ends it.
use super::blocks::Node;
use super::{Settings, eye};
use crate::api::{Cx, Ghost, Hit, Overlay, Region};
use crate::placement::{self, OPTIONS, Placement};
use crate::tuning::{self, ingame as t};
use crate::world::blocks::{Blocks, Reader};
use crate::world::clip::Clip;
use crate::world::edit::{Builder, Edit, EntityEdit, Tile};
use crate::world::history::{Job, send};
use crate::world::mask::Selection;
use crate::world::states::{States, is};
use crate::world::{AIR, Bounds, P, block_at};
use egui::{Key, Modifiers};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

pub const NAMES: [&str; 7] = ["Move", "Clone", "Stack", "Smear", "Extrude", "Erase", "Setup symmetry"];
const MOVE: usize = 0;
const CLONE: usize = 1;
const STACK: usize = 2;
const SMEAR: usize = 3;
const EXTRUDE: usize = 4;
const ERASE: usize = 5;
const SYMMETRY: usize = 6;

/// Blocks on their way: the copy, how far it is, and what the preview shows.
pub struct Held {
    placement: Placement,
    /// Where the blocks came from.
    from: Bounds,
    /// Steps along each axis: blocks for Smear, copies for Stack.
    steps: P,
    /// Smear's blocks for these steps, at world coordinates.
    smear: Option<(P, Arc<Clip>)>,
}
/// The blocks Extrude would take, and their open face.
struct Open {
    face: P,
    blocks: Selection,
    region: Region,
    since: Instant,
}
#[derive(Default)]
pub struct Tools {
    /// Connected blocks taken at once, from the settings.
    limit: usize,
    pub tool: usize,
    corners: [Option<P>; 2],
    /// Connected blocks, inside the box of the corners: they count instead of the whole box.
    shape: Option<Selection>,
    /// Goes up with the shape, for what is drawn of it.
    shaped: u64,
    pub held: Option<Held>,
    pub node: Option<Node>,
    /// The copy is asked of the server; the wheel has gone so far meanwhile.
    asked: Option<P>,
    axis: Option<(usize, i32, Instant)>,
    hover: Option<Hit>,
    arrow: Option<(usize, i32)>,
    open: Option<Open>,
    opening: Option<Receiver<Open>>,
    pub said: Option<String>,
}
impl std::fmt::Debug for Tools {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {:?} held {:?} asked {:?} node {:?}", NAMES[self.tool], self.corners, self.held.as_ref().map(|h| (h.placement.at, h.placement.clip.size, h.steps)), self.asked, self.node)
    }
}

impl Tools {
    pub fn choose(&mut self, n: i32) {
        self.tool = n.rem_euclid(NAMES.len() as i32) as usize;
        self.stop();
        self.set_corners([None; 2], None);
    }
    fn set_corners(&mut self, corners: [Option<P>; 2], shape: Option<Selection>) {
        (self.corners, self.shape) = (corners, shape);
        self.shaped += 1;
    }
    fn stop(&mut self) {
        (self.held, self.asked, self.axis) = (None, None, None);
    }
    fn bounds(&self) -> Option<Bounds> {
        match self.corners {
            [Some(a), Some(b)] => Some(Bounds::of(a, b)),
            [a, b] => a.or(b).map(|p| Bounds::of(p, p)),
        }
    }
    /// The blocks the tools work on.
    fn area(&self) -> Option<Selection> {
        self.shape.clone().or_else(|| self.bounds().map(Selection::of_box))
    }
    /// The wheel moves blocks; without a box it moves on to the next slot.
    pub fn takes_scroll(&self) -> bool {
        self.tool <= SMEAR && self.bounds().is_some()
    }
    /// The size and distance shown above the hotbar.
    pub fn status(&self) -> Option<String> {
        if self.tool == SYMMETRY {
            let n = self.node?;
            let mut on: Vec<&str> = (0..3).filter(|&a| n.mirror[a]).map(|a| ["X", "Y", "Z"][a]).collect();
            on.extend(n.turns.then_some("rotation"));
            return Some(if on.is_empty() { "Symmetry: off".into() } else { format!("Symmetry: {}", on.join(", ")) });
        }
        let b = self.bounds()?;
        let [x, y, z] = b.size();
        let size = self.shape.as_ref().map_or_else(|| format!("{x} x {y} x {z}"), |s| format!("{} connected blocks", s.count()));
        Some(match &self.held {
            Some(h) => {
                let d: P = if self.tool <= CLONE { std::array::from_fn(|i| h.placement.at[i] - h.from.min[i]) } else { h.steps };
                format!("{size}   {:+} {:+} {:+}", d[0], d[1], d[2])
            }
            None => size,
        })
    }
    pub fn hints(&self) -> &'static str {
        match (self.tool, self.held.is_some()) {
            (EXTRUDE, _) => "Right click: grow   Left click: shrink",
            (ERASE, _) => "Left/right click: corners   Delete: erase   Right click without a box: connected blocks",
            (SYMMETRY, _) => "Right click: set node   Ctrl+F: mirror   Ctrl+R: rotate   Delete: remove",
            (_, false) => "Left/right click: corners   Middle click: extend   Scroll: start",
            (MOVE | CLONE, true) => "Scroll: move   X/Y/Z: axis   Ctrl+R: rotate   Ctrl+F: flip   Right click: place   Left click: end",
            _ => "Scroll: extend   X/Y/Z: axis   Right click: place   Left click: end",
        }
    }
    pub fn click(&mut self, cx: &mut Cx<'_>, o: Settings, button: usize, hit: Option<Hit>) {
        match (self.tool, button, hit) {
            (SYMMETRY, 1, Some(h)) => {
                let at = Node::on(h.pos, h.face, h.point);
                self.node = Some(Node { at, ..self.node.unwrap_or_default() });
            }
            (SYMMETRY, ..) => {}
            (EXTRUDE, 0 | 1, Some(h)) => extrude(cx, h, button == 1),
            (EXTRUDE, ..) => {}
            (ERASE, 1, Some(h)) if self.corners == [None; 2] => {
                let all = connected(&*cx.game.snapshot(around(h.pos, self.limit.clamp(128, 512) as i32)), cx.states, h.pos, self.limit, |_| true);
                erase(cx, "Erase", &all);
            }
            _ if self.held.is_some() => match button {
                0 => self.stop(),
                1 => self.confirm(cx, o),
                _ => self.bring(hit),
            },
            (_, 0 | 1 | 2, Some(h)) if self.bounds().is_some_and(|b| b.union(&Bounds::of(h.pos, h.pos)).too_large()) => {
                self.said = Some("Too far away from the other corner".into());
                // The old box ends, so that the next click can start one here.
                self.stop();
                self.set_corners([None; 2], None);
            }
            (_, 0 | 1, Some(h)) => {
                self.stop();
                let mut corners = self.corners;
                corners[button] = Some(h.pos);
                self.set_corners(corners, None);
            }
            (_, 2, Some(h)) if o.middle_connected => {
                self.stop();
                let all = connected(&*cx.game.snapshot(around(h.pos, self.limit.clamp(128, 512) as i32)), cx.states, h.pos, self.limit, |_| true);
                if let Some(b) = all.iter().map(|p| Bounds::of(*p, *p)).reduce(|a, b| a.union(&b)) {
                    let mut shape = Selection::default();
                    all.iter().for_each(|p| shape.insert(*p));
                    self.set_corners([Some(b.min), Some(b.max)], Some(shape));
                }
            }
            (_, 2, Some(h)) => {
                self.stop();
                match self.bounds() {
                    Some(b) => {
                        let u = b.union(&Bounds::of(h.pos, h.pos));
                        self.set_corners([Some(u.min), Some(u.max)], None);
                    }
                    None => self.set_corners([Some(h.pos), Some(h.pos)], None),
                }
            }
            _ => {}
        }
    }
    /// The axis of the wheel: a held X, Y or Z, else where the player looks.
    fn direction(&mut self, cx: &mut Cx<'_>, lock: bool) -> (usize, i32) {
        let look = eye(cx).map_or([0.0, 0.0, 1.0], |e| e.1);
        let host = cx.game.host();
        let key = ["x", "y", "z"].iter().position(|k| host.is_key_down(&format!("key.keyboard.{k}")));
        let axis = key.unwrap_or_else(|| (0..3).max_by(|&a, &b| look[a].abs().total_cmp(&look[b].abs())).unwrap_or(2));
        let now = (axis, if look[axis] < 0.0 { -1 } else { 1 });
        match self.axis {
            Some((a, s, at)) if lock && key.is_none() && at.elapsed().as_secs_f32() < t::AXIS_HOLD => (a, s),
            _ => now,
        }
    }
    pub fn scroll(&mut self, cx: &mut Cx<'_>, o: Settings, by: i32) {
        let Some(b) = self.bounds().filter(|_| self.tool <= SMEAR) else { return };
        let (axis, sign) = self.direction(cx, o.direction_lock);
        self.axis = Some((axis, sign, Instant::now()));
        let mut d = [0; 3];
        d[axis] = sign * by;
        if self.held.is_none() {
            let steps = self.asked.get_or_insert([0; 3]);
            (0..3).for_each(|i| steps[i] += d[i]);
            if *steps == d {
                placement::expect_builder();
                let at = self.area().unwrap_or_default();
                send(Job::Copy { at, origin: b.min, air: true, entities: o.copy_entities, biomes: false, dimension: cx.dimension.into() });
            }
            return;
        }
        self.step(d);
    }
    fn step(&mut self, d: P) {
        let Some(h) = &mut self.held else { return };
        if self.tool <= CLONE {
            h.placement.nudge(d);
        } else {
            (0..3).for_each(|i| h.steps[i] += d[i]);
        }
    }
    /// The server's copy is here.
    fn take(&mut self, clip: Arc<Clip>) {
        let (Some(steps), Some(b)) = (self.asked.take(), self.bounds()) else { return };
        let placement = Placement::new(NAMES[self.tool], clip, b.min, self.area().filter(|_| self.tool == MOVE));
        self.held = Some(Held { placement, from: b, steps: [0; 3], smear: None });
        self.step(steps);
    }
    /// Middle click: the copy goes to the place clicked, a stack or smear as far as there.
    fn bring(&mut self, hit: Option<Hit>) {
        let (Some(at), Some(h)) = (hit, &mut self.held) else { return };
        let to: P = std::array::from_fn(|i| at.pos[i] + at.face[i]);
        let b = h.from;
        if self.tool <= CLONE {
            let s = h.placement.clip.size;
            let low = [to[0] - s[0] / 2, to[1], to[2] - s[2] / 2];
            h.placement.nudge(std::array::from_fn(|i| low[i] - h.placement.at[i]));
            return;
        }
        // Along the axis with the longest way, to the block itself.
        let way: P = std::array::from_fn(|i| if at.pos[i] > b.max[i] { at.pos[i] - b.max[i] } else { (at.pos[i] - b.min[i]).min(0) });
        let axis = (0..3).max_by_key(|&i| way[i].abs()).unwrap_or(0);
        let size = if self.tool == STACK { b.size()[axis] } else { 1 };
        h.steps[axis] = way[axis].signum() * (way[axis].abs() + size - 1).div_euclid(size);
    }
    pub fn key(&mut self, cx: &mut Cx<'_>, k: &str) -> bool {
        let look = eye(cx).map_or(([0.0, 0.0, 1.0], 0.0), |e| (e.1, e.2));
        if self.tool == SYMMETRY {
            let Some(n) = &mut self.node else { return k != "z" && k != "y" };
            match k {
                "f" => {
                    let axis = (0..3).max_by(|&a, &b| look.0[a].abs().total_cmp(&look.0[b].abs())).unwrap_or(0);
                    n.mirror[axis] ^= true;
                }
                "r" => n.turns ^= true,
                "delete" | "backspace" => self.node = None,
                _ => return false,
            }
            return true;
        }
        match k {
            "f" | "r" => {
                if self.tool <= CLONE && let Some(h) = &mut self.held {
                    let mut p = Some(h.placement.clone());
                    let yaw = std::mem::replace(&mut cx.camera.yaw, look.1);
                    std::mem::swap(cx.placement, &mut p);
                    placement::pressed(if k == "f" { Key::F } else { Key::R }, Modifiers::COMMAND | Modifiers::CTRL, cx);
                    std::mem::swap(cx.placement, &mut p);
                    cx.camera.yaw = yaw;
                    h.placement = p.unwrap_or_else(|| h.placement.clone());
                }
                true
            }
            "delete" | "backspace" => {
                if let Some(all) = self.area().filter(|_| self.tool != EXTRUDE) {
                    cx.history.run(Edit::fill("Erase", &all, AIR), cx.dimension);
                    self.stop();
                    self.set_corners([None; 2], None);
                }
                true
            }
            _ => false,
        }
    }
    /// Fills the box with a block of the hotbar.
    pub fn fill(&mut self, cx: &mut Cx<'_>, state: u32) {
        if let Some(all) = self.area() {
            cx.history.run(Edit::fill("Fill", &all, state), cx.dimension);
        }
    }
    pub fn nudge(&mut self, cx: &mut Cx<'_>, by: i32) {
        let (axis, sign) = self.direction(cx, false);
        if self.held.is_some() {
            let mut d = [0; 3];
            d[axis] = sign * by;
            return self.step(d);
        }
        let mut corners = self.corners;
        corners.iter_mut().flatten().for_each(|c| c[axis] += sign * by);
        let mut d = [0; 3];
        d[axis] = sign * by;
        let shape = self.shape.as_ref().map(|s| shifted(s, d));
        self.set_corners(corners, shape);
    }
    fn confirm(&mut self, cx: &mut Cx<'_>, o: Settings) {
        if cx.history.busy {
            return;
        }
        let Some(h) = &mut self.held else { return };
        if self.tool <= CLONE {
            let keep = self.tool == CLONE;
            let mine = placement::Options { keep_existing: o.keep_existing, merge: false, air: o.copy_air, entities: o.copy_entities, local: false, mask: false, unlock: false, biomes: false };
            let theirs = std::mem::replace(&mut *OPTIONS.lock().unwrap_or_else(|e| e.into_inner()), mine);
            let mut p = Some(h.placement.clone());
            // The editor's own selection and held blocks stay as they are.
            let kept = cx.selection.clone();
            std::mem::swap(cx.placement, &mut p);
            placement::confirm(cx, keep, false);
            placement::forget_sent();
            std::mem::swap(cx.placement, &mut p);
            *cx.selection = kept;
            *OPTIONS.lock().unwrap_or_else(|e| e.into_inner()) = theirs;
            if !keep {
                let b = h.placement.clip.bounds(h.placement.at);
                let shape = self.shape.is_some().then(|| shifted(&cells(&h.placement.clip), h.placement.at));
                self.stop();
                self.set_corners([Some(b.min), Some(b.max)], shape);
            }
            return;
        }
        if h.steps == [0; 3] {
            return;
        }
        let (clip, from, steps, tool) = (h.placement.clip.clone(), h.from, h.steps, self.tool);
        let far: P = std::array::from_fn(|i| steps[i] * if tool == STACK { from.size()[i] } else { 1 });
        let all = from.union(&Bounds { min: std::array::from_fn(|i| from.min[i] + far[i]), max: std::array::from_fn(|i| from.max[i] + far[i]) });
        let (blocks, states) = (cx.game.snapshot(all), cx.states.clone());
        cx.history.compute(blocks, cx.dimension, move |blocks| if tool == STACK { stacked(blocks, &states, &clip, from, steps, o) } else { smeared(blocks, &states, &clip, from, steps, o) });
        self.stop();
    }
    pub fn frame(&mut self, cx: &mut Cx<'_>, o: Settings, slot: bool) {
        if let Some(clip) = placement::builder_copy() {
            self.take(clip);
        }
        self.limit = o.connected_limit.max(1) as usize;
        let here = eye(cx);
        if let (Some(n), Some((at, ..))) = (self.node, here) {
            if (0..3).any(|i| (f64::from(n.at[i]) / 2.0 - at[i]).abs() > f64::from(o.symmetry_range)) {
                self.node = None;
                self.said = Some("Symmetry: out of range, node removed".into());
            }
        }
        if !slot {
            self.stop();
            self.hover = None;
            return;
        }
        self.hover = here.and_then(|(from, dir, _)| cx.game.ray(crate::api::Ray { from, dir }, tuning::EDITOR_REACH));
        self.open_face(cx);
        self.arrow = self.takes_scroll().then(|| self.direction(cx, o.direction_lock));
        if self.tool != SMEAR {
            return;
        }
        let Some(h) = self.held.as_mut().filter(|h| h.steps != [0; 3] && h.smear.as_ref().is_none_or(|s| s.0 != h.steps)) else { return };
        let long = h.steps.iter().map(|v| v.unsigned_abs() as u64).max().unwrap_or(0);
        if h.from.volume() * long <= t::SMEAR_PREVIEW {
            let far = Bounds { min: std::array::from_fn(|i| h.from.min[i] + h.steps[i]), max: std::array::from_fn(|i| h.from.max[i] + h.steps[i]) };
            let blocks = cx.game.snapshot(h.from.union(&far));
            let edit = smeared(&*blocks, cx.states, &h.placement.clip, h.from, h.steps, o);
            h.smear = Some((h.steps, Arc::new(Clip { edit, size: [1; 3], entities: Vec::new(), biomes: None })));
        } else {
            h.smear = None;
        }
    }
    /// Looks for the face under the crosshair, away from the game. One found holds for all its
    /// blocks, and is looked at anew now and then: others build too.
    fn open_face(&mut self, cx: &mut Cx<'_>) {
        if self.tool != EXTRUDE || cx.history.busy {
            (self.open, self.opening) = (None, None);
            return;
        }
        if let Some(found) = self.opening.as_ref().map(Receiver::try_recv).filter(|r| !matches!(r, Err(TryRecvError::Empty))) {
            (self.open, self.opening) = (found.ok(), None);
        }
        let Some(h) = self.hover.filter(|h| self.opening.is_none() && !self.open.as_ref().is_some_and(|o| o.holds(h) && o.since.elapsed().as_secs() < 1)) else { return };
        let (blocks, states, (send, receive)) = (cx.game.snapshot(around(h.pos, 256)), cx.states.clone(), channel());
        self.opening = Some(receive);
        std::thread::spawn(move || {
            let mut all = Selection::default();
            face_of(&*blocks, &states, h.pos, h.face).iter().for_each(|b| all.insert(b.0));
            let mut quads = crate::world::mesh::build(&all);
            quads.retain(|q| crate::world::mesh::SIDES[q.shape as usize & 7] == h.face);
            _ = send.send(Open { face: h.face, blocks: all, region: Region { quads: Arc::new(quads), at: [0; 3], rgba: Region::BRUSH }, since: Instant::now() });
        });
    }
    pub fn draw(&self, out: &mut Overlay, slot: bool) {
        if let Some(n) = self.node.filter(|n| slot && self.tool == SYMMETRY || n.active()) {
            node(out, &n);
        }
        if !slot {
            return;
        }
        if self.tool == SYMMETRY {
            if let Some(h) = self.hover {
                let at = Node::on(h.pos, h.face, h.point).map(|v| f64::from(v) / 2.0);
                out.cuboid(at.map(|v| v - 0.08), at.map(|v| v + 0.08), [255, 255, 255, 160], 1.5);
            }
            return;
        }
        if self.tool == EXTRUDE {
            let seen = self.open.as_ref().filter(|o| self.hover.is_some_and(|h| o.holds(&h)));
            out.regions.extend(seen.map(|o| o.region.clone()));
            return;
        }
        let edges = |out: &mut Overlay, b: Bounds, rgba| out.cuboid(b.min.map(|v| f64::from(v) - 0.005), b.max.map(|v| f64::from(v) + 1.005), rgba, 2.0);
        let Some(b) = self.bounds() else { return };
        edges(out, b, if self.held.is_some() { [160, 160, 160, 200] } else { [255, 255, 255, 255] });
        // Made anew only for another box.
        static FACES: std::sync::Mutex<Option<(Bounds, u64, Region)>> = std::sync::Mutex::new(None);
        let mut faces = FACES.lock().unwrap_or_else(|e| e.into_inner());
        if faces.as_ref().is_none_or(|f| (f.0, f.1) != (b, self.shaped)) {
            let rgba = [255, 255, 255, if self.shape.is_some() { 90 } else { 24 }];
            *faces = self.area().map(|a| (b, self.shaped, Region::of(&a, rgba)));
        }
        out.regions.extend(faces.as_ref().map(|f| f.2.clone()));
        drop(faces);
        for (c, rgba) in self.corners.iter().zip([[255, 80, 80, 255], [80, 140, 255, 255]]) {
            if let Some(c) = c.filter(|_| self.held.is_none() && self.shape.is_none()) {
                edges(out, Bounds::of(c, c), rgba);
            }
        }
        let mut last = b;
        if let Some(h) = &self.held {
            match self.tool {
                MOVE | CLONE => {
                    last = h.placement.clip.bounds(h.placement.at);
                    out.ghosts.push(Ghost::new(h.placement.clip.clone(), h.placement.at));
                }
                STACK => {
                    let size = b.size();
                    let ends: P = std::array::from_fn(|i| h.steps[i] * size[i]);
                    let end = Bounds { min: std::array::from_fn(|i| b.min[i] + ends[i]), max: std::array::from_fn(|i| b.max[i] + ends[i]) };
                    let all = copies(h.steps);
                    if all.len() <= t::STACK_GHOSTS {
                        out.ghosts.extend(all.iter().map(|c| Ghost::new(h.placement.clip.clone(), std::array::from_fn(|i| b.min[i] + c[i] * size[i]))));
                    }
                    last = b.union(&end);
                }
                _ => {
                    last = Bounds { min: std::array::from_fn(|i| b.min[i] + h.steps[i]), max: std::array::from_fn(|i| b.max[i] + h.steps[i]) };
                    out.ghosts.extend(h.smear.iter().map(|s| Ghost::new(s.1.clone(), [0; 3])));
                }
            }
            edges(out, last, [61, 127, 217, 255]);
        }
        if let Some((axis, sign)) = self.arrow {
            arrow(out, last, axis, sign);
        }
    }
}

impl Open {
    fn holds(&self, h: &Hit) -> bool {
        self.face == h.face && self.blocks.contains(h.pos)
    }
}
/// An arrow out of the side the wheel moves to when it turns up.
fn arrow(out: &mut Overlay, b: Bounds, axis: usize, sign: i32) {
    let rgba = [[255, 90, 90, 255], [110, 255, 110, 255], [100, 150, 255, 255]][axis];
    let mut from: [f64; 3] = std::array::from_fn(|i| f64::from(b.min[i] + b.max[i] + 1) / 2.0);
    from[axis] = f64::from(if sign > 0 { b.max[axis] + 1 } else { b.min[axis] });
    let s = f64::from(sign);
    let mut to = from;
    to[axis] += s * 1.2;
    out.lines.push(crate::api::Line { from, to, rgba, width: 4.0 });
    for (side, by) in (0..3).filter(|&i| i != axis).flat_map(|i| [(i, 0.25), (i, -0.25)]) {
        let mut back = to;
        back[axis] -= s * 0.35;
        back[side] += by;
        out.lines.push(crate::api::Line { from: to, to: back, rgba, width: 4.0 });
    }
}
fn node(out: &mut Overlay, n: &Node) {
    let at = n.at.map(|v| f64::from(v) / 2.0);
    let rgba = if n.active() { [255, 220, 40, 255] } else { [150, 150, 150, 255] };
    out.cuboid(at.map(|v| v - 0.12), at.map(|v| v + 0.12), rgba, 3.0);
    for axis in 0..3 {
        // The plane of a mirror as a square; the turning axis as a line.
        if n.mirror[axis] {
            let mut size = [4.0; 3];
            size[axis] = 0.0;
            let c = [[255, 90, 90, 200], [110, 255, 110, 200], [100, 150, 255, 200]][axis];
            out.cuboid(std::array::from_fn(|i| at[i] - size[i]), std::array::from_fn(|i| at[i] + size[i]), c, 1.5);
        }
    }
    if n.turns {
        out.lines.push(crate::api::Line { from: [at[0], at[1] - 6.0, at[2]], to: [at[0], at[1] + 6.0, at[2]], rgba, width: 2.5 });
    }
}

/// The blocks a clip has, at its own coordinates.
fn cells(clip: &Clip) -> Selection {
    let mut out = Selection::default();
    clip.edit.sections.iter().for_each(|s| out.put(s.at, s.mask.clone()));
    out
}
fn shifted(all: &Selection, by: P) -> Selection {
    let mut out = Selection::default();
    for (s, m) in all.sections() {
        m.iter().for_each(|i| {
            let p = block_at(s, i);
            out.insert(std::array::from_fn(|k| p[k] + by[k]));
        });
    }
    out
}
fn around(p: P, r: i32) -> Bounds {
    Bounds { min: p.map(|v| v - r), max: p.map(|v| v + r) }
}
/// Blocks of one kind that touch each other, the nearest first.
fn connected(blocks: &dyn Blocks, states: &States, from: P, limit: usize, go: impl Fn(P) -> bool) -> Vec<P> {
    let mut reader = Reader::new(blocks);
    let kind = |s: u32| states.states.get(s as usize).map(|s| s.block);
    let same = kind(reader.get(from));
    let (mut seen, mut line, mut out) = (HashSet::from([from]), VecDeque::from([from]), Vec::new());
    while let Some(p) = line.pop_front() {
        out.push(p);
        if out.len() >= limit {
            break;
        }
        for (axis, by) in (0..3).flat_map(|a| [(a, 1), (a, -1)]) {
            let mut q = p;
            q[axis] += by;
            if go([q[0] - p[0], q[1] - p[1], q[2] - p[2]]) && !seen.contains(&q) && kind(reader.get(q)) == same {
                seen.insert(q);
                line.push_back(q);
            }
        }
    }
    out
}
fn erase(cx: &mut Cx<'_>, name: &str, at: &[P]) {
    let mut b = Builder::default();
    at.iter().for_each(|&p| b.set(p, AIR));
    cx.history.run(b.finish(name), cx.dimension);
}
/// The face of like blocks that nothing covers grows by a layer, or loses one.
fn extrude(cx: &mut Cx<'_>, h: Hit, grow: bool) {
    let states = cx.states.clone();
    cx.history.compute(cx.game.snapshot(around(h.pos, 256)), cx.dimension, move |blocks| {
        let mut b = Builder::default();
        for (p, s) in face_of(blocks, &states, h.pos, h.face) {
            if grow {
                b.set(std::array::from_fn(|i| p[i] + h.face[i]), s);
            } else {
                b.set(p, AIR);
            }
        }
        b.finish("Extrude")
    });
}
fn face_of(blocks: &dyn Blocks, states: &States, from: P, face: P) -> Vec<(P, u32)> {
    let mut reader = Reader::new(blocks);
    let flat = |d: P| (0..3).all(|i| d[i] * face[i] == 0);
    struct Open<'a>(&'a dyn Blocks, &'a States, P);
    impl Blocks for Open<'_> {
        /// A covered block does not count.
        fn get(&self, p: P) -> u32 {
            let above = self.0.get(std::array::from_fn(|i| p[i] + self.2[i]));
            if self.1.is(above, is::AIR | is::REPLACEABLE) { self.0.get(p) } else { u32::MAX }
        }
        fn section(&self, _: crate::world::S, _: &mut [u32; 4096]) -> bool {
            false
        }
    }
    let open = Open(blocks, states, face);
    let (mut seen, mut line, mut out) = (HashSet::from([from]), VecDeque::from([from]), Vec::new());
    let kind = |s: u32| states.states.get(s as usize).map(|s| s.block);
    let same = kind(reader.get(from));
    while let Some(p) = line.pop_front() {
        out.push((p, reader.get(p)));
        if out.len() >= tuning::CONNECTED_LIMIT {
            break;
        }
        for (axis, by) in (0..3).flat_map(|a| [(a, 1), (a, -1)]) {
            let mut d = [0; 3];
            d[axis] = by;
            let q = std::array::from_fn(|i| p[i] + d[i]);
            if flat(d) && !seen.contains(&q) && kind(open.get(q)) == same {
                seen.insert(q);
                line.push_back(q);
            }
        }
    }
    out
}
/// The grid of copies without the first, which is there already.
fn copies(steps: P) -> Vec<P> {
    let run = |n: i32| (0..=n.abs()).map(move |i| i * n.signum());
    run(steps[0]).flat_map(|x| run(steps[1]).flat_map(move |y| run(steps[2]).map(move |z| [x, y, z]))).filter(|c| *c != [0; 3]).collect()
}
fn stacked(blocks: &dyn Blocks, states: &States, clip: &Clip, from: Bounds, steps: P, o: Settings) -> Edit {
    let (size, mut reader, mut b, mut tiles, mut entities) = (from.size(), Reader::new(blocks), Builder::default(), Vec::new(), Vec::new());
    for c in copies(steps) {
        let at: P = std::array::from_fn(|i| from.min[i] + c[i] * size[i]);
        let mut free = |p: P, s: u32| (o.copy_air || !states.is(s, is::AIR)) && (!o.keep_existing || states.is(reader.get(p), is::AIR));
        let mut placed = HashSet::new();
        for s in &clip.edit.sections {
            for i in s.mask.iter() {
                let l = block_at(s.at, i);
                let p = std::array::from_fn(|k| l[k] + at[k]);
                if free(p, s.states.get(i)) {
                    b.set(p, s.states.get(i));
                    if !clip.edit.tiles.is_empty() {
                        placed.insert(p);
                    }
                }
            }
        }
        tiles.extend(clip.edit.tiles.iter().map(|t| Tile { pos: std::array::from_fn(|i| t.pos[i] + at[i]), nbt: t.nbt.clone() }).filter(|t| placed.contains(&t.pos)));
        if o.copy_entities {
            entities.extend(clip.entities.iter().map(|e| EntityEdit::Add { at: std::array::from_fn(|i| e.at[i] + f64::from(at[i])), nbt: placement::unnamed(&e.nbt) }));
        }
    }
    Edit { tiles, entities, ..b.finish("Stack") }
}
/// Every block goes its way step by step, until something solid is in it.
fn smeared(blocks: &dyn Blocks, states: &States, clip: &Clip, from: Bounds, steps: P, o: Settings) -> Edit {
    let long = steps.iter().map(|v| v.abs()).max().unwrap_or(0);
    // What it starts from stays; the box of a shape also has room to fill.
    let (mut reader, mut b, own) = (Reader::new(blocks), Builder::default(), cells(clip));
    for s in &clip.edit.sections {
        for i in s.mask.iter() {
            let (l, state) = (block_at(s.at, i), s.states.get(i));
            if states.is(state, is::AIR) {
                continue;
            }
            for n in 1..=long {
                // Rounded the same way on both sides of zero.
                let p: P = std::array::from_fn(|k| from.min[k] + l[k] + (f64::from(steps[k] * n) / f64::from(long) + 0.5).floor() as i32);
                if own.contains(std::array::from_fn(|k| p[k] - from.min[k])) {
                    continue;
                }
                let there = reader.get(p);
                if states.is(there, is::SOLID) || o.keep_existing && !states.is(there, is::AIR) {
                    break;
                }
                b.set(p, state);
            }
        }
    }
    b.finish("Smear")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::states::sample;
    struct World(Vec<(P, u32)>);
    impl Blocks for World {
        fn get(&self, p: P) -> u32 {
            self.0.iter().find(|b| b.0 == p).map_or(0, |b| b.1)
        }
        fn section(&self, s: crate::world::S, out: &mut [u32; 4096]) -> bool {
            (0..4096).for_each(|i| out[i] = self.get(block_at(s, i)));
            true
        }
    }
    fn clip(size: P) -> Clip {
        let mut b = Builder::default();
        (0..size[0]).for_each(|x| (0..size[1]).for_each(|y| (0..size[2]).for_each(|z| b.set([x, y, z], 1))));
        Clip { edit: b.finish(""), size, entities: vec![], biomes: None }
    }
    #[test]
    fn stack_makes_a_grid() {
        assert_eq!(copies([2, 0, -1]).len(), 5);
        let from = Bounds::of([0, 0, 0], [1, 0, 0]);
        let e = stacked(&World(vec![]), &sample(), &clip([2, 1, 1]), from, [2, 0, -1], Settings::default());
        assert_eq!(e.blocks(), 10);
        let there = World(vec![([2, 0, 0], 1)]);
        assert_eq!(stacked(&there, &sample(), &clip([2, 1, 1]), from, [1, 0, 0], Settings { keep_existing: true, ..Default::default() }).blocks(), 1);
    }
    #[test]
    fn smear_stops_at_solid_blocks() {
        let from = Bounds::of([0, 0, 0], [0, 1, 0]);
        let wall = World(vec![([3, 0, 0], 1)]);
        assert_eq!(smeared(&wall, &sample(), &clip([1, 2, 1]), from, [5, 0, 0], Settings::default()).blocks(), 2 + 5);
        assert_eq!(smeared(&World(vec![]), &sample(), &clip([1, 1, 1]), Bounds::of([0; 3], [0; 3]), [-4, 2, 0], Settings::default()).blocks(), 4);
    }
    #[test]
    fn a_shape_goes_its_way_without_the_rest_of_its_box() {
        // An L of three blocks in a box of four.
        let mut b = Builder::default();
        [[0, 0, 0], [1, 0, 0], [0, 1, 0]].iter().for_each(|p| b.set(*p, 1));
        let clip = Clip { edit: b.finish(""), size: [2, 2, 1], entities: vec![], biomes: None };
        let from = Bounds::of([5, 0, 0], [6, 1, 0]);
        assert_eq!(stacked(&World(vec![]), &sample(), &clip, from, [1, 0, 0], Settings::default()).blocks(), 3);
        // The free corner is filled on the way.
        assert_eq!(smeared(&World(vec![]), &sample(), &clip, from, [1, 0, 0], Settings::default()).blocks(), 2);
        let moved = shifted(&cells(&clip), [15, -1, 3]);
        assert!(moved.count() == 3 && moved.contains([16, -1, 3]) && !moved.contains([16, 0, 3]));
    }
    #[test]
    fn extrude_takes_the_open_face() {
        let floor: Vec<(P, u32)> = (0..9).map(|i| ([i % 3, 0, i / 3], 1)).chain([([1, 1, 1], 2)]).collect();
        // The middle is covered.
        assert_eq!(face_of(&World(floor), &sample(), [0, 0, 0], [0, 1, 0]).len(), 8);
    }
}
