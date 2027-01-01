//! What is chosen, and how the mouse and keys change it.
use super::{Kind, Seen, number, snbt, tell, uuid_tag, uuid_text};
use crate::api::{Cx, Hit, Line, Overlay, Phase, Pointer, Ray};
use crate::editor::say;
use crate::gizmo::{Change, Gizmo};
use crate::tuning::entities as t;
use crate::world::edit::{Edit, EntityEdit};
use crate::world::nbt::{Compound, Tag};
use glam::{DQuat, DVec3};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Hands {
    pub chosen: Vec<u128>,
    /// Arrows and rings along the entity's own axes.
    pub local: bool,
    pub options: Options,
    gizmo: Option<Gizmo>,
    /// The gizmo's axes in the world, kept through a drag.
    frame: DQuat,
    live: Option<Live>,
    /// Edits waiting for the history to be free.
    waiting: Vec<Edit>,
    copied: Vec<Seen>,
    over: Option<u128>,
    /// The mouse went down on a chosen one: without a move it opens its window.
    clicked: Option<u128>,
    /// Where the mouse points.
    hit: Option<Hit>,
    from: [f64; 3],
    /// In normal play the user's own ranges count.
    play: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Options {
    pub displays: bool,
    pub markers: bool,
    pub interactions: bool,
    /// How far off they can be taken: displays, the others.
    pub reach: [f64; 2],
}
impl Default for Options {
    fn default() -> Self {
        Self { displays: true, markers: true, interactions: true, reach: t::EDITOR_REACH }
    }
}
/// A change shown as it goes, not in the history yet.
struct Live {
    name: &'static str,
    before: Vec<Seen>,
    now: Vec<Seen>,
    touched: Instant,
    held: bool,
    /// In the history; stays until the server's answer shows the same.
    kept: bool,
    line: u64,
}

static HANDS: Mutex<Option<Hands>> = Mutex::new(None);
pub fn with<T>(f: impl FnOnce(&mut Hands) -> T) -> T {
    let mut h = HANDS.lock().unwrap_or_else(|e| e.into_inner());
    f(h.get_or_insert_default())
}

fn data(nbt: &Compound) -> Vec<u8> {
    nbt.network()
}
fn add(s: &Seen) -> EntityEdit {
    EntityEdit::Add { at: s.at, nbt: data(&s.nbt) }
}
fn remove(s: &Seen) -> EntityEdit {
    EntityEdit::Remove { at: s.at, uuid: s.uuid }
}
fn edit(name: &str, entities: Vec<EntityEdit>) -> Edit {
    Edit { name: name.into(), entities, ..Default::default() }
}

impl Hands {
    fn reach(&self) -> [f64; 2] {
        if self.play { t::REACH } else { self.options.reach }
    }
    fn shows(&self, s: &Seen) -> bool {
        let (o, [near, far]) = (&self.options, self.reach());
        let (on, reach) = match s.kind {
            Kind::Marker => (o.markers, far),
            Kind::Interaction => (o.interactions, far),
            _ => (o.displays, near),
        };
        on && DVec3::from(s.at).distance(self.from.into()) <= reach
    }
    /// All near the camera, with what is being changed as it will be.
    pub fn seen(&self) -> Vec<Seen> {
        let mut all = super::desk(|d| d.seen.clone());
        if let Some(l) = &self.live {
            for n in &l.now {
                match all.iter_mut().find(|s| s.uuid == n.uuid) {
                    Some(s) => s.clone_from(n),
                    None => all.push(n.clone()),
                }
            }
        }
        all
    }
    pub fn picked(&self) -> Vec<Seen> {
        let all = self.seen();
        self.chosen.iter().filter_map(|c| all.iter().find(|s| s.uuid == *c)).cloned().collect()
    }
    /// Once a frame, with the editor open or not. `look`: the entities are shown at all.
    pub fn frame(&mut self, cx: &mut Cx<'_>, from: [f64; 3], look: bool, play: bool) {
        (self.from, self.play) = (from, play);
        let now = Instant::now();
        super::desk(|d| {
            // What was given in must still be run.
            if look || self.live.is_some() || d.given > d.run {
                let reach = self.reach()[0].max(self.reach()[1]) + 8.0;
                d.want = Some(super::Want { dimension: cx.dimension.to_owned(), from, reach, when: now });
            }
        });
        if !cx.history.busy && !self.waiting.is_empty() {
            let e = self.waiting.remove(0);
            cx.history.run(e, cx.dimension);
        }
        if let Some(l) = &self.live {
            let rests = !l.held && l.touched.elapsed() > Duration::from_millis(t::REST_MS);
            if !l.kept && rests && !cx.history.busy {
                self.keep(cx);
            }
        }
        if self.live.as_ref().is_some_and(|l| l.kept && super::desk(|d| d.upto) >= l.line) {
            self.live = None;
        }
        self.place();
    }
    /// The change so far becomes a step of the history.
    pub fn keep(&mut self, cx: &mut Cx<'_>) {
        if let Some(l) = self.live.as_mut().filter(|l| !l.kept) {
            l.kept = true;
            let changed: Vec<(&Seen, &Seen)> = l.before.iter().zip(&l.now).filter(|(a, b)| a != b).collect();
            if !changed.is_empty() {
                let undo = changed.iter().map(|(_, n)| remove(n)).chain(changed.iter().map(|(b, _)| add(b))).collect();
                cx.history.did(edit(l.name, undo), cx.dimension);
            }
        }
    }
    /// Changes the chosen ones at once. Changes of one name shortly after each other are one step.
    pub fn touch(&mut self, cx: &mut Cx<'_>, name: &'static str, held: bool, f: impl Fn(&mut Seen)) {
        if self.live.as_ref().is_some_and(|l| l.kept || l.name != name || l.now.len() != self.chosen.len()) {
            self.keep(cx);
            // The new one goes on from what this one shows.
            let now = self.picked();
            self.live = Some(Live { name, before: now.clone(), now, touched: Instant::now(), held, kept: false, line: 0 });
        }
        if self.live.is_none() {
            let now = self.picked();
            self.live = Some(Live { name, before: now.clone(), now, touched: Instant::now(), held, kept: false, line: 0 });
        }
        let Some(l) = &mut self.live else { return };
        l.touched = Instant::now();
        l.held = held;
        for s in &mut l.now {
            let old = s.clone();
            f(s);
            let new = Compound(s.nbt.0.iter().filter(|(k, v)| old.nbt.get(k) != Some(v)).cloned().collect());
            if !new.0.is_empty() {
                tell(format!("data merge entity {} {}", uuid_text(s.uuid), snbt::write(&new)));
            }
        }
        l.line = super::desk(|d| d.given);
    }
    /// The same data with parts left out cannot be merged: the entity is made anew.
    pub fn swap(&mut self, cx: &mut Cx<'_>, name: &str, all: Vec<(Seen, Seen)>) {
        self.keep(cx);
        self.live = None;
        self.waiting.push(edit(name, all.iter().map(|(a, _)| remove(a)).chain(all.iter().map(|(_, b)| add(b))).collect()));
    }
    pub fn add(&mut self, cx: &mut Cx<'_>, name: &str, all: Vec<Seen>) {
        self.keep(cx);
        self.chosen = all.iter().map(|s| s.uuid).collect();
        self.waiting.push(edit(name, all.iter().map(add).collect()));
    }
    pub fn remove(&mut self, cx: &mut Cx<'_>) {
        self.keep(cx);
        let all = self.picked();
        self.live = None;
        self.chosen.clear();
        if !all.is_empty() {
            self.waiting.push(edit("Remove entity", all.iter().map(remove).collect()));
        }
    }
    /// Chosen with the rest of its group.
    pub fn choose(&mut self, uuid: u128, more: bool) {
        let all = self.seen();
        let group = all.iter().find(|s| s.uuid == uuid).and_then(group);
        let new: Vec<u128> = all.iter().filter(|s| s.uuid == uuid || group.is_some() && self::group(s) == group).map(|s| s.uuid).collect();
        if !more {
            self.chosen = new;
        } else if self.chosen.contains(&uuid) {
            self.chosen.retain(|c| !new.contains(c));
        } else {
            self.chosen.extend(new);
        }
    }
    /// All displays within `range` of the chosen ones move together from now on.
    pub fn group(&mut self, cx: &mut Cx<'_>, range: f64) {
        let chosen = self.picked();
        let near = |s: &Seen| chosen.iter().any(|c| DVec3::from(c.at).distance(s.at.into()) <= range);
        self.chosen = self.seen().iter().filter(|s| s.kind.display() && near(s)).map(|s| s.uuid).collect();
        let tag = format!("{GROUP}{:08x}", number() as u32);
        self.touch(cx, "Group", false, |s| tagged(s, Some(&tag)));
        say(format!("{} entities in the group", self.chosen.len()));
    }
    pub fn ungroup(&mut self, cx: &mut Cx<'_>) {
        self.touch(cx, "Ungroup", false, |s| tagged(s, None));
    }
    /// Copies with numbers of their own, moved by `by`.
    pub fn copies(all: &[Seen], by: DVec3) -> Vec<Seen> {
        let tag = format!("{GROUP}{:08x}", number() as u32);
        let new = |s: &Seen| {
            let mut n = s.clone();
            n.uuid = number();
            n.nbt.put("UUID", uuid_tag(n.uuid));
            n.put((DVec3::from(s.at) + by).to_array());
            if group(s).is_some() {
                tagged(&mut n, Some(&tag));
            }
            n
        };
        all.iter().map(new).collect()
    }
    pub fn duplicate(&mut self, cx: &mut Cx<'_>) {
        let new = Self::copies(&self.picked(), DVec3::ZERO);
        self.add(cx, "Duplicate entity", new);
        say("Duplicated, in the same place");
    }
    pub fn copy(&mut self) -> bool {
        let all = self.picked();
        if !all.is_empty() {
            say(format!("{} entities copied", all.len()));
            self.copied = all;
            return true;
        }
        false
    }
    pub fn paste(&mut self, cx: &mut Cx<'_>) -> bool {
        let (Some(first), Some(hit)) = (self.copied.first(), self.hit) else { return false };
        let by = onto(first.at, &hit);
        let new = Self::copies(&self.copied, by);
        self.add(cx, "Paste entity", new);
        true
    }
    pub fn nudge(&mut self, cx: &mut Cx<'_>, by: DVec3) {
        self.touch(cx, "Move entity", false, |s| s.put((DVec3::from(s.at) + by).to_array()));
    }
    /// The chosen ones to the block under the mouse.
    pub fn bring(&mut self, cx: &mut Cx<'_>, hit: &Hit) {
        if let Some(first) = self.picked().first() {
            let by = onto(first.at, hit);
            self.nudge(cx, by);
        }
    }

    // ---- the mouse ----

    /// The gizmo stands in the middle of the chosen ones.
    fn place(&mut self) {
        let all = self.picked();
        if all.is_empty() {
            self.gizmo = None;
            return;
        }
        let (turns, scales) = (all.iter().any(|s| s.kind.display()), all.iter().all(|s| s.kind != Kind::Marker));
        let g = self.gizmo.get_or_insert_with(|| Gizmo::full([0.0; 3], turns, scales));
        (g.turns, g.scales) = (turns, scales);
        if !g.held() {
            g.at = (all.iter().map(|s| DVec3::from(s.at)).sum::<DVec3>() / all.len() as f64).to_array();
            self.frame = if self.local { all[0].axes() } else { DQuat::IDENTITY };
        }
    }
    fn under(&self, ray: &Ray) -> Option<u128> {
        let (from, dir) = (DVec3::from(ray.from), DVec3::from(ray.dir));
        let near = |s: &Seen| {
            let to = DVec3::from(s.at) - from;
            let along = to.dot(dir);
            (along > 0.0 && (to - dir * along).length() < node(to.length()) * 1.4).then_some(along)
        };
        self.seen().iter().filter(|s| self.shows(s)).filter_map(|s| Some((near(s)?, s.uuid))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
    }
    /// The mouse on the gizmo: true while it holds a part.
    fn drag(&mut self, e: &Pointer, cx: &mut Cx<'_>) -> bool {
        let Some(mut g) = self.gizmo.take() else { return false };
        let (at, q) = (DVec3::from(g.at), self.frame);
        g.turned = q;
        g.grid = if e.modifiers.command { 1.0 } else if e.modifiers.alt { 0.0 } else { t::STEP };
        g.step = if e.modifiers.command { 15.0 } else { t::TURN };
        let held = g.pointer(e);
        let by = DVec3::from(g.at) - at;
        let change = g.change();
        self.gizmo = Some(g);
        if by != DVec3::ZERO {
            self.touch(cx, "Move entity", true, |s| s.put((DVec3::from(s.at) + by).to_array()));
        }
        match change {
            Some(Change::Turn(i, deg)) => {
                let mut axis = DVec3::ZERO;
                axis[i] = 1.0;
                let by = DQuat::from_axis_angle(q * axis, deg.to_radians());
                self.touch(cx, "Turn entity", true, |s| {
                    s.put((at + by * (DVec3::from(s.at) - at)).to_array());
                    s.turn(by);
                });
            }
            Some(Change::Scale(i, more)) => {
                let all = self.picked();
                let Some(first) = all.first().map(Seen::size) else { return held };
                let to = (first[i] + more).max(t::STEP);
                if all.len() > 1 || e.modifiers.command {
                    let k = to / first[i].max(1e-6);
                    self.touch(cx, "Scale entity", true, |s| {
                        s.put((at + (DVec3::from(s.at) - at) * k).to_array());
                        s.resize(s.size() * k);
                    });
                } else {
                    self.touch(cx, "Scale entity", true, |s| {
                        let mut size = s.size();
                        size[i] = to;
                        s.resize(size);
                    });
                }
            }
            None => {}
        }
        held
    }
    fn let_go(&mut self) {
        if let Some(l) = &mut self.live {
            l.held = false;
            // No more to come: the next frame keeps it.
            l.touched = Instant::now().checked_sub(Duration::from_millis(t::REST_MS)).unwrap_or(l.touched);
        }
    }
    pub fn hover(&mut self, e: &Pointer, cx: &mut Cx<'_>) {
        self.hit = e.hit;
        self.over = self.under(&e.ray);
        if self.over.is_some() {
            crate::gizmo::find();
        }
        self.drag(e, cx);
    }
    /// A button that takes parts and nodes; false when nothing was under it.
    pub fn take(&mut self, e: &Pointer, cx: &mut Cx<'_>) -> bool {
        self.hit = e.hit;
        match e.phase {
            Phase::Hover => self.hover(e, cx),
            Phase::Press => {
                let node = self.under(&e.ray);
                self.clicked = node.filter(|n| self.chosen.contains(n));
                if self.drag(e, cx) {
                    return true;
                }
                if let Some(n) = node {
                    self.clicked = None;
                    self.choose(n, e.modifiers.shift || e.modifiers.command);
                    return true;
                }
                return false;
            }
            Phase::Drag => {
                self.drag(e, cx);
                if self.live.as_ref().is_some_and(|l| l.held) {
                    self.clicked = None;
                }
            }
            Phase::Release | Phase::Cancel => {
                self.drag(e, cx);
                self.let_go();
            }
        }
        true
    }
    /// A click on a chosen node that moved nothing.
    pub fn asked(&mut self) -> bool {
        self.clicked.take().is_some()
    }
    /// The other button: opens a node's window (true), or brings the chosen ones to the block.
    pub fn other(&mut self, e: &Pointer, cx: &mut Cx<'_>) -> Option<bool> {
        if let Some(n) = self.under(&e.ray) {
            if !self.chosen.contains(&n) {
                self.choose(n, false);
            }
            return Some(true);
        }
        let hit = e.hit.filter(|_| !self.chosen.is_empty())?;
        self.bring(cx, &hit);
        Some(false)
    }
    pub fn holds(&self) -> bool {
        self.gizmo.as_ref().is_some_and(Gizmo::held)
    }
    pub fn on_gizmo(&self) -> bool {
        self.gizmo.as_ref().is_some_and(Gizmo::over)
    }
    pub fn eye(&self) -> [f64; 3] {
        self.from
    }
    pub fn node(&self) -> Option<u128> {
        self.over
    }
    pub fn draw(&self, out: &mut Overlay) {
        for s in self.seen().iter().filter(|s| self.shows(s)) {
            let (at, on) = (DVec3::from(s.at), self.chosen.contains(&s.uuid));
            let rgb = match s.kind {
                Kind::Marker => [255, 200, 60],
                Kind::Interaction => [240, 110, 230],
                _ => [90, 220, 240],
            };
            let rgb = if on { [255; 3] } else { rgb };
            let r = node(at.distance(self.from.into()));
            let wide = if self.over == Some(s.uuid) { 5.0 } else { 3.0 };
            // An octahedron.
            let tip = |i: usize| {
                let mut v = at;
                v[i / 2] += if i % 2 == 0 { r } else { -r };
                v.to_array()
            };
            for (a, b) in (0..6).flat_map(|a| (a + 1..6).map(move |b| (a, b))).filter(|(a, b)| a / 2 != b / 2) {
                out.lines.push(Line { from: tip(a), to: tip(b), rgba: [rgb[0], rgb[1], rgb[2], 255], width: wide });
            }
            if (on || matches!(s.kind, Kind::Marker | Kind::Interaction)) && let Some(c) = s.corners() {
                for (a, b) in (0..8usize).flat_map(|a| [1, 2, 4].map(|b| (a, a | b))).filter(|(a, b)| a != b) {
                    out.lines.push(Line { from: c[a].to_array(), to: c[b].to_array(), rgba: [rgb[0], rgb[1], rgb[2], if on { 220 } else { 140 }], width: 2.0 });
                }
            }
        }
        if let Some(g) = &self.gizmo {
            g.draw(out);
        }
    }
}
/// A node's size, as large on the screen however far.
fn node(far: f64) -> f64 {
    (far * t::NODE).max(0.05)
}
/// The way from `at` to the same place in the free block at `hit`.
fn onto(at: [f64; 3], hit: &Hit) -> DVec3 {
    DVec3::from_array(std::array::from_fn(|i| f64::from(hit.pos[i] + hit.face[i]) - at[i].floor()))
}
const GROUP: &str = "buildedit_group_";
fn group(s: &Seen) -> Option<String> {
    s.nbt.list("Tags")?.iter().filter_map(Tag::text).find(|t| t.starts_with(GROUP)).map(str::to_owned)
}
fn tagged(s: &mut Seen, tag: Option<&str>) {
    let mut all: Vec<Tag> = s.nbt.list("Tags").unwrap_or_default().iter().filter(|t| !t.text().is_some_and(|t| t.starts_with(GROUP))).cloned().collect();
    all.extend(tag.map(|t| Tag::Text(t.into())));
    s.nbt.put("Tags", Tag::List(all));
}
