//! Stamp: scatters copied blocks (trees, rocks) over the ground, walls or ceilings along a stroke.
use crate::editor::form::Hint;
use crate::editor::{form, theme};
use super::points::seen;
use super::{Later, commit_with, ghost_of};
use crate::api::{Cx, Ghost, Overlay, Phase, Pointer, Tool};
use crate::gizmo::{Change, Gizmo};
use crate::noise::random_seed;
use crate::tools::keep::{Field, Keep, Keeper, choices};
use crate::tuning::build as t;
use crate::world::blocks::Reader;
use crate::world::clip::Clip;
use crate::world::edit::{Builder, Edit, Tile};
use crate::world::states::{States, is};
use crate::world::turn::Turn;
use crate::tools::brush::{Brush, sections_of};
use crate::world::{AIR, Bounds, P, block_at, section_of};
use egui::{Key, Modifiers};
use glam::{DMat3, DQuat, DVec3};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

choices! {
    pub enum Place {
        /// When the button goes up.
        Immediate = "Immediate" => "At once",
        /// Several strokes, each stamp can be moved; then Enter.
        Deferred = "Deferred" => "After Enter",
    }
}
choices! {
    pub enum Way {
        Up = "Up",
        Down = "Down",
        North = "North",
        East = "East",
        South = "South",
        West = "West",
        /// Away from the side that was hit.
        Auto = "Auto",
    }
}
choices! {
    pub enum MaskMode {
        /// The tool mask asks the block a stamp stands on.
        Source = "Source" => "Stamp",
        /// It asks every block that would change.
        Dest = "Dest" => "World",
        Both = "Both",
    }
}
impl Way {
    fn out(self, face: P) -> P {
        match self {
            Way::Up => [0, 1, 0],
            Way::Down => [0, -1, 0],
            Way::North => [0, 0, -1],
            Way::East => [1, 0, 0],
            Way::South => [0, 0, 1],
            Way::West => [-1, 0, 0],
            Way::Auto => face,
        }
    }
}
/// No stamp goes further from its foot.
const FAR: i32 = 100_000_000;
/// The turn that points a clip's top `out`.
fn toward(out: P) -> Turn {
    match out {
        [0, -1, 0] => Turn::quarters(0, 2),
        [0, 1, 0] => Turn::NONE,
        _ => (0..4).flat_map(|n| [0, 2].map(|a| Turn::quarters(a, n))).find(|t| t.direction([0, 1, 0]) == out).unwrap_or(Turn::NONE),
    }
}
#[derive(Clone)]
struct Entry {
    name: String,
    /// The blueprint it came from; one from the clipboard is not kept in presets.
    file: Option<String>,
    clip: Option<Arc<Clip>>,
    offset: P,
    chance: f32,
}
/// A rotation in millionths of a quaternion, so that equal ones share their blocks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Free([i32; 4]);
impl Free {
    const NONE: Free = Free([0, 0, 0, 1_000_000]);
    fn of(q: DQuat) -> Self {
        let q = q.normalize();
        // Both signs mean the same rotation.
        let q = if q.w < -1e-9 { -q } else { q };
        Self(q.to_array().map(|v| (v * 1e6).round() as i32))
    }
    fn quat(self) -> DQuat {
        DQuat::from_array(self.0.map(f64::from)).normalize()
    }
    fn about(axis: DVec3, degrees: f64) -> Self {
        Self::of(DQuat::from_axis_angle(axis, degrees.to_radians()))
    }
    fn then(self, next: Free) -> Self {
        Self::of(next.quat() * self.quat())
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
struct Stamp {
    entry: usize,
    turn: Turn,
    /// Turned further by any angle, after `turn`.
    free: Free,
    /// The free block over the ground its foot stands on.
    at: P,
    out: P,
    offset: P,
}
impl Stamp {
    /// The turned clip's lowest corner.
    fn corner(&self, size: [i32; 3]) -> P {
        std::array::from_fn(|i| {
            self.offset[i]
                + match self.out[i] {
                    1 => self.at[i],
                    -1 => self.at[i] - size[i] + 1,
                    _ => self.at[i] - (size[i] - 1) / 2,
                }
        })
    }
}
#[derive(Clone)]
struct Options {
    radius: i32,
    chance: f32,
    spacing: f32,
    place: Place,
    single: bool,
    yaw: bool,
    /// Not only quarter turns.
    any: bool,
    flip: bool,
    way: Way,
    keep: bool,
    extend: bool,
    gravity: bool,
    mask: MaskMode,
}
impl Default for Options {
    fn default() -> Self {
        Self { radius: 8, chance: 1.0, spacing: 100.0, place: Place::Immediate, single: false, yaw: true, any: false, flip: true, way: Way::Up, keep: true, extend: false, gravity: false, mask: MaskMode::Source }
    }
}
impl Keep for Options {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("radius", &mut self.radius);
        k.field("base_chance", &mut self.chance);
        k.field("min_spacing", &mut self.spacing);
        k.field("place", &mut self.place);
        k.field("single", &mut self.single);
        k.field("random_yaw", &mut self.yaw);
        k.field("any_angle", &mut self.any);
        k.field("random_flip", &mut self.flip);
        k.field("direction", &mut self.way);
        k.field("keep_existing", &mut self.keep);
        k.field("extend_foundation", &mut self.extend);
        k.field("gravity", &mut self.gravity);
        k.field("mask_mode", &mut self.mask);
    }
}
#[derive(Default)]
pub struct StampTool {
    o: Options,
    all: Vec<Entry>,
    stamps: Vec<Stamp>,
    /// Goes up with every change of `stamps`.
    version: u64,
    made: Later<Clip>,
    /// The next one of single mode, shown under the mouse.
    next: Option<Stamp>,
    shown: Later<Clip>,
    drawing: bool,
    /// Places the stroke has thrown its dice for.
    tried: HashSet<P>,
    random: u64,
    selected: Option<usize>,
    gizmo: Gizmo,
    over: Option<P>,
    browser: Option<super::browse::Window>,
}
/// Turned clips, each made once.
#[derive(Default)]
struct Turned(HashMap<(usize, Turn, Free), Arc<Clip>>);
/// Clips turned by any angle take longer: they are kept from one look at the stroke to the next,
/// each with the clip it came from.
static FREE: Mutex<Vec<(Arc<Clip>, Turn, Free, Arc<Clip>)>> = Mutex::new(Vec::new());
fn freely(source: &Arc<Clip>, turn: Turn, free: Free, states: &States) -> Arc<Clip> {
    let kept = || FREE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = kept().iter().find(|k| Arc::ptr_eq(&k.0, source) && (k.1, k.2) == (turn, free)) {
        return k.3.clone();
    }
    let made = Arc::new(source.turned(turn, states).formed(DMat3::from_quat(free.quat()), crate::world::clip::Resample::Nearest, states));
    let mut all = kept();
    // As many blocks as a few large blueprints.
    while all.len() > 720 || all.iter().map(|k| k.3.edit.blocks()).sum::<u64>() > 4_000_000 {
        all.remove(0);
    }
    all.push((source.clone(), turn, free, made.clone()));
    made
}
impl Turned {
    fn get(&mut self, s: &Stamp, clips: &[Option<Arc<Clip>>], states: &States) -> Option<Arc<Clip>> {
        if let Some(c) = self.0.get(&(s.entry, s.turn, s.free)) {
            return Some(c.clone());
        }
        let source = clips.get(s.entry)?.as_ref()?;
        let c = if s.free == Free::NONE { Arc::new(source.turned(s.turn, states)) } else { freely(source, s.turn, s.free, states) };
        self.0.insert((s.entry, s.turn, s.free), c.clone());
        Some(c)
    }
}
/// Blocks and block data of all stamps. With `ground` each column falls (or rises) to rest on it
/// as the foot does.
fn assemble(stamps: &[Stamp], clips: &[Option<Arc<Clip>>], states: &States, mut ground: Option<&mut Reader<'_>>) -> Edit {
    let (mut out, mut turned, mut tiles) = (Builder::default(), Turned::default(), HashMap::new());
    for s in stamps {
        let Some(c) = turned.get(s, clips, states) else { continue };
        let corner = s.corner(c.size);
        let mut falls: HashMap<(i32, i32), i32> = HashMap::new();
        let mut to = |p: P| -> P {
            let mut q: P = std::array::from_fn(|i| p[i] + corner[i]);
            if let Some(r) = ground.as_deref_mut().filter(|_| s.out[1] == 1) {
                let base = s.at[1];
                q[1] += *falls.entry((q[0], q[2])).or_insert_with(|| {
                    let mut solid = |y: i32| states.is(r.get([q[0], y, q[2]]), is::SOLID);
                    if solid(base) { (1..t::FALL).find(|d| !solid(base + d)).unwrap_or(0) } else { (1..t::FALL).find(|d| solid(base - d)).map_or(0, |d| 1 - d) }
                });
            }
            q
        };
        for e in &c.edit.sections {
            for i in e.mask.iter() {
                let state = e.states.get(i);
                if !states.is(state, is::AIR) {
                    let q = to(block_at(e.at, i));
                    out.set(q, state);
                    tiles.remove(&q);
                }
            }
        }
        for t in &c.edit.tiles {
            tiles.insert(to(t.pos), t.nbt.clone());
        }
    }
    Edit { tiles: tiles.into_iter().map(|(pos, nbt)| Tile { pos, nbt }).collect(), ..out.finish("Stamp") }
}
impl StampTool {
    fn dice(&mut self) -> f64 {
        self.random = self.random.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.random;
        z = (z ^ z >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ z >> 31) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn clips(&self) -> Vec<Option<Arc<Clip>>> {
        self.all.iter().map(|e| e.clip.clone()).collect()
    }
    /// One of the entries by their chances, turned and mirrored by chance.
    fn pick(&mut self, at: P, out: P) -> Option<Stamp> {
        let chances: Vec<f64> = self.all.iter().map(|e| if e.clip.is_some() { f64::from(e.chance.max(0.0)) } else { 0.0 }).collect();
        let mut left = self.dice() * chances.iter().sum::<f64>();
        let entry = chances.iter().position(|c| { left -= c; left < 0.0 })?;
        let (yaw, x, z) = (self.dice(), self.dice(), self.dice());
        let any = self.o.yaw && self.o.any;
        let mut turn = if self.o.yaw && !any { Turn::quarters(1, (yaw * 4.0) as i32) } else { Turn::NONE };
        for (axis, on) in [(0, x), (2, z)] {
            if self.o.flip && on < 0.5 {
                turn = turn.then(Turn::flip(axis));
            }
        }
        let turn = turn.then(toward(out));
        // Whole degrees, about the way it stands.
        let free = if any { Free::about(DVec3::from_array(out.map(f64::from)), (yaw * 360.0).floor()) } else { Free::NONE };
        Some(Stamp { entry, turn, free, at, out, offset: turn.direction(self.all[entry].offset.map(|v| v.clamp(-FAR, FAR))) })
    }
    /// How wide an entry is over the ground.
    fn width(&self, entry: usize) -> f64 {
        self.all.get(entry).and_then(|e| e.clip.as_ref()).map_or(1.0, |c| f64::from(c.size[0].max(c.size[2])))
    }
    fn far_enough(&self, s: &Stamp) -> bool {
        self.stamps.iter().all(|o| {
            let d: f64 = (0..3).map(|i| f64::from(o.at[i] - s.at[i]).powi(2)).sum::<f64>().sqrt();
            d >= (self.width(o.entry) + self.width(s.entry)) / 2.0 * f64::from(self.o.spacing) / 100.0 && d > 0.0
        })
    }
    /// Throws the dice for the places near the mouse not tried before.
    fn scatter(&mut self, at: P, face: P, cx: &mut Cx<'_>) {
        let (r, out) = (self.o.radius.max(0), self.o.way.out(face));
        if let Some(why) = (Brush { radius: r, ..Default::default() }).too_large() {
            self.drawing = false;
            return crate::editor::say(why);
        }
        let b = Bounds { min: at.map(|v| v - r - 1), max: at.map(|v| v + r + 1) };
        let blocks = cx.game.snapshot(b);
        let (mut read, states) = (Reader::new(&*blocks), cx.states.clone());
        let mask = cx.mask.clone().filter(|_| self.o.mask != MaskMode::Dest);
        let mut free = Vec::new();
        let mut here = Box::new([AIR; 4096]);
        for s in sections_of(&b) {
            // A stamp stands where air meets ground: most sections are all one or all the other.
            let ground = if blocks.section(s, &mut here) { here.iter().filter(|b| states.is(**b, is::SOLID)).count() } else { 0 };
            if ground == 4096 {
                continue;
            }
            for i in 0..4096 {
                let p = block_at(s, i);
                let foot: P = std::array::from_fn(|i| p[i] - out[i]);
                if ground == 0 && section_of(foot) == s || (0..3).map(|k| f64::from(p[k] - at[k]).powi(2)).sum::<f64>() >= (f64::from(r) + 0.5).powi(2) {
                    continue;
                }
                if !states.is(read.get(p), is::SOLID) && states.is(read.get(foot), is::SOLID) && self.tried.insert(p) {
                    let on = (cx.selection.is_empty() || cx.selection.contains(foot) || cx.selection.contains(p)) && mask.as_ref().is_none_or(|m| m.test(&mut read, &states, foot));
                    if on {
                        free.push(p);
                    }
                }
            }
        }
        // In a random order, or the near corner would always win.
        for i in (1..free.len()).rev() {
            let k = (self.dice() * (i + 1) as f64) as usize;
            free.swap(i, k);
        }
        let largest = self.all.iter().filter_map(|e| Some(e.clip.as_ref()?.edit.blocks())).max().unwrap_or(1).max(1);
        let most = ((t::STAMPED / largest as f64) as usize).clamp(1, t::STAMPS);
        for p in free {
            if self.dice() < f64::from(self.o.chance)
                && let Some(s) = self.pick(p, out).filter(|s| self.far_enough(s))
            {
                self.stamps.push(s);
                self.version += 1;
            }
            if self.stamps.len() >= most {
                return crate::editor::say(format!("One stroke holds {most} stamps. Place them, then go on."));
            }
        }
    }
    /// Which clips the numbers of the entries mean.
    fn sources(&self) -> Vec<usize> {
        self.all.iter().map(|e| e.clip.as_ref().map_or(0, |c| Arc::as_ptr(c) as usize)).collect()
    }
    fn update(&mut self, cx: &mut Cx<'_>) {
        let (stamps, clips, states, gravity) = (self.stamps.clone(), self.clips(), cx.states.clone(), self.o.gravity);
        let q = super::question(&(self.version, self.sources(), gravity, self.stamps.len()));
        let blocks = stamps.iter().map(|s| s.at).map(|a| Bounds { min: a.map(|v| v - 80), max: a.map(|v| v + 80) }).reduce(|a, b| a.union(&b)).filter(|_| gravity).map(|b| cx.game.snapshot(b));
        self.made.ask(q, stamps.is_empty(), move || {
            let mut read = blocks.as_deref().map(Reader::new);
            ghost_of(assemble(&stamps, &clips, &states, read.as_mut()))
        });
        if let Some(s) = self.selected.and_then(|i| self.stamps.get(i)) {
            self.gizmo.at = s.at.map(|v| f64::from(v) + 0.5);
        }
    }
    fn place(&mut self, cx: &mut Cx<'_>) {
        if self.stamps.is_empty() {
            return;
        }
        let (stamps, clips, states, gravity) = (self.stamps.clone(), self.clips(), cx.states.clone(), self.o.gravity);
        let far = clips.iter().flatten().flat_map(|c| c.size).max().unwrap_or(1) + 8;
        let Some(b) = stamps.iter().map(|s| Bounds { min: s.at.map(|v| v - far), max: s.at.map(|v| v + far) }).reduce(|a, b| a.union(&b)) else { return };
        let work = move |blocks: &dyn crate::world::blocks::Blocks| {
            let mut read = Reader::new(blocks);
            assemble(&stamps, &clips, &states, gravity.then_some(&mut read))
        };
        if commit_with(cx, "Stamp", b, self.o.keep, self.o.extend, self.o.mask != MaskMode::Source, None, work) {
            self.stamps.clear();
            self.selected = None;
            self.version += 1;
        }
    }
    fn select(&mut self, i: Option<usize>) {
        self.selected = i;
        if let Some(s) = i.and_then(|i| self.stamps.get(i)) {
            self.gizmo = Gizmo::full(s.at.map(|v| f64::from(v) + 0.5), true, false);
            self.gizmo.step = if self.o.any { 0.0 } else { 90.0 };
        }
    }
    /// The gizmo of the chosen stamp has the mouse.
    fn adjust(&mut self, e: &Pointer) -> bool {
        let Some(s) = self.selected.and_then(|i| self.stamps.get_mut(i)) else { return false };
        let before = *s;
        // As with everything held: every angle, or steps of 15 degrees with Alt.
        self.gizmo.step = if !self.o.any { 90.0 } else if e.modifiers.alt { 15.0 } else { 0.0 };
        let took = self.gizmo.pointer(&Pointer { modifiers: Modifiers { alt: false, ..e.modifiers }, ..*e });
        if let Some(Change::Turn(axis, by)) = self.gizmo.change() {
            if self.o.any || s.free != Free::NONE {
                s.free = s.free.then(Free::about(DVec3::AXES[axis], by));
            } else {
                // Positive turns by the right-hand rule are the other way round here.
                s.turn = s.turn.then(Turn::quarters(axis, -(by / 90.0).round() as i32));
            }
        }
        s.at = self.gizmo.at.map(|v| v.floor() as i32);
        if *s != before {
            self.version += 1;
        }
        took
    }
    fn entries(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Add blueprint").hint("Opens your blueprints to choose one. With Shift you can take several.").clicked() {
                self.browser = Some(super::browse::Window::new(ui.input(|i| i.modifiers.shift)));
            }
            if ui.add_enabled(cx.clipboard.is_some(), egui::Button::new("Add clipboard")).clicked() {
                self.all.push(Entry { name: "Clipboard".into(), file: None, clip: cx.clipboard.clone(), offset: [0; 3], chance: 1.0 });
            }
        });
        let mut gone = None;
        for (i, e) in self.all.iter_mut().enumerate() {
            ui.push_id(("stamp entry", i), |ui| {
                ui.horizontal(|ui| {
                    let size = e.clip.as_ref().map_or("missing".into(), |c| format!("{} x {} x {}", c.size[0], c.size[1], c.size[2]));
                    ui.add(egui::Label::new(&e.name).truncate()).hint(size);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if form::small(ui, "close", "Remove", "Takes this one off the list. The blueprint itself stays.").clicked() {
                            gone = Some(i);
                        }
                    });
                });
                form::numbers(ui, "Offset", &mut e.offset, i32::MIN..=i32::MAX, 0.1);
                form::numbers(ui, "Share", std::slice::from_mut(&mut e.chance), 0.0..=1000.0, 0.01);
            });
        }
        if let Some(i) = gone {
            // The numbers of the stamps mean entries.
            self.all.remove(i);
            self.stamps.retain(|s| s.entry != i);
            self.stamps.iter_mut().filter(|s| s.entry > i).for_each(|s| s.entry -= 1);
            self.next = None;
            self.version += 1;
            self.select(None);
        }
    }
    fn browse(&mut self, ctx: &egui::Context, cx: &mut Cx<'_>) {
        let Some(b) = &mut self.browser else { return };
        let (files, stays) = b.show(ctx, cx);
        if !stays {
            self.browser = None;
        }
        self.all.extend(files.into_iter().map(|f| Entry { name: super::browse::label(&f), file: Some(f), clip: None, offset: [0; 3], chance: 1.0 }));
    }
    /// Reads blueprints just chosen or named by a preset.
    fn fetch(&mut self, cx: &mut Cx<'_>) {
        let mut lost = Vec::new();
        for e in self.all.iter_mut().filter(|e| e.clip.is_none()) {
            match e.file.as_ref().ok_or_else(|| "no file".to_owned()).and_then(|f| super::browse::read(f, cx)) {
                Ok(c) => e.clip = Some(Arc::new(c)),
                Err(why) => lost.push(format!("{}: {why}", e.name)),
            }
        }
        if let Some(l) = lost.first() {
            crate::editor::say(l.clone());
            self.all.retain(|e| e.clip.is_some());
        }
    }
}
impl Tool for StampTool {
    fn id(&self) -> &'static str {
        "stamp"
    }
    fn describe(&self) -> crate::api::About {
        crate::api::About { what: "Scatters copies of a blueprint or the clipboard, like trees or rocks, along your stroke.", verb: "Place", hands: &[("use", "Hold and drag to place")] }
    }
    fn name(&self) -> &'static str {
        "Stamp"
    }
    fn settings(&self) -> Value {
        let mut v = Keeper::save(&mut self.o.clone());
        v["blueprints"] = self.all.iter().filter_map(|e| Some(json!({ "file": e.file.as_ref()?, "offset": e.offset.get(), "chance": e.chance }))).collect();
        v
    }
    fn set_settings(&mut self, v: &Value) {
        let before = (self.o.yaw, self.o.flip);
        Keeper::load(&mut self.o, v);
        if before != (self.o.yaw, self.o.flip) {
            self.next = None;
        }
        if let Some(l) = v["blueprints"].as_array() {
            let new: Vec<Entry> = l
                .iter()
                .filter_map(|e| {
                    let file = e["file"].as_str()?.to_owned();
                    let mut offset = [0; 3];
                    offset.set(&e["offset"]);
                    let known = self.all.iter().find(|k| k.file.as_ref() == Some(&file)).and_then(|k| k.clip.clone());
                    Some(Entry { name: super::browse::label(&file), file: Some(file), clip: known, offset, chance: e["chance"].as_f64().unwrap_or(1.0) as f32 })
                })
                .collect();
            // The shell writes a changed radius back this way: what came from the clipboard stays then.
            let same = new.len() == self.all.iter().filter(|e| e.file.is_some()).count() && new.iter().zip(self.all.iter().filter(|e| e.file.is_some())).all(|(a, b)| a.file == b.file);
            if !same {
                (self.all, self.next) = (new, None);
                self.stamps.clear();
                self.version += 1;
                self.select(None);
            }
        }
    }
    fn pressed(&mut self, key: Key, m: Modifiers, cx: &mut Cx<'_>) -> bool {
        if self.stamps.is_empty() || self.drawing {
            return false;
        }
        match key {
            Key::Enter => self.place(cx),
            Key::Delete | Key::Backspace => {
                match self.selected.take() {
                    Some(i) if i < self.stamps.len() => drop(self.stamps.remove(i)),
                    _ => self.stamps.clear(),
                }
                self.version += 1;
                self.update(cx);
            }
            Key::R if m.command => {
                let Some(s) = self.selected.and_then(|i| self.stamps.get_mut(i)) else { return false };
                if s.free == Free::NONE {
                    s.turn = s.turn.then(Turn::quarters(1, 1));
                } else {
                    s.free = s.free.then(Free::about(DVec3::Y, -90.0));
                }
                self.version += 1;
                self.update(cx);
            }
            _ => return false,
        }
        true
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        self.browse(ui.ctx(), cx);
        self.fetch(cx);
        self.entries(ui, cx);
        ui.add_space(theme::GAP);
        let o = &mut self.o;
        form::check(ui, &mut o.single, "One per click").hint("Places one stamp where you click, instead of scattering many along the stroke.");
        if !o.single {
            form::Number::new(&mut o.radius, 0..=64, "Size").unit("blocks").show(ui);
            form::Number::new(&mut o.chance, 0.0..=1.0, "Chance").percent().hold().show(ui).hint("How likely a stamp comes at each block of the ground. Lower places fewer.");
            form::Number::new(&mut o.spacing, 0.0..=400.0, "Spacing").unit("%").show(ui).hint("The least room between two stamps. 100 % is the width of the blueprint.");
        }
        let state = form::on(&[(o.yaw, "Turned"), (o.flip, "Mirrored")], "None");
        form::group_with(ui, "Variation", &state, false, |ui| {
        let yaw = form::check(ui, &mut o.yaw, "Random turn").changed();
        let any = form::check(ui, &mut o.any, "Any angle").hint("Stamps turn by every angle, not only by quarters. The rings of a chosen one do too; Alt holds them to steps of 15°.").changed();
        let flip = form::check(ui, &mut o.flip, "Random flip").changed();
        if o.way.combo(ui, "Points to") || yaw || any || flip {
            self.next = None;
        }
        });
        let state = form::on(&[(o.place == Place::Deferred, "After Enter"), (o.keep, "Only empty space"), (o.extend, "To the ground"), (o.gravity, "Settles")], "Standard");
        form::group_with(ui, "Placing", &state, false, |ui| {
        o.place.pick(ui, "Place");
        form::check(ui, &mut o.keep, "Keep existing blocks").hint("Leaves the blocks that are there and fills only air.");
        form::check(ui, &mut o.extend, "Extend to ground");
        form::check(ui, &mut o.gravity, "Settle on the ground").hint("Each column of the stamp sinks or rises until it rests on the ground.");
        o.mask.pick(ui, "Mask looks at");
        });
        if !self.stamps.is_empty() && !self.drawing {
            ui.horizontal_wrapped(|ui| {
                if form::primary(ui, !cx.history.busy, format!("Place {}", self.stamps.len()), "confirm").clicked() {
                    self.place(cx);
                }
                if ui.button("Clear").clicked() {
                    self.stamps.clear();
                    self.selected = None;
                    self.version += 1;
                }
            });
        }
        self.update(cx);
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        self.fetch(cx);
        if self.random == 0 {
            self.random = random_seed() | 1;
        }
        if !self.drawing && self.adjust(&e) {
            self.update(cx);
            return;
        }
        // The place over the ground that was hit.
        let spot = e.hit.map(|h| {
            let out = self.o.way.out(h.face);
            let soft = !cx.states.is(cx.game.state(h.pos), is::SOLID);
            (if soft { h.pos } else { std::array::from_fn(|i| h.pos[i] + out[i]) }, out)
        });
        self.over = spot.map(|s| s.0);
        if self.o.single && !self.all.is_empty() && let Some((at, out)) = spot {
            if self.next.is_none_or(|n| n.out != out) {
                self.next = self.pick(at, out);
            }
            if let Some(n) = &mut self.next {
                n.at = at;
                n.offset = n.turn.direction(self.all[n.entry].offset.map(|v| v.clamp(-FAR, FAR)));
                let (n, clips, states) = (Stamp { at: [0; 3], ..*n }, self.clips(), cx.states.clone());
                self.shown.ask(super::question(&(n, self.sources())), false, move || ghost_of(assemble(&[n], &clips, &states, None)));
            }
        }
        match e.phase {
            Phase::Press => {
                if self.all.is_empty() {
                    crate::editor::say("Add a blueprint or the clipboard first");
                    return;
                }
                let feet: Vec<DVec3> = self.stamps.iter().map(|s| DVec3::from_array(s.at.map(|v| f64::from(v) + 0.5))).collect();
                if self.o.place == Place::Deferred && let Some(i) = seen(&e, feet.iter().copied()) {
                    self.select(Some(i));
                    return;
                }
                self.select(None);
                self.drawing = true;
                self.tried.clear();
                if self.o.single {
                    self.stamps.extend(self.next.take());
                    self.version += 1;
                } else if let (Some((at, _)), Some(h)) = (spot, e.hit) {
                    self.scatter(at, h.face, cx);
                }
            }
            Phase::Drag if self.drawing && !self.o.single => {
                if let (Some((at, _)), Some(h)) = (spot, e.hit) {
                    self.scatter(at, h.face, cx);
                }
            }
            Phase::Release if self.drawing => {
                self.drawing = false;
                if self.o.place == Place::Immediate {
                    self.place(cx);
                }
            }
            Phase::Cancel if self.drawing => {
                self.drawing = false;
                if self.o.place == Place::Immediate {
                    self.stamps.clear();
                    self.version += 1;
                }
            }
            _ => {}
        }
        self.update(cx);
    }
    fn draw(&self, out: &mut Overlay) {
        if let Some(clip) = self.made.now().filter(|c| !self.stamps.is_empty() && !c.edit.sections.is_empty()) {
            out.ghosts.push(Ghost::new(clip, [0; 3]));
        }
        if let (true, false, Some(at)) = (self.o.single, self.drawing, self.over) {
            if let (Some(clip), true) = (self.shown.now(), self.next.is_some()) {
                out.ghosts.push(Ghost { opacity: 0.6, ..Ghost::new(clip, at) });
            }
        } else if let Some(at) = self.over {
            crate::tools::brush::circle([at[0], at[1] - 1, at[2]], self.o.radius, out);
        }
        if self.o.place == Place::Deferred && !self.drawing {
            for (i, s) in self.stamps.iter().enumerate() {
                let (at, r) = (s.at.map(|v| f64::from(v) + 0.5), if self.selected == Some(i) { 0.35 } else { 0.25 });
                out.cuboid(at.map(|v| v - r), at.map(|v| v + r), if self.selected == Some(i) { [61, 127, 217, 255] } else { [255; 4] }, 3.0);
            }
            if self.selected.is_some() {
                self.gizmo.draw(out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::states::sample;
    #[test]
    fn stamps_stand_on_their_side() {
        // A post of three on a foot of 3 x 3.
        let mut b = Builder::default();
        (0..3).for_each(|x| (0..3).for_each(|z| b.set([x, 0, z], 1)));
        (1..4).for_each(|y| b.set([1, y, 1], 1));
        let clip = Arc::new(Clip { edit: b.finish(""), size: [3, 4, 3], entities: vec![], biomes: None });
        let states = sample();
        for out in [[0, 1, 0], [0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]] {
            assert_eq!(toward(out).direction([0, 1, 0]), out);
            let s = Stamp { entry: 0, turn: toward(out), free: Free::NONE, at: [10, 20, 30], out, offset: [0; 3] };
            let e = assemble(&[s], &[Some(clip.clone())], &states, None);
            let has = |p: P| e.sections.iter().any(|s| s.at == crate::world::section_of(p) && s.mask.get(crate::world::index_in(p)));
            // The foot's middle is the place, the top is three further out.
            assert!(has([10, 20, 30]) && has(std::array::from_fn(|i| [10, 20, 30][i] + out[i] * 3)), "{out:?}");
            assert_eq!(e.blocks(), 12);
            // By any angle the foot stays on its place too, and the post still points out.
            let s = Stamp { free: Free::about(DVec3::from_array(out.map(f64::from)), 33.0), ..s };
            let e = assemble(&[s], &[Some(clip.clone())], &states, None);
            let has = |p: P| e.sections.iter().any(|s| s.at == crate::world::section_of(p) && s.mask.get(crate::world::index_in(p)));
            assert!(has([10, 20, 30]) && has(std::array::from_fn(|i| [10, 20, 30][i] + out[i] * 3)), "{out:?} by 33 degrees");
            // Four quarters of a free turn are none.
            assert_eq!((0..4).fold(Free::NONE, |f, _| f.then(Free::about(DVec3::Y, 90.0))), Free::NONE);
        }
    }
}
