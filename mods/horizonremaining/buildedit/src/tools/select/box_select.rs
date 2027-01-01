//! Box selection: drag between two corners or click both. The box then has a handle at each corner
//! and in the middle until Enter confirms it; the one taken last has arrows. The selection follows
//! at once.
use crate::editor::form::Hint;
use crate::editor::form;
use super::{joins, masked};
use crate::api::{Cx, Hit, Overlay, Phase, Pointer, Region, Tool};
use crate::gizmo::Gizmo;
use crate::tuning::{PLANE_REACH, SKY_CORNER};
use crate::world::states::is;
use crate::world::mask::{Join, Selection};
use crate::world::{Bounds, P};
use egui::{Key, Modifiers};
use serde_json::{Value, json};

/// What of a box is selected.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Takes {
    #[default]
    All,
    Blocks,
    Air,
}
/// The place a corner would go to.
#[derive(Clone)]
struct Spot {
    pos: P,
    /// There is a block, not air.
    block: bool,
    /// The side of the block it lies against.
    against: Option<Hit>,
}
pub struct BoxSelect {
    join: Join,
    /// Corners go into the air beside the block, not on it.
    air: bool,
    takes: Takes,
    /// The corners as they were set, while the box can still be changed.
    corners: Option<[P; 2]>,
    /// Where the button went down, and whether the mouse has left that block since.
    press: Option<(P, bool)>,
    /// One corner is clicked, the other to come.
    waiting: bool,
    /// The selection before the box joined, and its revision since.
    base: Option<(Selection, u64)>,
    /// The last confirmed box and what it was joined to.
    last: Option<([P; 2], Selection)>,
    /// Corner 1, corner 2 and the middle, which moves both.
    gizmos: [Gizmo; 3],
    /// The one with arrows.
    chosen: usize,
    over: Option<Spot>,
    /// The first corner, for its mark.
    first: Option<Spot>,
}
impl Default for BoxSelect {
    /// A new box replaces the old selection: one forgotten far away would be filled along with it.
    fn default() -> Self {
        Self { join: Join::Replace, air: false, takes: Takes::All, corners: None, press: None, waiting: false, base: None, last: None, gizmos: Default::default(), chosen: 1, over: None, first: None }
    }
}
impl BoxSelect {
    fn bounds(&self) -> Option<Bounds> {
        self.corners.map(|[a, b]| Bounds::of(a, b))
    }
    fn place(&mut self) {
        let Some([a, b]) = self.corners else { return };
        // At the box's own corners, so that they are apart in a small one too. The one in the hand
        // stays with it.
        let corner = |p: P, q: P| std::array::from_fn(|i| f64::from(p[i] + i32::from(p[i] > q[i])));
        let ends = [corner(a, b), std::array::from_fn(|i| f64::from(b[i] + i32::from(b[i] >= a[i]))), std::array::from_fn(|i| f64::from(a[i] + b[i] + 1) / 2.0)];
        for (n, (g, at)) in self.gizmos.iter_mut().zip(ends).enumerate() {
            g.folded = n != self.chosen;
            if !g.held() {
                // Arrows point out of the box: pulled, they make it larger.
                g.back = match n {
                    0 => std::array::from_fn(|i| a[i] <= b[i]),
                    1 => std::array::from_fn(|i| b[i] < a[i]),
                    _ => [false; 3],
                };
                g.at = at;
            }
        }
    }
    /// The selection is what it was before, joined with the box as it is now.
    fn update(&mut self, cx: &mut Cx<'_>) {
        let Some(b) = self.bounds() else { return };
        if b.too_large() {
            return crate::editor::say("This box is too large to select");
        }
        let base = self.base.get_or_insert_with(|| (cx.selection.clone(), 0));
        let found = masked(cx, Selection::of_box(b));
        let states = cx.states.clone();
        let found = match self.takes {
            Takes::All => found,
            Takes::Blocks => super::only(cx, found, |s| !states.is(s, is::AIR)),
            Takes::Air => super::only(cx, found, |s| states.is(s, is::AIR)),
        };
        let mut all = base.0.clone();
        all.join(found, self.join);
        cx.selection.join(all, Join::Replace);
        base.1 = cx.selection.revision;
    }
    /// Arrow keys: up and right push the side that way out, down and left pull it in; Page Up and
    /// Page Down do it with the top. Shift takes the opposite side, Ctrl moves the whole box.
    fn step(&mut self, key: Key, m: Modifiers, cx: &mut Cx<'_>) -> bool {
        if self.corners.is_none() && !self.reopen(cx) {
            return false;
        }
        let Some(mut b) = self.bounds() else { return false };
        let yaw = f64::from(cx.camera.yaw).to_radians();
        let ahead: P = if yaw.sin().abs() > yaw.cos().abs() { [-yaw.sin().signum() as i32, 0, 0] } else { [0, 0, yaw.cos().signum() as i32] };
        let right: P = [-ahead[2], 0, ahead[0]];
        let (way, by) = match key {
            Key::ArrowUp => (ahead, 1),
            Key::ArrowDown => (ahead, -1),
            Key::ArrowRight => (right, 1),
            Key::ArrowLeft => (right, -1),
            Key::PageUp => ([0, 1, 0], 1),
            _ => ([0, 1, 0], -1),
        };
        let Some(axis) = way.iter().position(|v| *v != 0) else { return false };
        if m.command || m.ctrl {
            b.min[axis] += way[axis] * by;
            b.max[axis] += way[axis] * by;
        } else if (way[axis] > 0) != m.shift {
            b.max[axis] = (b.max[axis] + by).max(b.min[axis]);
        } else {
            b.min[axis] = (b.min[axis] - by).min(b.max[axis]);
        }
        // Each corner stays the corner it was.
        if let Some(c) = &mut self.corners {
            for i in 0..3 {
                (c[0][i], c[1][i]) = if c[0][i] <= c[1][i] { (b.min[i], b.max[i]) } else { (b.max[i], b.min[i]) };
            }
        }
        self.place();
        self.update(cx);
        true
    }
    /// Takes the selected box up again: the last one, or a selection that is a whole box.
    fn reopen(&mut self, cx: &mut Cx<'_>) -> bool {
        let Some(b) = cx.selection.bounds() else { return false };
        if let Some((c, base)) = self.last.take_if(|l| Bounds::of(l.0[0], l.0[1]).size() == b.size() && Bounds::of(l.0[0], l.0[1]).min == b.min) {
            (self.corners, self.base) = (Some(c), Some((base, cx.selection.revision)));
            return true;
        }
        let [x, y, z] = b.size().map(|v| v as u64);
        if x * y * z != cx.selection.count() as u64 {
            return false;
        }
        (self.corners, self.base) = (Some([b.min, b.max]), Some((Selection::default(), cx.selection.revision)));
        true
    }
    fn confirm(&mut self) {
        if let (Some(c), Some((base, _))) = (self.corners.take(), self.base.take()) {
            self.last = Some((c, base));
        }
        (self.waiting, self.press) = (false, None);
    }
    /// Where the handles stand, for tests.
    #[cfg(test)]
    pub fn ends(&self) -> [[f64; 3]; 3] {
        std::array::from_fn(|i| self.gizmos[i].at)
    }
    /// A box that is small on the screen has no room for more than the chosen handle.
    fn shows(&self, g: &Gizmo) -> bool {
        !g.folded || g.apart(self.gizmos[0].at, self.gizmos[1].at) > 70.0
    }
    /// What the mouse points at: a block, or with `air` the empty place in front of it.
    fn spot(e: &Pointer, air: bool, free: bool, cx: &Cx<'_>) -> Option<Spot> {
        let pos = match e.hit {
            Some(h) if air => std::array::from_fn(|i| h.pos[i] + h.face[i]),
            Some(h) => h.pos,
            // Into the sky, where nothing else says how far.
            None if air && free => std::array::from_fn(|i| (e.ray.from[i] + e.ray.dir[i] * SKY_CORNER).floor() as i32),
            None => return None,
        };
        Some(Self::named(pos, e.hit.filter(|_| air), cx))
    }
    fn named(pos: P, against: Option<Hit>, cx: &Cx<'_>) -> Spot {
        let state = cx.game.state(pos);
        Spot { pos, block: !cx.states.is(state, is::AIR), against }
    }
    /// A block is filled with blue. Air is an empty frame of dashes, and the side it lies
    /// against is blue. What it is called stands in the status bar.
    fn mark(spot: &Spot, out: &mut Overlay) {
        static ONE: std::sync::LazyLock<Region> = std::sync::LazyLock::new(|| {
            let mut one = Selection::default();
            one.insert([0; 3]);
            Region::of(&one, [61, 127, 217, 110])
        });
        let (min, max) = (spot.pos.map(|v| f64::from(v) - 0.01), spot.pos.map(|v| f64::from(v) + 1.01));
        if spot.block {
            out.regions.push(Region { at: spot.pos, ..ONE.clone() });
            out.cuboid(min, max, [255; 4], 2.5);
        } else {
            let from = out.lines.len();
            out.cuboid(min, max, [255; 4], 2.0);
            let whole: Vec<_> = out.lines.drain(from..).collect();
            const DASHES: usize = 5;
            for l in whole {
                let at = |k: usize| std::array::from_fn(|i| l.from[i] + (l.to[i] - l.from[i]) * k as f64 / (DASHES * 2 - 1) as f64);
                out.lines.extend((0..DASHES).map(|n| crate::api::Line { from: at(n * 2), to: at(n * 2 + 1), ..l }));
            }
            if let Some((h, axis)) = spot.against.and_then(|h| Some((h, h.face.iter().position(|f| *f != 0)?))) {
                // The side as a thin frame inside of the dashes.
                let (mut a, mut b) = (h.pos.map(|v| f64::from(v) + 0.1), h.pos.map(|v| f64::from(v) + 0.9));
                let level = f64::from(h.pos[axis]) + if h.face[axis] > 0 { 1.02 } else { -0.02 };
                (a[axis], b[axis]) = (level, level);
                out.cuboid(a, b, [61, 127, 217, 255], 3.0);
            }
        }
    }
    fn drop_box(&mut self, cx: &mut Cx<'_>) {
        if let Some((base, _)) = self.base.take() {
            cx.selection.join(base, Join::Replace);
        }
        (self.corners, self.waiting, self.press) = (None, false, None);
    }
    /// Something else has changed the selection: the box is part of it now.
    fn check(&mut self, cx: &Cx<'_>) {
        if self.base.as_ref().is_some_and(|b| b.1 != cx.selection.revision) {
            self.confirm();
        }
    }
}
impl Tool for BoxSelect {
    fn id(&self) -> &'static str {
        "box_select"
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Marks a box of blocks to fill, copy or work on. Drag from corner to corner, or click the two corners.", verb: "Select", hands: &[("use", "Drag a box, or click two corners"), ("alt", "Hold for the air beside a block"), ("mouse_left", "Pull an arrow or a white square to change the box")] }
    }
    fn name(&self) -> &'static str {
        "Box select"
    }
    fn key(&self) -> Option<Key> {
        Some(Key::B)
    }
    fn settings(&self) -> Value {
        json!({ "join": self.join as u8, "air": self.air, "takes": self.takes as u8 })
    }
    fn set_settings(&mut self, v: &Value) {
        self.join = [Join::Replace, Join::Add, Join::Subtract, Join::Intersect][v["join"].as_u64().unwrap_or(1).min(3) as usize];
        self.air = v["air"].as_bool().unwrap_or(false);
        self.takes = [Takes::All, Takes::Blocks, Takes::Air][v["takes"].as_u64().unwrap_or(0).min(2) as usize];
    }
    #[cfg(test)]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn clicks(&self) -> bool {
        // An open box is not lost to a click beside its arrows.
        self.corners.is_none() || self.waiting
    }
    fn pressed(&mut self, key: Key, m: Modifiers, cx: &mut Cx<'_>) -> bool {
        self.check(cx);
        let open = self.base.is_some() && !self.waiting;
        match key {
            Key::Enter if open => self.confirm(),
            Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight | Key::PageUp | Key::PageDown if !self.waiting => return self.step(key, m, cx),
            Key::Delete | Key::Backspace if open && m == Modifiers::NONE => {
                // The box is selected already: the key deletes its blocks.
                self.confirm();
                return false;
            }
            _ => return false,
        }
        true
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        self.check(cx);
        let before = (self.join, self.takes);
        form::pick(ui, "Corners", &mut self.air, &[(false, "On blocks"), (true, "In the air")]);
        form::pick(ui, "Takes", &mut self.takes, &[(Takes::All, "Everything"), (Takes::Blocks, "Blocks"), (Takes::Air, "Air")]);
        joins(ui, &mut self.join);
        form::note(ui, if self.air { "Hold Alt to take the block instead of the air." } else { "Hold Alt to take the air beside a block." });
        if self.corners.is_some() || !cx.selection.is_empty() {
            form::note(ui, "Arrow keys change its size, Page Up and Down its height. Shift takes the other side, Ctrl moves it.");
        }
        let mut changed = before != (self.join, self.takes);
        if let Some(c) = &mut self.corners {
            let mut b = Bounds::of(c[0], c[1]);
            let (old, mut size) = (b, b.size());
            form::numbers(ui, "Position", &mut b.min, -30_000_000..=30_000_000, 0.2);
            form::numbers(ui, "Size", &mut size, 1..=4096, 0.2);
            b.max = std::array::from_fn(|i| b.min[i].saturating_add(size[i].max(1) - 1));
            if b != old {
                *c = [b.min, b.max];
                changed = true;
            }
            if form::primary(ui, true, "Select", "confirm").clicked() {
                self.confirm();
            }
        } else {
            ui.add_enabled_ui(self.last.is_some(), |ui| {
                if ui.button("Change last box").hint("Opens the box selected last again").clicked()
                    && let Some((c, base)) = self.last.take()
                {
                    (self.corners, self.base) = (Some(c), Some((base, 0)));
                    changed = true;
                }
            });
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let size = egui::vec2(((form::room(ui) - 4.0) / 2.0).floor(), crate::editor::theme::TALL);
            for (i, name) in ["Corner 1 here", "Corner 2 here"].into_iter().enumerate() {
                if ui.add_sized(size, egui::Button::new(name)).hint("Puts this corner where the player stands.").clicked()
                    && let Some(p) = cx.game.host().camera().map(|c| c.position.map(|v| v.floor() as i32))
                {
                    self.corners.get_or_insert([p, p])[i] = p;
                    changed = true;
                }
            }
        });
        if changed && self.corners.is_some() && !self.waiting {
            self.place();
            self.update(cx);
        }
        if !cx.selection.is_empty() {
            ui.separator();
            super::popup::actions(ui, cx);
        }
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        self.check(cx);
        // Alt is for the other way, for once.
        self.over = Self::spot(&e, self.air != e.modifiers.alt, self.press.is_none() && !self.waiting, cx);
        // The gizmos of an open box first: the middle one moves both corners.
        if self.base.is_some() && !self.waiting && self.press.is_none() {
            // The nearest to the mouse, of all their parts.
            let near = |g: &Gizmo| if self.shows(g) { g.near(&e) } else { None };
            let nearest = self.gizmos.iter().enumerate().filter_map(|(i, g)| Some((i, near(g)?))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|n| n.0);
            let at = self.gizmos.iter().position(Gizmo::held).or(nearest);
            self.gizmos.iter_mut().enumerate().filter(|(i, _)| Some(*i) != at).for_each(|(_, g)| g.leave());
            if let Some(i) = at {
                let old = self.gizmos[i].at;
                let took = self.gizmos[i].pointer(&e);
                if took && e.phase == Phase::Press {
                    self.chosen = i;
                }
                if e.phase == Phase::Hover {
                    return;
                }
                let by: P = std::array::from_fn(|k| (self.gizmos[i].at[k] - old[k]).round() as i32);
                if by != [0; 3] {
                    if let Some(c) = &mut self.corners {
                        c.iter_mut().enumerate().filter(|(n, _)| i == 2 || *n == i).for_each(|(_, c)| (0..3).for_each(|k| c[k] += by[k]));
                    }
                    self.update(cx);
                }
                self.place();
                if took {
                    return;
                }
            }
        }
        if self.over.is_none() && let Some((a, _)) = self.press.or(self.corners.filter(|_| self.waiting).map(|c| (c[0], false))) {
            self.over = e.ray.at_height(a[1], PLANE_REACH).map(|p| Self::named(p, None, cx));
        }
        let over = self.over.as_ref().map(|o| o.pos);
        let far = |_: P| over;
        match e.phase {
            Phase::Press => {
                if let (true, Some([a, _])) = (self.waiting, self.corners) {
                    self.press = Some((a, true));
                    self.corners = Some([a, far(a).unwrap_or(a)]);
                } else {
                    self.confirm();
                    self.first = self.over.clone();
                    self.press = over.map(|p| (p, false));
                    self.corners = over.map(|p| [p, p]);
                }
            }
            Phase::Drag => {
                if let Some((a, moved)) = self.press
                    && let Some(b) = far(a)
                {
                    self.press = Some((a, moved || b != a));
                    self.corners = Some([a, b]);
                }
            }
            Phase::Release => match self.press.take() {
                Some((_, true)) => {
                    self.waiting = false;
                    self.gizmos = std::array::from_fn(|_| Gizmo::full([0.0; 3], false, false));
                    self.chosen = 1;
                    self.place();
                    self.update(cx);
                }
                // A click: the other corner comes with the next one.
                Some(_) => self.waiting = true,
                None => {}
            },
            Phase::Cancel => self.drop_box(cx),
            Phase::Hover => {
                if let (true, Some([a, _])) = (self.waiting, self.corners) {
                    self.corners = Some([a, far(a).unwrap_or(a)]);
                }
            }
        }
    }
    fn draw(&self, out: &mut Overlay) {
        if let Some(b) = self.bounds() {
            out.measured = Some((b, true));
            if self.press.is_some() || self.waiting {
                self.first.iter().for_each(|s| Self::mark(s, out));
                self.over.iter().for_each(|s| Self::mark(s, out));
            }
            if self.press.is_none() && !self.waiting {
                // One in the hand is alone.
                let held = self.gizmos.iter().any(Gizmo::held);
                self.gizmos.iter().filter(|g| self.shows(g) && (g.held() || !held)).for_each(|g| g.draw(out));
            }
        } else if let Some(s) = &self.over {
            Self::mark(s, out);
        }
    }
}
/// `24+6`: numbers with + - * and /, left to right with * and / first.
fn sum(text: &str) -> Option<f64> {
    let t = text.replace(' ', "");
    let cut = |ops: [char; 2]| t.char_indices().rev().find(|&(i, c)| ops.contains(&c) && i > 0 && !t[..i].ends_with(['+', '-', '*', '/']));
    if let Some((i, c)) = cut(['+', '-']).or_else(|| cut(['*', '/'])) {
        let (a, b) = (sum(&t[..i])?, sum(&t[i + 1..])?);
        return Some(match c {
            '+' => a + b,
            '-' => a - b,
            '*' => a * b,
            _ => a / b,
        })
        .filter(|v| v.is_finite());
    }
    t.parse().ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn fields_do_sums() {
        let s = |t| super::sum(t);
        assert_eq!((s("24+6"), s("10-2*3"), s("-4 + -3"), s("8/2/2"), s("a")), (Some(30.0), Some(4.0), Some(-7.0), Some(2.0), None));
    }
    #[test]
    fn a_new_box_lets_the_old_selection_go() {
        assert!(super::BoxSelect::default().join == crate::world::mask::Join::Replace);
    }
}
