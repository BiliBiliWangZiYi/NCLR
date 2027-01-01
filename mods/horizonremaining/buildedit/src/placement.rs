//! Blocks held over the world before they are placed: paste, moved selections, shapes, text,
//! blueprints. Any tool puts one into [`crate::api::Cx::placement`]; the editor hands it the mouse
//! ([`pointer`]), its keys ([`pressed`]) and draws it ([`draw`]). Enter or Ctrl+V places it.
use crate::editor::form::Hint;
use crate::editor::{form, theme};
use crate::api::{Cx, Hit, Overlay, Panel, Pointer, Region};
use crate::gizmo::{Change, Gizmo};
use crate::repeat::{Copies, Repeat};
use crate::tuning::{GHOST_OPACITY, SMALL_CLIP};
use crate::world::blocks::Reader;
use crate::world::clip::{Clip, Resample};
use crate::world::edit::{Builder, Edit, EntityEdit};
use crate::world::history::{Answer, Fate, Job, answer, send};
use crate::world::mask::{Join, Selection};
use crate::world::nbt::{Compound, Tag};
use crate::world::states::{States, is};
use crate::world::turn::Turn;
use crate::world::{AIR, Bounds, P, S, block_at, index_in, section_of};
use egui::{Key, Modifiers};
use glam::{DMat3, DQuat, DVec3, EulerRot};
use std::sync::{Arc, Mutex};

/// How the blocks are turned, before scaling in their own axes and mirroring.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Form {
    /// Degrees round x, y, z; y last.
    pub angles: [f64; 3],
    pub scale: [f64; 3],
    pub flip: [bool; 3],
    pub how: Resample,
}
impl Default for Form {
    fn default() -> Self {
        Self { angles: [0.0; 3], scale: [1.0; 3], flip: [false; 3], how: Resample::Nearest }
    }
}
impl Form {
    fn rotation(&self) -> DQuat {
        let [x, y, z] = self.angles.map(f64::to_radians);
        DQuat::from_euler(EulerRot::YXZ, y, x, z)
    }
    pub fn matrix(&self) -> DMat3 {
        let s: [f64; 3] = std::array::from_fn(|i| self.scale[i] * if self.flip[i] { -1.0 } else { 1.0 });
        DMat3::from_quat(self.rotation()) * DMat3::from_diagonal(DVec3::from_array(s))
    }
    /// Turned further about a world axis.
    fn turn(&mut self, axis: usize, degrees: f64) {
        self.set(DQuat::from_axis_angle(DVec3::AXES[axis], degrees.to_radians()) * self.rotation());
    }
    /// Turned further about an axis of its own.
    fn turn_own(&mut self, axis: usize, degrees: f64) {
        self.set(self.rotation() * DQuat::from_axis_angle(DVec3::AXES[axis], degrees.to_radians()));
    }
    fn set(&mut self, rotation: DQuat) {
        let (y, x, z) = rotation.to_euler(EulerRot::YXZ);
        self.angles = [x, y, z].map(|v| (v.to_degrees() * 1e4).round() / 1e4 + 0.0);
    }
    /// Only quarter turns and mirrors.
    fn exact(&self) -> Option<Turn> {
        let whole = self.scale == [1.0; 3] && self.angles.iter().all(|a| (a / 90.0 - (a / 90.0).round()).abs() < 1e-6);
        whole.then(|| Turn::nearest(self.matrix()))
    }
    fn apply(&self, clip: &Clip, states: &States) -> Clip {
        match self.exact() {
            Some(t) => clip.turned(t, states),
            None => clip.formed(self.matrix(), self.how, states),
        }
    }
}

/// What is asked of every placement; kept while the game runs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Options {
    /// Only where there is air.
    pub keep_existing: bool,
    /// Slabs, snow, fences and water join what is there.
    pub merge: bool,
    pub air: bool,
    pub entities: bool,
    /// The biomes that were copied, where blocks go down.
    pub biomes: bool,
    /// Only where the tool mask lets it.
    pub mask: bool,
    /// Rings turn by any angle, not only by quarters.
    pub unlock: bool,
    /// The gizmo's axes turn with the blocks.
    pub local: bool,
}
pub static OPTIONS: Mutex<Options> = Mutex::new(Options { keep_existing: false, merge: false, air: true, entities: true, biomes: true, mask: false, unlock: false, local: false });
fn options() -> Options {
    *OPTIONS.lock().unwrap_or_else(|e| e.into_inner())
}

/// What copied blocks are for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Take {
    Clipboard,
    /// Held over the world; placing them takes the old ones away.
    Cut,
    Duplicate,
    /// For the builder tools of normal play (package E): [`builder_copy`] has it.
    Builder,
    /// For a file or a window: [`FETCHED`] gets them.
    Fetch,
}
/// What [`Take::Fetch`] asked for, and the place of its corner; whoever asked takes it.
pub static FETCHED: Mutex<Option<(Arc<Clip>, P)>> = Mutex::new(None);
pub struct Copying {
    pub air: bool,
    pub entities: bool,
    pub biomes: bool,
    asked: Vec<(Take, Selection)>,
}
pub static COPYING: Mutex<Copying> = Mutex::new(Copying { air: false, entities: true, biomes: false, asked: Vec::new() });
/// Copies the selection for `what`; [`copied`] gets the blocks from the server.
pub fn take(cx: &mut Cx<'_>, what: Take, air: bool) {
    let Some(b) = cx.selection.bounds() else { return };
    if !crate::world::history::own_world() {
        return crate::editor::say(crate::world::history::NOT_OWN);
    }
    let mut c = COPYING.lock().unwrap_or_else(|e| e.into_inner());
    c.asked.push((what, cx.selection.clone()));
    // A cut or doubled selection holds its air too only if the player wants it so.
    send(Job::Copy { at: cx.selection.clone(), origin: b.min, air: air || c.air, entities: c.entities, biomes: c.biomes, dimension: cx.dimension.into() });
}
/// How a clip that is held is put down.
pub fn hint() -> String {
    let key = |id: &str| crate::editor::keys::show(id);
    format!("Move it with the arrows. {} places it, {} cancels", key("confirm"), key("delete"))
}
/// The answer to [`take`]; copies nobody asked for here go to the clipboard: then true.
pub fn copied(mut clip: Clip, cx: &mut Cx<'_>) -> bool {
    if let Some(b) = &mut clip.biomes {
        b.names = cx.game.biomes().into();
    }
    let mut c = COPYING.lock().unwrap_or_else(|e| e.into_inner());
    let asked = (!c.asked.is_empty()).then(|| c.asked.remove(0));
    let clip = Arc::new(clip);
    if matches!(asked, Some((Take::Builder, _))) {
        *BUILDER.lock().unwrap_or_else(|e| e.into_inner()) = Some(clip);
        return false;
    }
    match asked.and_then(|(what, s)| Some((what, s.bounds()?.min, s))).filter(|a| a.0 != Take::Clipboard) {
        Some((Take::Fetch, at, _)) => {
            *FETCHED.lock().unwrap_or_else(|e| e.into_inner()) = Some((clip, at));
            false
        }
        Some((what, at, s)) => {
            let cut = what == Take::Cut;
            if cut && crate::editor::config::with(|c| c.cut_copies) {
                *cx.clipboard = Some(clip.clone());
            }
            *cx.placement = Some(Placement::new(if cut { "Move" } else { "Duplicate" }, clip, at, cut.then_some(s)));
            crate::editor::say(hint());
            false
        }
        None => {
            *cx.clipboard = Some(clip);
            true
        }
    }
}
static BUILDER: Mutex<Option<Arc<Clip>>> = Mutex::new(None);
/// The next copy sent is for a builder tool.
pub fn expect_builder() {
    COPYING.lock().unwrap_or_else(|e| e.into_inner()).asked.push((Take::Builder, Selection::default()));
}
pub fn builder_copy() -> Option<Arc<Clip>> {
    BUILDER.lock().unwrap_or_else(|e| e.into_inner()).take()
}
/// An entity's data for a new entity.
pub fn unnamed(nbt: &[u8]) -> Vec<u8> {
    let mut c = Compound::from_network(nbt).unwrap_or_default();
    nameless(&mut c);
    c.network()
}
/// The oldest copy asked for will not come.
pub fn not_copied() {
    let mut c = COPYING.lock().unwrap_or_else(|e| e.into_inner());
    if !c.asked.is_empty() {
        c.asked.remove(0);
    }
}
/// The world was left: answers still to come are no longer ours.
pub fn left_world() {
    COPYING.lock().unwrap_or_else(|e| e.into_inner()).asked.clear();
    forget_sent();
}

/// What was placed last, until it is known that it got into the world.
struct Sent {
    run: u64,
    dimension: String,
    what: Placement,
    /// It is still held ("Place and keep").
    keep: bool,
}
static SENT: Mutex<Option<Sent>> = Mutex::new(None);
/// Once a frame: what the world did not take (the selection or the mask let nothing through) is
/// held again instead of being lost.
pub fn frame(cx: &mut Cx<'_>) {
    way(|w| w.follow(cx.placement.as_ref()));
    let mut sent = SENT.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = sent.take_if(|s| cx.history.fate(s.run) != Fate::Going) else { return };
    if cx.history.fate(s.run) == Fate::Done || s.dimension != cx.dimension {
        return;
    }
    if s.what.clears.is_some() && cx.selection.is_empty() {
        cx.selection.join(s.what.clears.clone().unwrap_or_default(), Join::Replace);
    }
    match cx.placement {
        Some(held) if s.keep => held.clears = s.what.clears,
        None if !s.keep => *cx.placement = Some(s.what),
        _ => {}
    }
}
/// Whoever placed it holds it himself (the builder tools of normal play).
pub fn forget_sent() {
    *SENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let mut w = WAY.lock().unwrap_or_else(|e| e.into_inner());
    *w = Way::default();
}

/// Where the held blocks have been, for undo and redo. Holding, moving and placing them are steps
/// of their own: undone, blocks that were placed are held again just as they were.
#[derive(Default)]
struct Way {
    /// The last one is where they are now, or were before the move that still goes on.
    back: Vec<Placement>,
    /// Undone moves, the next one last.
    ahead: Vec<Placement>,
    /// What was placed, by the run of the history that did it. `keep`: it was held on.
    placed: Vec<(u64, Vec<Placement>, bool)>,
}
static WAY: Mutex<Way> = Mutex::new(Way { back: Vec::new(), ahead: Vec::new(), placed: Vec::new() });
/// So many moves and placings are known.
const MOVES: usize = 100;
/// What undo or redo did here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    /// Something about the held blocks: the history stays as it is.
    Held,
    /// The history has to go a step.
    History,
}
impl Placement {
    /// Blocks copied from somewhere. Shapes and texts belong to their tools, which know their own way.
    fn walks(&self) -> bool {
        self.maker.is_none() && !self.selects
    }
    fn like(&self, o: &Self) -> bool {
        self.at == o.at && self.form == o.form && self.gizmo.at == o.gizmo.at && self.repeat == o.repeat && self.extend == o.extend && Arc::ptr_eq(&self.source, &o.source)
    }
    /// As it is, with nothing held by the mouse.
    fn still(&self) -> Self {
        let mut p = self.clone();
        p.gizmo.let_go();
        p.pressed = None;
        p
    }
}
impl Way {
    /// `now` is where the blocks are; one step for a whole drag.
    fn follow(&mut self, now: Option<&Placement>) {
        let Some(p) = now.filter(|p| p.walks()) else {
            self.back.clear();
            self.ahead.clear();
            return;
        };
        if self.back.last().is_none_or(|b| !Arc::ptr_eq(&b.source, &p.source)) {
            self.back.clear();
            self.ahead.clear();
        }
        if p.gizmo.held() || p.making.is_some() || self.back.last().is_some_and(|b| b.like(p)) {
            return;
        }
        self.back.push(p.still());
        self.ahead.clear();
        if self.back.len() > MOVES {
            self.back.remove(0);
        }
    }
    fn undo(&mut self, held: &mut Option<Placement>, depth: impl Fn(u64) -> Option<usize>) -> Went {
        let last = self.placed.iter().rposition(|p| depth(p.0) == Some(0));
        if held.as_ref().is_some_and(Placement::walks) {
            self.follow(held.as_ref());
            // Placed and held on, and not moved since: the blocks go first.
            if let Some(p) = last.map(|i| &self.placed[i]).filter(|p| p.2).and_then(|p| p.1.last())
                && self.back.last().is_some_and(|b| b.like(p))
            {
                // What it had taken away comes back too, and would go again.
                held.iter_mut().for_each(|h| h.clears.clone_from(&p.clears));
                return Went::History;
            }
            self.ahead.extend(self.back.pop());
            let before = self.back.last().map(|b| Placement { clears: held.as_ref().and_then(|h| h.clears.clone()), ..b.clone() });
            if before.is_none() {
                self.ahead.clear();
            }
            *held = before;
            return Went::Held;
        }
        if let Some(i) = last.filter(|i| held.is_none() && !self.placed[*i].2) {
            self.back.clone_from(&self.placed[i].1);
            self.ahead.clear();
            *held = self.back.last().cloned();
        }
        Went::History
    }
    fn redo(&mut self, held: &mut Option<Placement>, depth: impl Fn(u64) -> Option<usize>) -> Went {
        if held.as_ref().is_some_and(Placement::walks) {
            self.follow(held.as_ref());
            if let Some(p) = self.ahead.pop() {
                *held = Some(Placement { clears: held.as_ref().and_then(|h| h.clears.clone()), ..p.clone() });
                self.back.push(p);
                return Went::Held;
            }
            // Placed again: it is not held any more.
            if self.placed.iter().any(|p| !p.2 && depth(p.0) == Some(0) && p.1.last().zip(self.back.last()).is_some_and(|(a, b)| Arc::ptr_eq(&a.source, &b.source))) {
                *held = None;
            }
        }
        Went::History
    }
}
fn way<R>(f: impl FnOnce(&mut Way) -> R) -> R {
    f(&mut WAY.lock().unwrap_or_else(|e| e.into_inner()))
}
/// Undo (`back`) or redo for what is held, before the history.
pub fn step(cx: &mut Cx<'_>, back: bool) -> Went {
    if cx.history.busy {
        return Went::History;
    }
    let had = cx.placement.is_some();
    let depth = |run| cx.history.depth(run, back);
    let went = way(|w| if back { w.undo(cx.placement, depth) } else { w.redo(cx.placement, depth) });
    // What was cut or moved is selected again as it was when it was held.
    if !had && let Some(old) = cx.placement.as_ref().and_then(|p| p.clears.clone()) && cx.selection.is_empty() {
        cx.selection.join(old, Join::Replace);
    }
    went
}

type Made = Arc<Mutex<Option<(Form, Clip)>>>;
/// Blocks worked out anew for every turn and size (shapes, text) instead of taken from a copy:
/// `make` gets the matrix they stand in.
#[derive(Clone)]
pub struct Maker {
    pub make: Arc<dyn Fn(DMat3) -> Clip + Send + Sync>,
    /// Its size as it was, for the scale nodes.
    pub size: [i32; 3],
    /// Places looked at: many are left to a thread.
    pub work: f64,
    /// What it is made of, for the part that goes on down to the ground.
    pub lay: crate::api::Lay,
}
#[derive(Clone)]
pub struct Placement {
    /// As it will be placed, already turned.
    pub clip: Arc<Clip>,
    /// Its lowest corner.
    pub at: P,
    /// Blocks that go when it is placed (cut, moving a selection), one undo step with the rest.
    pub clears: Option<Selection>,
    pub name: String,
    pub form: Form,
    /// Only the selection moves, no blocks: placing it sets the selection.
    pub selects: bool,
    pub gizmo: Gizmo,
    /// As it was copied.
    source: Arc<Clip>,
    made: Form,
    making: Option<(Form, Made)>,
    outline: Option<(usize, Region)>,
    /// The size along the axis of a held knob when it was pressed.
    pressed: Option<f64>,
    maker: Option<Maker>,
    /// The maker is another one than what is shown came from.
    stale: bool,
    /// Its form is too large, and the player was told.
    refused: bool,
    /// Its lowest blocks go on down to the ground when it is placed.
    pub extend: bool,
    /// The gizmo stands at the middle of its foot instead of its own.
    foot: bool,
    pub repeat: Repeat,
    /// The copies for this repeat and clip.
    copies: Option<(Repeat, usize, Copies)>,
}
impl Placement {
    fn copies(&mut self, states: &States) -> Copies {
        let clip = Arc::as_ptr(&self.clip) as usize;
        if self.copies.as_ref().is_none_or(|c| c.0 != self.repeat || c.1 != clip) {
            self.copies = Some((self.repeat.clone(), clip, self.repeat.copies(&self.clip, states)));
        }
        self.copies.as_ref().map(|c| c.2.clone()).unwrap_or_default()
    }
    /// What `maker` makes, its middle at `middle`.
    pub fn made(name: &str, maker: Maker, middle: [f64; 3]) -> Self {
        let mut p = Self::new(name, Arc::new(Clip { size: [1; 3], ..Default::default() }), [0; 3], None);
        p.gizmo.at = middle;
        p.remake(maker);
        p
    }
    /// Another maker, the middle and the turn stay.
    pub fn remake(&mut self, maker: Maker) {
        self.source = Arc::new(Clip { size: maker.size, ..Default::default() });
        (self.maker, self.stale) = (Some(maker), true);
    }
    pub fn is_made(&self) -> bool {
        self.maker.is_some()
    }
    /// The middle goes to this point.
    pub fn move_to(&mut self, middle: [f64; 3]) {
        self.gizmo.at = (DVec3::from_array(middle) - self.lift()).to_array();
        self.settle();
    }
    pub fn new(name: &str, clip: Arc<Clip>, at: P, clears: Option<Selection>) -> Self {
        let mut p = Self { source: clip.clone(), clip, at, clears, name: name.into(), form: Form::default(), selects: false, gizmo: Gizmo::full([0.0; 3], true, true), made: Form::default(), making: None, outline: None, pressed: None, maker: None, stale: false, refused: false, extend: false, foot: false, repeat: Repeat::default(), copies: None };
        p.centre(at);
        p
    }
    /// Moves a selection without its blocks.
    pub fn of_selection(selection: &Selection) -> Option<Self> {
        let b = selection.bounds()?;
        let edit = Edit::fill("", selection, 1).moved(b.min.map(|v| -v));
        let clip = Clip { edit, size: b.size(), entities: vec![], biomes: None };
        Some(Self { selects: true, ..Self::new("Move selection", Arc::new(clip), b.min, None) })
    }
    fn half(&self) -> [f64; 3] {
        self.clip.size.map(|v| f64::from(v) / 2.0)
    }
    /// From the gizmo to the middle.
    fn lift(&self) -> DVec3 {
        if self.foot { self.made.matrix() * DVec3::Y * (f64::from(self.source.size[1]) / 2.0) } else { DVec3::ZERO }
    }
    /// The gizmo goes to the foot or back to the middle; the blocks stay.
    pub fn stand(&mut self, foot: bool) {
        if self.foot != foot {
            let middle = DVec3::from_array(self.gizmo.at) + self.lift();
            self.foot = foot;
            self.gizmo.at = (middle - self.lift()).to_array();
        }
    }
    /// The gizmo stands in the middle, or below it.
    fn centre(&mut self, at: P) {
        let half = self.half();
        self.at = at;
        let lift = self.lift();
        self.gizmo.at = std::array::from_fn(|i| f64::from(at[i]) + half[i] - lift[i]);
    }
    fn settle(&mut self) {
        let (half, lift) = (self.half(), self.lift());
        self.at = std::array::from_fn(|i| (self.gizmo.at[i] + lift[i] - half[i] + 0.25).floor() as i32);
    }
    /// Stands on the side of the block that was hit, its middle there.
    pub fn stand_on(&mut self, h: Hit) {
        let size = self.clip.size;
        self.centre(std::array::from_fn(|i| match h.face[i] {
            1 => h.pos[i] + 1,
            -1 => h.pos[i] - size[i],
            _ => h.pos[i] - (size[i] - 1) / 2,
        }));
    }
    pub fn nudge(&mut self, by: P) {
        self.centre(std::array::from_fn(|i| self.at[i] + by[i]));
    }
    /// Why the form asked for cannot be made.
    fn too_large(&self) -> Option<String> {
        crate::editor::too_large((0..3).map(|i| (f64::from(self.source.size[i]) * self.form.scale[i].abs()).max(1.0)).product(), crate::tuning::build::CELLS_MAX)
    }
    /// Takes a new form at once if that is quick, else when a thread has made it.
    pub fn update(&mut self, states: &Arc<States>) {
        if let Some((form, made)) = &self.making {
            let Some((f, clip)) = made.lock().unwrap_or_else(|e| e.into_inner()).take() else {
                if Arc::strong_count(made) == 1 {
                    // Its thread has failed.
                    (self.form, self.making) = (self.made, None);
                }
                return;
            };
            debug_assert!(*form == f);
            self.making = None;
            self.take(f, clip);
        }
        if self.form == self.made && !self.stale {
            self.refused = false;
            return;
        }
        if let Some(why) = self.too_large() {
            if !std::mem::replace(&mut self.refused, true) {
                crate::editor::say(why);
            }
            return;
        }
        (self.stale, self.refused) = (false, false);
        let grown: f64 = self.form.scale.iter().map(|v| v.abs()).product();
        let work = match &self.maker {
            Some(m) => m.work * grown,
            None => self.source.edit.blocks() as f64 * grown.max(1.0) * if self.form.how == Resample::Nearest { 1.0 } else { 30.0 },
        };
        let maker = self.maker.clone();
        let apply = move |form: Form, source: &Clip, states: &States| match &maker {
            Some(m) => (m.make)(form.matrix()),
            None => form.apply(source, states),
        };
        if work < SMALL_CLIP {
            let clip = apply(self.form, &self.source, states);
            self.take(self.form, clip);
            return;
        }
        let made = Made::default();
        let (to, form, source, states) = (made.clone(), self.form, self.source.clone(), states.clone());
        std::thread::spawn(move || {
            let clip = apply(form, &source, &states);
            *to.lock().unwrap_or_else(|e| e.into_inner()) = Some((form, clip));
        });
        self.making = Some((form, made));
    }
    fn take(&mut self, form: Form, clip: Clip) {
        self.made = form;
        self.clip = Arc::new(clip);
        self.settle();
    }
    fn selection(&self) -> Selection {
        let mut out = Selection::default();
        let edit = self.clip.at(self.at);
        edit.sections.into_iter().for_each(|s| out.put(s.at, s.mask));
        out
    }
    /// The edit without looking at what is there. [`confirm`] does more.
    pub fn edit(&self) -> Edit {
        let new = self.clip.at(self.at);
        let Some(old) = &self.clears else { return Edit { name: self.name.clone(), ..new } };
        let mut all = Builder::default();
        for s in Edit::fill("", old, AIR).sections.iter().chain(&new.sections) {
            s.mask.iter().for_each(|i| all.set(block_at(s.at, i), s.states.get(i)));
        }
        Edit { tiles: new.tiles, biomes: new.biomes, ..all.finish(&self.name) }
    }
}

/// Two blocks in one place, where that is a block; else the new one.
pub fn merged(states: &States, old: u32, new: u32) -> u32 {
    let (Some(a), Some(b)) = (states.states.get(old as usize), states.states.get(new as usize)) else { return new };
    if b.is & is::AIR != 0 {
        return old;
    }
    let wet = states.of(old).is_some_and(|b| b.id == "minecraft:water") || a.is & is::WATERLOGGED != 0;
    let mut out = new;
    if a.block == b.block {
        for (k, v) in &a.properties {
            let own = states.get(out, k).unwrap_or_default().to_owned();
            let to = match &**k {
                "type" if [&**v, &*own] == ["top", "bottom"] || [&**v, &*own] == ["bottom", "top"] => "double".to_owned(),
                "layers" => (v.parse::<u32>().unwrap_or(0) + own.parse::<u32>().unwrap_or(0)).min(8).to_string(),
                "north" | "south" | "east" | "west" | "up" | "down" if ["false", "none"].contains(&own.as_str()) => v.to_string(),
                _ => continue,
            };
            out = states.with(out, k, &to).unwrap_or(out);
        }
    }
    if wet { states.with(out, "waterlogged", "true").unwrap_or(out) } else { out }
}

/// Places what is held; `keep` holds on to it ("Place and keep"), `select` selects its blocks.
pub fn confirm(cx: &mut Cx<'_>, keep: bool, select: bool) {
    if !cx.placement.as_ref().is_none_or(|p| p.selects) && !cx.history.free() {
        return;
    }
    let states = cx.states.clone();
    let Some(p) = cx.placement.as_mut() else { return };
    p.update(&states);
    if p.making.is_some() {
        return;
    }
    if p.refused {
        return p.too_large().into_iter().for_each(crate::editor::say);
    }
    let copies = if p.selects { Copies::new() } else { p.copies(&states) };
    if copies.iter().map(|c| c.0.edit.blocks()).sum::<u64>() > crate::tuning::COPIED_BLOCKS {
        return crate::editor::say("These are too many blocks for one step: fewer copies, please");
    }
    let mut moves = way(|w| {
        w.follow(Some(p));
        w.back.clone()
    });
    let walks = p.walks();
    let p = if keep { p.clone() } else { cx.placement.take().unwrap_or_else(|| unreachable!()) };
    if keep && let Some(held) = cx.placement.as_mut() {
        // The first copy took the old blocks away.
        held.clears = None;
    }
    if p.clears.is_some() {
        // The selection went into what was held.
        cx.selection.clear();
    }
    if p.selects || select {
        cx.selection.join(p.selection(), Join::Replace);
    }
    if p.selects {
        return;
    }
    let o = options();
    let mask = cx.mask.clone().filter(|_| o.mask);
    let copies: Copies = copies.into_iter().map(|(c, by)| (c, std::array::from_fn(|i| p.at[i] + by[i]))).collect();
    let around = copies.iter().map(|(c, at)| c.bounds(*at)).reduce(|a, b| a.union(&b)).unwrap_or(p.clip.bounds(p.at));
    let mut around = Bounds { min: around.min.map(|v| v - 16), max: around.max.map(|v| v + 16) };
    if p.extend {
        around.min[1] = -2048;
    }
    let biomes = if o.biomes && copies.iter().any(|c| c.0.biomes.is_some()) { cx.game.biomes() } else { Vec::new() };
    let blocks = cx.game.snapshot(around);
    let what = p.clone();
    let lay = p.maker.as_ref().map(|m| m.lay.clone());
    cx.history.compute(blocks, cx.dimension, move |blocks| {
        let new: Vec<Edit> = copies.iter().map(|(c, at)| if p.extend { extended(c.at(*at), blocks, &states, lay.as_ref()) } else { c.at(*at) }).collect();
        let looks = o.keep_existing || o.merge || mask.is_some();
        let mut all = Builder::default();
        if let Some(old) = &p.clears {
            old.sections().for_each(|(s, m)| m.iter().for_each(|i| all.set(block_at(s, i), AIR)));
        }
        let (mut reader, mut there, mut skipped) = (Reader::new(blocks), Box::new([0; 4096]), 0u64);
        let gone = |at: P| p.clears.as_ref().is_some_and(|c| c.contains(at));
        for s in new.iter().flat_map(|n| &n.sections) {
            if looks && !blocks.section(s.at, &mut there) {
                skipped += u64::from(s.mask.count());
                continue;
            }
            for i in s.mask.iter() {
                let (at, mut state) = (block_at(s.at, i), s.states.get(i));
                if !o.air && states.is(state, is::AIR) {
                    continue;
                }
                if looks {
                    if mask.as_ref().is_some_and(|m| !m.test(&mut reader, &states, at)) {
                        continue;
                    }
                    let old = if gone(at) { AIR } else { there[i] };
                    let free = states.is(old, is::AIR);
                    if !free && o.merge {
                        let both = merged(&states, old, state);
                        if both == state && o.keep_existing {
                            continue;
                        }
                        state = both;
                    } else if !free && o.keep_existing {
                        continue;
                    }
                }
                all.set(at, state);
            }
        }
        if skipped > 0 {
            answer(Answer::Refused { why: format!("{skipped} blocks were left out: their chunks are too far away to look at"), kind: None });
        }
        let mut edit = all.finish(&p.name);
        // Data only for blocks that are placed.
        let known: std::collections::HashMap<S, usize> = edit.sections.iter().enumerate().map(|(i, s)| (s.at, i)).collect();
        let placed = |at: P| known.get(&section_of(at)).is_some_and(|&n| edit.sections[n].mask.get(index_in(at)));
        // Of copies that overlap the last one's.
        let tiles: std::collections::BTreeMap<P, _> = new.iter().flat_map(|n| &n.tiles).filter(|t| placed(t.pos)).map(|t| (t.pos, t.clone())).collect();
        edit.tiles = tiles.into_values().collect();
        edit.biomes = crate::world::biomes::laid(&edit, &copies, &biomes);
        if o.entities {
            let from = p.clears.as_ref().and_then(Selection::bounds).map(|b| b.min);
            let mut first = true;
            for (clip, at) in &copies {
            for (e, old) in clip.entities.iter().zip(&p.source.entities) {
                let mut nbt = Compound::from_network(&e.nbt).unwrap_or_default();
                let uuid = nbt.numbers("UUID").filter(|u| u.len() == 4).map(|u| u.iter().fold(0u128, |all, v| all << 32 | u128::from(*v as i32 as u32)));
                if let (Some(from), Some(uuid), true) = (from, uuid, first) {
                    edit.entities.insert(0, EntityEdit::Remove { at: std::array::from_fn(|i| old.at[i] + f64::from(from[i])), uuid });
                } else {
                    nameless(&mut nbt);
                }
                edit.entities.push(EntityEdit::Add { at: std::array::from_fn(|i| e.at[i] + f64::from(at[i])), nbt: nbt.network() });
            }
            // An entity that moves can do so once; the others are new ones.
            first = false;
            }
        }
        edit
    });
    if walks {
        // Also when the mouse still held it.
        if moves.last().is_none_or(|m| !m.like(&what)) {
            moves.push(what.still());
        }
        way(|w| {
            w.placed.push((cx.history.runs, moves, keep));
            if w.placed.len() > MOVES {
                w.placed.remove(0);
            }
        });
    }
    *SENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Sent { run: cx.history.runs, dimension: cx.dimension.into(), what, keep });
}
/// The lowest block of each column goes on down to the ground, where there is some; blocks of the
/// mix it was made of (`lay`) go on mixed.
pub fn extended(edit: Edit, blocks: &dyn crate::world::blocks::Blocks, states: &States, lay: Option<&crate::api::Lay>) -> Edit {
    let lay = lay.filter(|l| !l.plain()).zip(crate::mix::bounds(&edit)).map(|(l, b)| l.clone().within(b));
    let mut low: std::collections::HashMap<(i32, i32), (i32, u32)> = Default::default();
    let mut all = Builder::default();
    for s in &edit.sections {
        for i in s.mask.iter() {
            let (p, state) = (block_at(s.at, i), s.states.get(i));
            all.set(p, state);
            if !states.is(state, is::AIR) {
                let l = low.entry((p[0], p[2])).or_insert((i32::MAX, 0));
                if p[1] < l.0 {
                    *l = (p[1], state);
                }
            }
        }
    }
    let mut reader = Reader::new(blocks);
    // Chunk by chunk, so that the reader keeps its sections.
    let mut low: Vec<_> = low.into_iter().collect();
    low.sort_unstable_by_key(|((x, z), _)| (x >> 4, z >> 4, *x, *z));
    for ((x, z), (y, state)) in low {
        if let Some(d) = (1..crate::tuning::GROUND_REACH).find(|d| states.is(reader.get([x, y - d, z]), is::SOLID)) {
            (1..d).map(|d| [x, y - d, z]).for_each(|p| all.set(p, lay.as_ref().map_or(state, |l| l.again(p, state))));
        }
    }
    Edit { tiles: edit.tiles, biomes: edit.biomes, entities: edit.entities, ..all.finish(&edit.name) }
}
/// Without its number an entity is a new one; so are its passengers.
fn nameless(nbt: &mut Compound) {
    nbt.remove("UUID");
    if let Some(Tag::List(l)) = nbt.get_mut("Passengers") {
        l.iter_mut().for_each(|t| if let Tag::Compound(c) = t { nameless(c) });
    }
}

/// The mouse for the gizmo of what is held; true if it took it.
pub fn pointer(e: &Pointer, cx: &mut Cx<'_>) -> bool {
    let Some(p) = cx.placement.as_mut() else { return false };
    let free = options().unlock || p.maker.is_some();
    // Free means every angle; Alt helps to straight ones then.
    p.gizmo.step = if free && !e.modifiers.alt { 0.0 } else if free || p.selects { 15.0 } else { 90.0 };
    let e = Pointer { modifiers: Modifiers { alt: false, ..e.modifiers }, ..*e };
    let local = options().local;
    p.gizmo.turned = if local { p.form.rotation() } else { DQuat::IDENTITY };
    let took = p.gizmo.pointer(&e);
    if !p.gizmo.held() {
        p.pressed = None;
    }
    match p.gizmo.change() {
        Some(Change::Turn(axis, degrees)) if local => p.form.turn_own(axis, degrees),
        Some(Change::Turn(axis, degrees)) => p.form.turn(axis, degrees),
        Some(Change::Scale(axis, by)) => {
            // The world's axis is the blocks' own where they stand turned.
            let d = if local { axis } else { Turn::nearest(DMat3::from_quat(p.form.rotation())).back().0[axis].0 };
            let size = f64::from(p.source.size[d]);
            // Counted from the press, so dragging past the smallest size and back ends where it began.
            let from = *p.pressed.get_or_insert(p.form.scale[d] * size);
            p.form.scale[d] = (from + by).max(1.0) / size;
        }
        None => p.settle(),
    }
    let states = cx.states.clone();
    p.update(&states);
    took
}

/// Its keys, before the editor's own; true if one was used.
pub fn pressed(key: Key, m: Modifiers, cx: &mut Cx<'_>) -> bool {
    let yaw = f64::from(cx.camera.yaw).to_radians();
    let Some(p) = cx.placement.as_mut() else { return false };
    // The way the camera looks, along an axis, and its right.
    let ahead: P = if yaw.sin().abs() > yaw.cos().abs() { [-yaw.sin().signum() as i32, 0, 0] } else { [0, 0, yaw.cos().signum() as i32] };
    let right: P = [-ahead[2], 0, ahead[0]];
    match (key, m.command) {
        (Key::Enter, _) | (Key::V, true) => confirm(cx, false, false),
        (Key::Delete | Key::Backspace, _) => *cx.placement = None,
        // Clockwise seen from above.
        (Key::R, true) => p.form.turn(1, -90.0),
        (Key::F, true) => p.mirror(if ahead[0] != 0 { 0 } else { 2 }),
        (Key::ArrowUp, _) => p.nudge(ahead),
        (Key::ArrowDown, _) => p.nudge(ahead.map(|v| -v)),
        (Key::ArrowRight, _) => p.nudge(right),
        (Key::ArrowLeft, _) => p.nudge(right.map(|v| -v)),
        (Key::PageUp, _) => p.nudge([0, 1, 0]),
        (Key::PageDown, _) => p.nudge([0, -1, 0]),
        _ => return false,
    }
    let states = cx.states.clone();
    if let Some(p) = cx.placement.as_mut() {
        p.update(&states);
    }
    true
}
impl Placement {
    /// Mirrored along an axis of the world, as it stands.
    pub fn mirror(&mut self, axis: usize) {
        let mut d = DVec3::ONE;
        d[axis] = -1.0;
        // The mirror of a turn is the turn mirrored: M R S = (M R M) (M S).
        let m = DMat3::from_diagonal(d);
        let middle = DVec3::from_array(self.gizmo.at) + self.lift();
        let (y, x, z) = DQuat::from_mat3(&(m * DMat3::from_quat(self.form.rotation()) * m)).to_euler(EulerRot::YXZ);
        self.form.angles = [x, y, z].map(|v| (v.to_degrees() * 1e4).round() / 1e4 + 0.0);
        self.form.flip[axis] ^= true;
        if self.foot {
            // It stays where it is; the foot may be above now.
            self.gizmo.at = (middle - self.form.matrix() * DVec3::Y * (f64::from(self.source.size[1]) / 2.0)).to_array();
        }
    }
    /// Lowers it (or lifts it out) until it stands on the ground.
    fn ground(&mut self, blocks: &dyn crate::world::blocks::Blocks, states: &States) {
        let mut low: std::collections::HashMap<(i32, i32), i32> = Default::default();
        for s in &self.clip.edit.sections {
            for i in s.mask.iter().filter(|&i| !states.is(s.states.get(i), is::AIR)) {
                let p = block_at(s.at, i);
                let l = low.entry((p[0] + self.at[0], p[2] + self.at[2])).or_insert(i32::MAX);
                *l = (*l).min(p[1] + self.at[1]);
            }
        }
        let mut reader = Reader::new(blocks);
        let mut solid = |x, y, z| states.is(reader.get([x, y, z]), is::SOLID);
        let gap = |((x, z), y): (&(i32, i32), &i32)| {
            if solid(*x, *y, *z) {
                return (1..384).find(|d| !solid(*x, y + d, *z));
            }
            (1..384).find(|d| solid(*x, y - d, *z)).map(|d| 1 - d)
        };
        if let Some(by) = low.iter().filter_map(gap).max() {
            self.nudge([0, by, 0]);
        }
    }
}

pub fn draw(held: &mut Option<Placement>, states: &States, out: &mut Overlay) {
    let Some(p) = held else { return };
    let b = p.clip.bounds(p.at);
    out.cuboid(b.min.map(f64::from), b.max.map(|v| f64::from(v) + 1.0), [61, 127, 217, 255], 2.0);
    if p.selects {
        let key = Arc::as_ptr(&p.clip) as usize;
        if p.outline.as_ref().is_none_or(|o| o.0 != key) {
            let mut s = Selection::default();
            p.clip.edit.sections.iter().for_each(|e| s.put(e.at, e.mask.clone()));
            p.outline = Some((key, Region::of(&s, [61, 127, 217, 46])));
        }
        out.regions.extend(p.outline.iter().map(|o| Region { at: p.at, ..o.1.clone() }));
    } else {
        for (c, by) in p.copies(states).into_iter().take(crate::tuning::COPIES_SHOWN) {
            out.ghosts.push(crate::api::Ghost { opacity: GHOST_OPACITY, ..crate::api::Ghost::new(c, std::array::from_fn(|i| p.at[i] + by[i])) });
        }
    }
    p.gizmo.draw(out);
}

/// The corner of a box furthest right as the camera sees it, so a window there leaves the
/// gizmo free.
pub fn beside(b: Bounds, cx: &Cx<'_>) -> [f64; 3] {
    let yaw = f64::from(cx.camera.yaw).to_radians();
    let end = |i: usize, right: f64| f64::from(if right > 0.0 { b.max[i] + 1 } else { b.min[i] });
    [end(0, -yaw.cos()), f64::from(b.min[1] + b.max[1] + 1) / 2.0, end(2, -yaw.sin())]
}

/// The options of what is held, over the world while something is.
#[derive(Default)]
pub struct PlacementPanel;
impl Panel for PlacementPanel {
    fn id(&self) -> &'static str {
        "placement"
    }
    fn title(&self) -> &'static str {
        "Placement"
    }
    fn floats(&self) -> bool {
        true
    }
    fn wanted(&self, cx: &Cx<'_>) -> Option<[f64; 3]> {
        let p = cx.placement.as_ref()?;
        let b = p.clip.bounds(p.at);
        Some(beside(b, cx))
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let states = cx.states.clone();
        let Some(p) = cx.placement.as_mut() else { return };
        // As wide beside the blocks as in a dock.
        ui.set_width(ui.available_width().min(crate::tuning::DOCK_WIDTH - 4.0 * theme::GAP));
        if !p.is_made() {
            form::note(ui, "Move it with the arrows, then place or cancel it. The tools wait until then.");
        }
        let mut at = p.at;
        if form::numbers(ui, "Position", &mut at, i32::MIN..=i32::MAX, 0.1) {
            p.centre(at);
        }
        let mut o = options();
        let selects = p.selects;
        if !selects {
            form::check(ui, &mut o.keep_existing, "Keep existing").hint("Only place where there is air");
            form::group(ui, "What is placed", false, |ui| {
            form::check(ui, &mut o.merge, "Merge blocks").hint("Join slabs, snow, fences and water with what is there");
            form::check(ui, &mut o.air, "Place air");
            ui.add_enabled_ui(!p.source.entities.is_empty(), |ui| form::check(ui, &mut o.entities, &format!("Place entities ({})", p.source.entities.len())).hint("Item frames, armour stands and other entities that were copied with the blocks."));
            ui.add_enabled_ui(p.source.biomes.is_some(), |ui| form::check(ui, &mut o.biomes, "Place biomes").hint("Gives the ground the biomes it had where it was copied. Only for blocks copied with \"Copy biomes\" on."));
            ui.add_enabled_ui(cx.mask.is_some(), |ui| form::check(ui, &mut o.mask, "Apply tool mask"));
            });
            p.repeat.options(ui, p.clip.size);
            form::check(ui, &mut p.extend, "Extend to ground").hint("The lowest blocks go on down to the ground");
        }
        let free = p.maker.is_some();
        ui.add_enabled_ui(!free, |ui| form::check(ui, &mut o.unlock, "Any angle")).inner.hint("On: the rings and the numbers take every angle, and Alt holds to steps of 15°. Off: a quarter turn at a time.");
        form::check(ui, &mut o.local, "Arrows turn along").hint("The arrows follow the blocks when they are turned. Off, they always point north, east and up.");
        *OPTIONS.lock().unwrap_or_else(|e| e.into_inner()) = o;
        let step = if o.unlock || free { 1.0 } else { 90.0 / 40.0 };
        form::numbers_from(ui, "Rotate", &mut p.form.angles, f64::MIN..=f64::MAX, step, Some(0.0));
        if !o.unlock && !free && !ui.ctx().is_pointer_over_egui() {
            p.form.angles.iter_mut().for_each(|v| *v = (*v / 90.0).round() * 90.0);
        }
        form::numbers_from(ui, "Scale", &mut p.form.scale, 0.05..=32.0, 0.02, Some(1.0));
        ui.add_enabled_ui(!free, |ui| {
            use Resample::{Nearest, RotSprite, Scale2x, Scale3x};
            if form::pick(ui, "Resample", &mut p.form.how, &[(Nearest, "Plain"), (RotSprite, "Smooth"), (Scale2x, "x2"), (Scale3x, "x3")]) {
                match p.form.how {
                    Scale2x => p.form.scale = [2.0; 3],
                    Scale3x => p.form.scale = [3.0; 3],
                    _ => {}
                }
            }
        });
        form::row(ui, "Flip", |ui| {
            for (i, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                if ui.button(name).clicked() {
                    p.mirror(i);
                }
            }
        });
        p.update(&states);
        let b = p.clip.bounds(p.at);
        if !selects && ui.button("Snap to ground").clicked() {
            let all = Bounds { min: [b.min[0], -2048, b.min[2]], max: [b.max[0], 2047, b.max[2]] };
            let blocks = cx.game.snapshot(all);
            p.ground(&*blocks, &states);
        }
        let ready = p.making.is_none() && (selects || !cx.history.busy);
        ui.add_space(theme::GAP);
        // Even rows of two, the main button first.
        let (mut place, mut keep, mut select, mut cancel) = (false, false, false, false);
        let main = |ui: &mut egui::Ui, text: &str| form::primary(ui, ready, text, "confirm").clicked();
        let plain = |ui: &mut egui::Ui, text: &str| ui.add_enabled(ready, egui::Button::new(text)).clicked();
        if selects {
            form::halves(ui, |ui| place = main(ui, "Move here"), |ui| cancel = ui.button("Cancel").clicked());
        } else {
            form::halves(ui, |ui| place = main(ui, "Place"), |ui| keep = plain(ui, "Place and keep"));
            form::halves(ui, |ui| select = plain(ui, "Place and select"), |ui| cancel = ui.button("Cancel").clicked());
        }
        if place || keep || select {
            confirm(cx, keep, select);
        } else if cancel {
            *cx.placement = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Held at 0, moved to 5, placed; undo brings it back at 5, then to 0, then lets it go.
    #[test]
    fn what_was_placed_is_held_again() {
        let clip = Clip { edit: Edit::fill("", &Selection::of_box(Bounds::of([0; 3], [3, 1, 0])), 1), size: [4, 2, 1], entities: vec![], biomes: None };
        let mut p = Placement::new("Paste", Arc::new(clip), [0; 3], None);
        let mut w = Way::default();
        w.follow(Some(&p));
        p.nudge([5, 0, 0]);
        p.form.turn(1, -90.0);
        w.follow(Some(&p));
        let there = (p.at, p.form);
        w.placed.push((7, w.back.clone(), false));
        // It was placed, and nothing is held.
        w.follow(None);
        let mut held = None;
        let top = |run: u64| (run == 7).then_some(0);
        let none = |_: u64| None;
        assert_eq!(w.undo(&mut held, top), Went::History);
        assert_eq!(held.as_ref().map(|h| (h.at, h.form)), Some(there));
        w.follow(held.as_ref());
        assert_eq!((w.undo(&mut held, none), held.as_ref().map(|h| h.form)), (Went::Held, Some(Form::default())));
        assert_eq!((w.redo(&mut held, top), held.as_ref().map(|h| h.form)), (Went::Held, Some(there.1)));
        // Redo places it: nothing is held then.
        assert!(w.redo(&mut held, top) == Went::History && held.is_none());
        w.follow(None);
        // Undone all the way it is let go.
        w.undo(&mut held, top);
        (0..2).for_each(|_| assert_eq!(w.undo(&mut held, none), Went::Held));
        assert!(held.is_none());
        assert!(w.undo(&mut held, none) == Went::History && held.is_none());
        // Another step lies on top: that one is undone first.
        assert!(w.undo(&mut held, |r| (r == 7).then_some(1)) == Went::History && held.is_none());
    }
    #[test]
    fn blocks_that_are_held_on_stay_held() {
        let clip = Clip { edit: Edit::fill("", &Selection::of_box(Bounds::of([0; 3], [3, 1, 0])), 1), size: [4, 2, 1], entities: vec![], biomes: None };
        let mut p = Placement::new("Paste", Arc::new(clip), [0; 3], None);
        let mut w = Way::default();
        w.follow(Some(&p));
        w.placed.push((3, w.back.clone(), true));
        p.nudge([1, 0, 0]);
        let mut held = Some(p);
        let top = |_: u64| Some(0);
        assert!(w.undo(&mut held, top) == Went::Held && held.as_ref().unwrap().at == [0; 3]);
        assert!(w.undo(&mut held, top) == Went::History && held.is_some());
    }
    #[test]
    fn forms_add_up() {
        let mut f = Form::default();
        f.turn(1, -90.0);
        assert_eq!(f.exact(), Some(Turn::quarter(1)));
        f.turn(0, 90.0);
        f.turn(1, 90.0);
        assert!(f.exact().is_some());
        f.turn(2, 30.0);
        assert!(f.exact().is_none());
        let clip = Clip { edit: Edit::fill("", &Selection::of_box(Bounds::of([0; 3], [3, 1, 0])), 1), size: [4, 2, 1], entities: vec![], biomes: None };
        let mut p = Placement::new("", Arc::new(clip), [10, 5, 10], None);
        p.form.turn(1, -90.0);
        p.mirror(0);
        p.update(&Arc::new(crate::world::states::sample()));
        assert_eq!((p.form.exact(), p.clip.size), (Some(Turn::quarter(1).then(Turn::flip(0))), [1, 2, 4]));
        // About its middle, there and back.
        p.form = Form::default();
        p.update(&Arc::new(crate::world::states::sample()));
        assert_eq!((p.at, p.clip.size), ([10, 5, 10], [4, 2, 1]));
        // Any number can be typed: one that asks for too much leaves the blocks as they are.
        for n in [1e4, 1e9, -1e9, 0.0] {
            p.form = Form { scale: [n; 3], ..Form::default() };
            p.update(&Arc::new(crate::world::states::sample()));
            assert!(p.refused == (n != 0.0) && p.clip.size.iter().all(|v| *v <= 4), "{n}");
        }
        p.form = Form::default();
        p.update(&Arc::new(crate::world::states::sample()));
        assert!(!p.refused && p.clip.size == [4, 2, 1]);
    }
}
