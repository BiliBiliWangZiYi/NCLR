//! What brush tools share: shapes, the blocks a stroke covers, and strokes worked out on threads
//! of their own while the mouse moves.
//!
//! A tool implements [`BrushTool`] and gives a [`Work`] for each stroke; [`Brushed`] does the rest:
//! preview, one undo step, Escape, radius, presets.
use super::build::{Later, question};
use super::keep::{Keep, Keeper, choices};
use crate::api::{BlockMask, Cx, Hit, Line, Overlay, Phase, Pointer, Region, Tool};
use crate::tuning::terrain as t;
use crate::world::blocks::{Blocks, Reader};
use crate::world::clip::Clip;
use crate::world::edit::{BiomeEdit, Cells, Edit, SectionEdit};
use crate::world::mask::{Mask, Selection};
use crate::world::mesh::{self, Quad};
use crate::world::states::{States, is};
use super::surface::Surface;
use crate::world::mask::Join;
use crate::world::{AIR, Bounds, P, S, block_at, index_in, section_of};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::Instant;

choices! {
    pub enum Shape {
        Sphere = "Sphere",
        Cube = "Cube",
        Octahedron = "Octahedron",
        Cylinder = "Cylinder",
        Ellipsoid = "Ellipsoid",
        Cuboid = "Cuboid",
        Capsule = "Capsule",
        Bicone = "Bicone",
        Cone = "Cone",
    }
}
impl Shape {
    /// The chosen shape; a click shows all of them as pictures.
    pub fn show(&mut self, ui: &mut egui::Ui) -> bool {
        use Shape::*;
        const ALL: [(Shape, &str, &str, &str); 9] = [
            (Sphere, "shape_sphere", "Sphere", "A ball. Good for almost everything."),
            (Cube, "shape_cube", "Cube", "As wide as it is high, with sharp corners."),
            (Cylinder, "shape_cylinder", "Cylinder", "Round from above, with straight sides and a height of its own."),
            (Cone, "shape_cone", "Cone", "Wide at the bottom and pointed at the top."),
            (Ellipsoid, "shape_disc", "Ellipsoid", "A ball with a height of its own, to work flat or tall."),
            (Cuboid, "shape_cuboid", "Cuboid", "A box with a height of its own."),
            (Capsule, "shape_capsule", "Capsule", "A cylinder with round ends."),
            (Octahedron, "shape_octahedron", "Octahedron", "Eight flat sides that meet in points."),
            (Bicone, "shape_bicone", "Bicone", "Two cones, base to base, with a height of their own."),
        ];
        let icon = |v: Shape| ALL.iter().find(|a| a.0 == v).map_or("", |a| a.1);
        crate::editor::form::listed(ui, "Brush shape", self, &ALL.map(|a| (a.0, a.2, a.3)), (3, 48.0, false), |p, rect, v, ink| crate::editor::icons::draw(p, rect, icon(v), "", ink))
    }
    /// Whether the block `d` away from the middle belongs to a brush of radius `r`.
    pub fn has(self, d: P, r: i32) -> bool {
        Brush { shape: self, radius: r, height: r }.at(d) < 1.0
    }
    /// Has a height of its own.
    pub fn tall(self) -> bool {
        !matches!(self, Shape::Sphere | Shape::Cube | Shape::Octahedron)
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Brush {
    pub shape: Shape,
    pub radius: i32,
    /// Up and down from the middle, for the shapes that have one.
    pub height: i32,
}
impl Default for Brush {
    fn default() -> Self {
        Self { shape: Shape::Sphere, radius: t::RADIUS, height: t::RADIUS }
    }
}
impl Brush {
    /// How far out the block `d` from the middle is: 0 in the middle, below 1 inside.
    pub fn at(&self, d: P) -> f32 {
        let [x, y, z] = d.map(|v| v as f32);
        let (r, h) = (self.radius.max(0) as f32 + 0.5, self.height.max(0) as f32 + 0.5);
        let flat = || (x * x + z * z).sqrt();
        match self.shape {
            Shape::Sphere => (x * x + y * y + z * z).sqrt() / r,
            Shape::Cube => x.abs().max(y.abs()).max(z.abs()) / r,
            Shape::Octahedron => (x.abs() + y.abs() + z.abs()) / r,
            Shape::Cylinder => (flat() / r).max(y.abs() / h),
            Shape::Ellipsoid => ((x * x + z * z) / (r * r) + y * y / (h * h)).sqrt(),
            Shape::Cuboid => (x.abs().max(z.abs()) / r).max(y.abs() / h),
            Shape::Capsule => {
                let y = (y.abs() - (h - r).max(0.0)).max(0.0);
                (x * x + y * y + z * z).sqrt() / r
            }
            Shape::Bicone => flat() / r + y.abs() / h,
            Shape::Cone => flat() / r + (y + h) / (2.0 * h),
        }
    }
    pub fn tall(&self) -> i32 {
        if self.shape.tall() { self.height } else { self.radius }
    }
    pub fn bounds(&self, at: P) -> Bounds {
        // No world is higher than that.
        let r = [self.radius.clamp(0, 1 << 30), self.tall().clamp(0, t::GROUND_REACH.max(self.radius)).min(1 << 30), self.radius.clamp(0, 1 << 30)];
        Bounds { min: std::array::from_fn(|i| at[i] - r[i]), max: std::array::from_fn(|i| at[i] + r[i]) }
    }
    /// Why it is too large to be worked with. As a box, and no higher than a world.
    pub fn too_large(&self) -> Option<String> {
        let wide = |r: i32| f64::from(r.max(0)) * 2.0 + 1.0;
        crate::editor::too_large(wide(self.radius) * wide(self.radius) * wide(self.tall()).min(f64::from(t::HIGH)), t::BRUSH_BLOCKS)
    }
    /// The brush's blocks round `at`.
    pub fn blocks(&self, at: P) -> Selection {
        let b = self.bounds(at);
        let mut cover = Cover::default();
        for y in b.min[1]..=b.max[1] {
            for z in b.min[2]..=b.max[2] {
                for x in b.min[0]..=b.max[0] {
                    if self.at([x - at[0], y - at[1], z - at[2]]) < 1.0 {
                        cover.set([x, y, z]);
                    }
                }
            }
        }
        cover.selection()
    }
    pub fn options(&mut self, ui: &mut egui::Ui) {
        self.options_with(ui, |_| {});
    }
    /// [`Brush::options`] with `more` at the top of them.
    pub fn options_with(&mut self, ui: &mut egui::Ui, more: impl FnOnce(&mut egui::Ui)) {
        use crate::editor::form::section;
        section(ui, "Brush");
        more(ui);
        self.main(ui);
        self.shape.show(ui);
        section(ui, "Settings");
    }
    /// The size alone, for tools that put more before the shape.
    pub fn main(&mut self, ui: &mut egui::Ui) {
        use crate::editor::form::{Hint, Number};
        Number::new(&mut self.radius, 0..=t::RADIUS_MAX, "Size").unit("blocks").show(ui).hint("How far the brush reaches from its middle, in blocks. Alt and the wheel change it over the world.");
        if self.shape.tall() {
            Number::new(&mut self.height, 0..=t::RADIUS_MAX, "Height").unit("blocks").show(ui).hint("How far the brush reaches up and down.");
        }
    }
}
impl Keep for Brush {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("shape", &mut self.shape);
        k.field("radius", &mut self.radius);
        k.field("height", &mut self.height);
        (self.radius, self.height) = (self.radius.max(0), self.height.max(0));
    }
}
/// The blocks from `a` to `b`, both included.
pub fn line(a: P, b: P) -> Vec<P> {
    let steps = (0..3).map(|i| (b[i] - a[i]).abs()).max().unwrap_or(0).max(1);
    let mut out: Vec<P> = (0..=steps).map(|n| std::array::from_fn(|i| a[i] + ((b[i] - a[i]) as f32 * n as f32 / steps as f32).round() as i32)).collect();
    out.dedup();
    out
}
/// The brush moved from `a` to `b`.
pub fn stroke(shape: Shape, r: i32, a: P, b: P, out: &mut Selection) {
    let brush = Brush { shape, radius: r, height: r };
    for at in line(a, b) {
        let b = brush.bounds(at);
        for y in b.min[1]..=b.max[1] {
            for z in b.min[2]..=b.max[2] {
                for x in b.min[0]..=b.max[0] {
                    if brush.at([x - at[0], y - at[1], z - at[2]]) < 1.0 && !out.contains([x, y, z]) {
                        out.insert([x, y, z]);
                    }
                }
            }
        }
    }
}

/// A set of blocks that is quick to write.
#[derive(Default, Clone)]
pub struct Cover(pub HashMap<S, Box<Mask>>);
impl Cover {
    pub fn set(&mut self, p: P) {
        self.0.entry(section_of(p)).or_insert_with(|| Box::new(Mask::EMPTY)).set(index_in(p), true);
    }
    pub fn has(&self, p: P) -> bool {
        self.0.get(&section_of(p)).is_some_and(|m| m.get(index_in(p)))
    }
    pub fn selection(&self) -> Selection {
        let mut out = Selection::default();
        self.0.iter().for_each(|(s, m)| out.put(*s, (**m).clone()));
        out
    }
}
/// The solid blocks of a section.
pub type Values = [f32; 4096];

fn threads() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, t::THREADS)))
}
/// `f` of every item, on several threads; the order stays.
// Follows `par_map` of Horizon's `horizon-client-render`. Copyright (C) the Horizon authors;
// LGPL-3.0-or-later, see LICENSE and NOTICE.
pub fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = threads().min(items.len());
    if n < 2 {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let run = || {
            let mut mine = Vec::new();
            while let Some((i, item)) = { let i = next.fetch_add(1, Ordering::Relaxed); items.get(i).map(|t| (i, t)) } {
                mine.push((i, f(item)));
            }
            mine
        };
        let others: Vec<_> = (1..n).map(|_| s.spawn(run)).collect();
        let mut all = run();
        for o in others {
            match o.join() {
                Ok(l) => all.extend(l),
                Err(e) => std::panic::resume_unwind(e),
            }
        }
        all
    });
    out.sort_unstable_by_key(|r| r.0);
    out.into_iter().map(|r| r.1).collect()
}

/// One place of a stroke.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub at: P,
    /// The side the mouse was over.
    pub face: P,
    /// Time spent here, for tools that go on while the button is held.
    pub seconds: f32,
}
/// How far each block is from the stroke, by [`Brush::at`]: the least of all touches.
pub struct Swept {
    pub brush: Brush,
    pub far: HashMap<S, Box<Values>>,
}
/// A section a step changed: which of its blocks came nearer, and which are new to the stroke.
pub struct Moved {
    pub at: S,
    pub nearer: Mask,
    pub new: Mask,
}
impl Swept {
    pub fn new(brush: Brush) -> Self {
        Self { brush, far: HashMap::new() }
    }
    pub fn get(&self, p: P) -> f32 {
        self.far.get(&section_of(p)).map_or(f32::MAX, |v| v[index_in(p)])
    }
    pub fn add(&mut self, path: &[Touch]) -> Vec<Moved> {
        let brush = self.brush;
        // Round brushes look the same with fewer touches along the way.
        let round = matches!(brush.shape, Shape::Sphere | Shape::Ellipsoid | Shape::Capsule);
        let step = if round { (brush.radius / t::TOUCHES_PER_RADIUS).max(1) } else { 1 };
        let mut last: Option<P> = None;
        let mut boxes = Vec::new();
        for (i, p) in path.iter().enumerate() {
            let near = last.is_some_and(|l| (0..3).all(|k| (l[k] - p.at[k]).abs() < step));
            if last != Some(p.at) && (!near || i + 1 == path.len()) {
                last = Some(p.at);
                boxes.push((p.at, brush.bounds(p.at)));
            }
        }
        let mut sections: Vec<S> = Vec::new();
        for (_, b) in &boxes {
            sections.extend(sections_of(b));
        }
        sections.sort_unstable();
        sections.dedup();
        let far = &self.far;
        let done = parallel(&sections, |&s| {
            let mut v = far.get(&s).cloned().unwrap_or_else(|| Box::new([f32::MAX; 4096]));
            let mut moved = Moved { at: s, nearer: Mask::EMPTY, new: Mask::EMPTY };
            for (at, b) in &boxes {
                let low: P = std::array::from_fn(|i| b.min[i].max(s[i] * 16));
                let high: P = std::array::from_fn(|i| b.max[i].min(s[i] * 16 + 15));
                for y in low[1]..=high[1] {
                    for z in low[2]..=high[2] {
                        for x in low[0]..=high[0] {
                            let i = index_in([x, y, z]);
                            let n = brush.at([x - at[0], y - at[1], z - at[2]]);
                            if n < 1.0 && n < v[i] {
                                if v[i] == f32::MAX {
                                    moved.new.set(i, true);
                                }
                                moved.nearer.set(i, true);
                                v[i] = n;
                            }
                        }
                    }
                }
            }
            (moved, v)
        });
        let mut out = Vec::new();
        for (m, v) in done {
            if !m.nearer.is_empty() {
                self.far.insert(m.at, v);
                out.push(m);
            }
        }
        out
    }
}
pub fn sections_of(b: &Bounds) -> impl Iterator<Item = S> + use<> {
    let (a, b) = (section_of(b.min), section_of(b.max));
    (a[1]..=b[1]).flat_map(move |y| (a[2]..=b[2]).flat_map(move |z| (a[0]..=b[0]).map(move |x| [x, y, z])))
}

/// What a stroke has changed in one section.
pub struct Part {
    pub mask: Mask,
    pub states: [u32; 4096],
}
/// Where a stroke's work reads and writes.
pub struct Canvas {
    pub blocks: Arc<dyn Blocks>,
    pub states: Arc<States>,
    pub mask: Option<Arc<dyn BlockMask>>,
    /// None: everywhere.
    pub selection: Option<Arc<Selection>>,
    pub parts: HashMap<S, Box<Part>>,
    pub biomes: HashMap<S, BiomeEdit>,
    /// More was asked for than there is room for.
    pub full: bool,
}
/// One thread's view of a [`Canvas`]: reads anywhere, writes in its own section.
pub struct Here<'a> {
    pub blocks: Reader<'a>,
    pub states: &'a States,
    mask: Option<&'a dyn BlockMask>,
    selection: Option<&'a Selection>,
    part: Box<Part>,
    /// States worked out before, for tools that ask the same again and again.
    pub known: HashMap<(u32, u32), u32>,
}
impl Here<'_> {
    pub fn get(&mut self, p: P) -> u32 {
        self.blocks.get(p)
    }
    pub fn solid(&mut self, p: P) -> bool {
        self.states.is(self.blocks.get(p), is::SOLID)
    }
    /// The selection and the tool mask let this block change.
    pub fn may(&mut self, p: P) -> bool {
        self.selection.is_none_or(|s| s.contains(p)) && self.mask.is_none_or(|m| m.test(&mut self.blocks, self.states, p))
    }
    /// There is a mask, and it takes this block: painters then paint air too.
    pub fn asked(&mut self, p: P) -> bool {
        self.mask.is_some_and(|m| m.test(&mut self.blocks, self.states, p))
    }
    pub fn set(&mut self, p: P, state: u32) {
        if self.blocks.get(p) != state && self.may(p) {
            let i = index_in(p);
            self.part.mask.set(i, true);
            self.part.states[i] = state;
        }
    }
}
impl Canvas {
    /// The world as it is now round `b`, with the selection and the tool mask.
    pub fn over(cx: &Cx<'_>, b: Bounds) -> Self {
        Self { blocks: cx.game.snapshot(b), states: cx.states.clone(), mask: cx.mask.clone(), selection: (!cx.selection.is_empty()).then(|| Arc::new(cx.selection.clone())), parts: HashMap::new(), biomes: HashMap::new(), full: false }
    }
    pub fn here(&self) -> Here<'_> {
        Here {
            blocks: Reader::new(&*self.blocks),
            states: &self.states,
            mask: self.mask.as_deref(),
            selection: self.selection.as_deref(),
            part: Box::new(Part { mask: Mask::EMPTY, states: [0; 4096] }),
            known: HashMap::new(),
        }
    }
    /// `f` for every section, on several threads: it may write the blocks of its section. `keep`
    /// leaves what the stroke has written there before, else the section starts anew.
    pub fn each<T: Sync>(&mut self, items: &[T], at: impl Fn(&T) -> S, keep: bool, f: impl Fn(&mut Here<'_>, S, &T) + Sync) {
        self.full |= items.len() > t::STROKE_SECTIONS * 2;
        if self.full {
            return;
        }
        let done = {
            let this = &*self;
            let places: Vec<(S, &T)> = items.iter().map(|t| (at(t), t)).filter(|(s, _)| this.selection.as_ref().is_none_or(|sel| sel.section(*s).is_some())).collect();
            let done = parallel(&places, |(s, t)| {
                let mut h = this.here();
                f(&mut h, *s, t);
                (*s, h.part)
            });
            done
        };
        for (s, p) in done {
            match self.parts.get_mut(&s) {
                Some(old) if keep => {
                    for i in p.mask.iter() {
                        old.states[i] = p.states[i];
                    }
                    old.mask.0.iter_mut().zip(p.mask.0).for_each(|(a, b)| *a |= b);
                }
                _ if p.mask.is_empty() => drop(self.parts.remove(&s)),
                _ => drop(self.parts.insert(s, p)),
            }
        }
    }
    pub fn edit(&self, name: &str) -> Edit {
        let mut parts: Vec<(&S, &Box<Part>)> = self.parts.iter().filter(|p| !p.1.mask.is_empty()).collect();
        // Whole columns together: a chunk is copied and marked once.
        parts.sort_unstable_by_key(|(s, _)| (s[0], s[2], s[1]));
        let sections = parallel(&parts, |(s, p)| SectionEdit { at: **s, states: Cells::pack(&p.states, &p.mask), mask: p.mask.clone() });
        let mut biomes: Vec<BiomeEdit> = self.biomes.values().cloned().collect();
        biomes.sort_unstable_by_key(|b| (b.at[0], b.at[2], b.at[1]));
        Edit { name: name.into(), sections, biomes, ..Default::default() }
    }
    /// Sets a block the selection lets change, over what the stroke has set there before. The
    /// tool mask is the caller's to ask ([`Here::may`]).
    pub fn put(&mut self, p: P, state: u32, now: &mut Reader<'_>) {
        let (s, i) = (section_of(p), index_in(p));
        let known = self.parts.get(&s).is_some_and(|c| c.mask.get(i));
        if !known && now.get(p) == state || self.selection.as_ref().is_some_and(|c| !c.contains(p)) {
            return;
        }
        let part = self.parts.entry(s).or_insert_with(|| Box::new(Part { mask: Mask::EMPTY, states: [0; 4096] }));
        part.mask.set(i, true);
        part.states[i] = state;
    }
    pub fn look(&self) -> Look {
        Look::of(self.edit(""), &self.biomes)
    }
}
impl Look {
    /// How changes look: new blocks as a ghost, the ones that go as faces.
    pub fn of(mut edit: Edit, biomes: &HashMap<S, BiomeEdit>) -> Self {
        let mut gone = Selection::default();
        for s in &mut edit.sections {
            let mut air = Mask::EMPTY;
            s.mask.iter().filter(|&i| s.states.get(i) == AIR).for_each(|i| air.set(i, true));
            if !air.is_empty() {
                s.mask.0.iter_mut().zip(air.0).for_each(|(a, b)| *a &= !b);
                gone.put(s.at, air);
            }
        }
        edit.sections.retain(|s| !s.mask.is_empty());
        let mut painted = Selection::default();
        for b in biomes {
            let m = super::terrain::biome_blocks(b.1);
            painted.put(*b.0, m);
        }
        let size = edit.sections.iter().map(|s| Bounds { min: s.at, max: s.at }).reduce(|a, b| a.union(&b)).map_or([1; 3], |b| b.size().map(|n| n * 16));
        let mesh = |s: &Selection| Arc::new(mesh::build(s));
        Look { clip: (!edit.sections.is_empty()).then(|| Arc::new(Clip { edit, size, ..Default::default() })), gone: mesh(&gone), painted: mesh(&painted) }
    }
    pub fn draw(self, out: &mut Overlay) {
        if let Some(clip) = self.clip {
            out.ghosts.push(crate::api::Ghost::new(clip, [0; 3]));
        }
        for (quads, rgba) in [(self.gone, t::GONE), (self.painted, t::PAINTED)] {
            if !quads.is_empty() {
                out.regions.push(Region { quads, at: [0; 3], rgba });
            }
        }
    }
}
#[derive(Clone, Default)]
pub struct Look {
    clip: Option<Arc<Clip>>,
    gone: Arc<Vec<Quad>>,
    painted: Arc<Vec<Quad>>,
}

/// A stroke being worked out, on a thread of its own.
pub trait Work: Send {
    /// For the history.
    fn name(&self) -> String;
    /// How far from a touch it reads and writes, to the sides: whole columns are there to be read.
    fn reach(&self) -> i32;
    /// How many times as long as usual it takes for each block it reads.
    fn effort(&self) -> f64 {
        1.0
    }
    /// The stroke went on along `path`; touches of earlier steps are not repeated.
    fn step(&mut self, canvas: &mut Canvas, path: &[Touch]);
    /// The button is up.
    fn end(&mut self, _: &mut Canvas) {}
    /// Why nothing of the stroke is placed.
    fn failed(&self) -> Option<String> {
        None
    }
}
enum Message {
    Step { blocks: Option<Arc<dyn Blocks>>, path: Vec<Touch> },
    End(mpsc::Sender<Result<Edit, String>>),
}
#[derive(Default)]
struct Shared {
    look: Mutex<Look>,
    stop: AtomicBool,
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn run(mut work: Box<dyn Work>, mut canvas: Canvas, from: mpsc::Receiver<Message>, shared: Arc<Shared>) {
    let mut waiting: VecDeque<Message> = VecDeque::new();
    let mut full = false;
    loop {
        if waiting.is_empty() {
            match from.recv() {
                Ok(m) => waiting.push_back(m),
                Err(_) => return,
            }
        }
        waiting.extend(from.try_iter());
        // All steps that came meanwhile are one.
        let mut all = Vec::new();
        while let Some(Message::Step { .. }) = waiting.front() {
            if let Some(Message::Step { blocks, path }) = waiting.pop_front() {
                canvas.blocks = blocks.unwrap_or(canvas.blocks);
                all.extend(path);
            }
        }
        if shared.stop.load(Ordering::Acquire) {
            return;
        }
        if canvas.parts.len() > t::STROKE_SECTIONS || canvas.full {
            all.clear();
        }
        if !all.is_empty() {
            let began = Instant::now();
            work.step(&mut canvas, &all);
            let worked = began.elapsed();
            let look = canvas.look();
            log::debug!("{}: {} touches in {:.1} ms, shown in {:.1} ms", work.name(), all.len(), worked.as_secs_f64() * 1e3, (began.elapsed() - worked).as_secs_f64() * 1e3);
            crate::tools::brush::took(began.elapsed().as_secs_f64());
            *lock(&shared.look) = look;
        }
        if (canvas.full || canvas.parts.len() > t::STROKE_SECTIONS) && !std::mem::replace(&mut full, true) {
            crate::editor::say("This stroke is as large as it can get. Begin another one.");
        }
        if let Some(Message::End(to)) = waiting.pop_front() {
            work.end(&mut canvas);
            let _ = to.send(work.failed().map_or_else(|| Ok(canvas.edit(&work.name())), Err));
            return;
        }
    }
}
/// The longest step since it was last asked, in ms (`/buildedit brush`).
static LONGEST: Mutex<(f64, f64, u32)> = Mutex::new((0.0, 0.0, 0));
fn took(seconds: f64) {
    let mut l = lock(&LONGEST);
    *l = (l.0.max(seconds * 1e3), l.1 + seconds * 1e3, l.2 + 1);
}
/// Longest, sum and number of steps since the last call, in ms.
pub fn times() -> (f64, f64, u32) {
    std::mem::take(&mut *lock(&LONGEST))
}

struct Stroke {
    work: Option<Box<dyn Work>>,
    reach: i32,
    to: Option<mpsc::Sender<Message>>,
    shared: Arc<Shared>,
    /// Touches not sent yet, and the last one.
    path: Vec<Touch>,
    last: Option<Touch>,
    /// More that has to be in the snapshot.
    also: Option<Bounds>,
    /// What the snapshot in use covers.
    seen: Option<Bounds>,
    blocks: Option<Arc<dyn Blocks>>,
    released: bool,
}
impl Drop for Stroke {
    fn drop(&mut self) {
        // Released strokes have handed `shared` on; the others are cancelled.
        if !self.released {
            self.shared.stop.store(true, Ordering::Release);
        }
    }
}

/// The strokes of a tool: the one being drawn, and earlier ones still on their way.
#[derive(Default)]
pub struct Hand {
    strokes: VecDeque<Stroke>,
    drawing: bool,
    over: Option<(Hit, Instant)>,
    /// When the history was last busy: the client gets an edit's blocks a moment after that.
    busy: Option<Instant>,
    /// Shown until its blocks are there.
    settling: Option<(Arc<Shared>, Instant)>,
    world: u64,
    dimension: String,
    /// When the last touch came.
    touched: Option<Instant>,
}
impl Hand {
    /// The block under the mouse, called with every move of it.
    pub fn hover(&mut self, h: Option<Hit>) {
        self.over = h.map(|h| (h, Instant::now()));
    }
    /// None too when the mouse has left the world for a window.
    pub fn over(&self) -> Option<Hit> {
        self.over.filter(|o| o.1.elapsed().as_millis() < 250).map(|o| o.0)
    }
    pub fn drawing(&self) -> bool {
        self.drawing
    }
    /// A stroke is drawn, or on its way into the world.
    pub fn working(&self) -> bool {
        !self.strokes.is_empty() || self.settling.is_some()
    }
    /// Starts a stroke; touches follow with [`Hand::touch`]. One that would never end only says so.
    pub fn start(&mut self, work: Box<dyn Work>) {
        if let Some(why) = never_ends(&*work) {
            crate::editor::say(why);
            return;
        }
        self.strokes.push_back(Stroke { reach: work.reach() + 2, work: Some(work), to: None, shared: Arc::default(), path: vec![], last: None, also: None, seen: None, blocks: None, released: false });
        self.drawing = true;
        self.touched = None;
    }
    pub fn touch(&mut self, at: P, face: P, held: bool) {
        let seconds = self.touched.replace(Instant::now()).map_or(0.0, |t| t.elapsed().as_secs_f32().min(0.1));
        let Some(s) = self.strokes.back_mut().filter(|s| !s.released) else { return };
        let moved = s.last.is_none_or(|l| l.at != at);
        if !moved && !held {
            return;
        }
        let from = s.last.filter(|l| (0..3).all(|i| (l.at[i] - at[i]).abs() <= t::GAP + s.reach * 2)).map_or(at, |l| l.at);
        let line = line(from, at);
        let part = seconds / line.len() as f32;
        let touch = |at| Touch { at, face, seconds: part };
        s.path.extend(line.into_iter().skip(usize::from(moved && from != at)).map(touch));
        s.last = Some(touch(at));
    }
    /// The stroke reads these blocks too.
    pub fn also(&mut self, b: Bounds) {
        if let Some(s) = self.strokes.back_mut() {
            s.also = Some(s.also.map_or(b, |a| a.union(&b)));
        }
    }
    /// The mouse left the ground: the next touch starts afresh.
    pub fn lift(&mut self) {
        if let Some(s) = self.strokes.back_mut() {
            s.last = None;
        }
    }
    pub fn release(&mut self) {
        self.drawing = false;
        if let Some(s) = self.strokes.back_mut() {
            s.released = true;
        }
    }
    pub fn cancel(&mut self) {
        if std::mem::take(&mut self.drawing) {
            self.strokes.pop_back();
        }
    }
    /// Once a frame: hands touches to the threads and finished strokes to the history.
    pub fn tick(&mut self, cx: &mut Cx<'_>) {
        let world = crate::world::history::world();
        // Strokes not worked out yet belong to the world and dimension they were drawn in.
        if self.world != world || self.dimension != cx.dimension {
            *self = Self { world, dimension: cx.dimension.into(), over: self.over, ..Default::default() };
        }
        if cx.history.busy {
            self.busy = Some(Instant::now());
            if let Some(s) = &mut self.settling {
                s.1 = Instant::now();
            }
            return;
        }
        let quiet = self.busy.is_none_or(|b| b.elapsed().as_millis() as u64 > t::SETTLE_MS);
        if quiet {
            self.settling = None;
        }
        let Some(s) = self.strokes.front_mut() else { return };
        if s.to.is_none() && !quiet {
            return;
        }
        if s.path.is_empty() && s.to.is_none() {
            if s.released {
                self.strokes.pop_front();
            }
            return;
        }
        if !s.path.is_empty() {
            let need = s.path.iter().map(|p| Bounds { min: p.at.map(|v| v - s.reach), max: p.at.map(|v| v + s.reach) }).chain(s.also).reduce(|a, b| a.union(&b));
            let new = need.filter(|n| !s.seen.is_some_and(|b| b.contains(n.min) && b.contains(n.max))).map(|n| {
                let wide = Bounds { min: n.min.map(|v| v - 48), max: n.max.map(|v| v + 48) };
                let all = s.seen.map_or(wide, |b| b.union(&wide));
                s.seen = Some(all);
                cx.game.snapshot(all)
            });
            if new.is_some() {
                s.blocks.clone_from(&new);
            }
            let path = std::mem::take(&mut s.path);
            if let (None, Some(work), Some(blocks)) = (&s.to, s.work.take(), &new) {
                let canvas = Canvas {
                    blocks: blocks.clone(),
                    states: cx.states.clone(),
                    mask: cx.mask.clone(),
                    selection: (!cx.selection.is_empty()).then(|| Arc::new(cx.selection.clone())),
                    parts: HashMap::new(),
                    biomes: HashMap::new(),
                    full: false,
                };
                let (to, from) = mpsc::channel();
                let shared = s.shared.clone();
                std::thread::spawn(move || run(work, canvas, from, shared));
                s.to = Some(to);
            }
            if let Some(to) = &s.to {
                let _ = to.send(Message::Step { blocks: new, path });
            }
        }
        if s.released
            && let Some(s) = self.strokes.pop_front()
            && let (Some(to), Some(blocks)) = (&s.to, &s.blocks)
        {
            let (answer, edit) = mpsc::channel();
            let _ = to.send(Message::End(answer));
            self.settling = Some((s.shared.clone(), Instant::now()));
            self.busy = Some(Instant::now());
            cx.history.attempt(blocks.clone(), cx.dimension, move |_| edit.recv().unwrap_or_else(|_| Err("the tool failed".into())));
        }
    }
    /// The changes not yet in the world.
    pub fn draw(&self, out: &mut Overlay) {
        let settling = self.settling.iter().filter(|s| s.1.elapsed().as_secs_f32() < 2.0).map(|s| &s.0);
        for s in settling.chain(self.strokes.iter().map(|s| &s.shared)) {
            let look = lock(&s.look).clone();
            look.draw(out);
        }
    }
}
/// A circle over the ground, for tools that work on columns.
pub fn circle(at: P, r: i32, out: &mut Overlay) {
    let point = |a: i32| {
        let a = f64::from(a) / 48.0 * std::f64::consts::TAU;
        [f64::from(at[0]) + 0.5 + a.cos() * (f64::from(r) + 0.5), f64::from(at[1]) + 1.05, f64::from(at[2]) + 0.5 + a.sin() * (f64::from(r) + 0.5)]
    };
    out.lines.extend((0..48).map(|i| Line { from: point(i), to: point(i + 1), rgba: [255, 255, 255, 255], width: 2.5 }));
    out.cuboid(at.map(|v| f64::from(v) - 0.01), at.map(|v| f64::from(v) + 1.01), [255, 255, 255, 255], 2.0);
}
/// The faces of a brush, made again only when it changes.
#[derive(Default)]
pub struct Preview(Option<(Brush, Arc<Vec<Quad>>)>);
impl Preview {
    pub fn update(&mut self, brush: Brush) {
        if self.0.as_ref().is_none_or(|p| p.0 != brush) {
            // A very large one is only its box.
            let blocks = if f64::from(brush.radius).powi(2) * f64::from(brush.tall()) > t::PREVIEWED { Default::default() } else { brush.blocks([0; 3]) };
            self.0 = Some((brush, Arc::new(mesh::build(&blocks))));
        }
    }
    /// `faint`: what it will do is shown under it.
    pub fn draw(&self, at: P, faint: bool, out: &mut Overlay) {
        if let Some((brush, quads)) = &self.0 {
            if quads.is_empty() {
                let b = brush.bounds(at);
                out.cuboid(b.min.map(f64::from), b.max.map(|v| f64::from(v) + 1.0), [255, 255, 255, 255], 2.0);
            }
            out.regions.push(Region { quads: quads.clone(), at, rgba: if faint { t::BRUSH_FAINT } else { t::BRUSH } });
        }
    }
}

/// A tool that works along strokes of a brush.
pub trait BrushTool: Default + Clone + Send + Keep {
    const ID: &'static str;
    /// What it does, for its hover card and the status bar.
    const ABOUT: crate::api::About;
    const NAME: &'static str;
    const KEY: Option<egui::Key> = None;
    /// Goes on while the mouse rests with its button down.
    const HOLDS: bool = false;
    fn brush(&mut self) -> &mut Brush;
    /// As [`Tool::blocks`].
    fn blocks(&mut self) -> Option<&mut dyn crate::api::Shares> {
        None
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>);
    /// The work of a stroke that starts at `at`; None if it cannot start.
    fn work(&mut self, at: Hit, cx: &mut Cx<'_>) -> Option<Box<dyn Work>>;
    /// The middle of the brush for a block under the mouse.
    fn middle(&self, h: Hit) -> P {
        h.pos
    }
    /// The brush as it is shown; None shows nothing.
    fn shown(&mut self) -> Option<Brush> {
        Some(*self.brush())
    }
    /// A stroke is over.
    fn done(&mut self) {}
    /// Each frame with the mouse over the world.
    fn hover(&mut self, _: Option<Hit>, _: &mut Cx<'_>) {}
    fn extra(&self, _: Option<Hit>, _: &mut Overlay) {}
    /// It shows itself what the brush covers: the brush's own faces would hide that.
    fn shows(&self) -> bool {
        false
    }
    /// As [`Tool::lists_blocks`].
    const LISTS: bool = false;
    /// Shows what a click would do while the mouse only rests there.
    const TRIES: bool = false;
    /// It goes over whole surfaces now instead of under the brush.
    fn whole(&self) -> Option<Surface> {
        None
    }
    /// The blocks it lays: a surface painted with them before is still one.
    fn lays(&mut self, _: &Cx<'_>) -> Vec<u32> {
        vec![]
    }
    /// A quick click of the other button does too: nothing is painted by it.
    fn marks(&self) -> bool {
        false
    }
    #[cfg(test)]
    fn ends(&self) -> Vec<glam::DVec3> {
        vec![]
    }
    /// The mouse before the brush gets it: true if it was for something else, a point for example.
    fn takes(&mut self, _: &Pointer, _: &mut Cx<'_>) -> bool {
        false
    }
    fn pressed(&mut self, _: egui::Key, _: egui::Modifiers, _: &mut Cx<'_>) -> bool {
        false
    }
}
#[derive(Default)]
pub struct Brushed<T> {
    pub tool: T,
    hand: Hand,
    preview: Preview,
    tried: Later<Look>,
}
/// Why a stroke of `work` is not even begun, if it would take for ever.
fn never_ends(work: &dyn Work) -> Option<String> {
    let wide = f64::from(work.reach().max(0)) * 2.0 + 1.0;
    crate::editor::too_large(wide * wide * wide.min(f64::from(t::HIGH)) * work.effort(), t::READ_BLOCKS)
}
impl<T: BrushTool + 'static> Brushed<T> {
    /// What painting all of the surface at `h` takes: to be run on any thread.
    fn covering(&mut self, h: Hit, cx: &mut Cx<'_>) -> Option<impl FnOnce() -> (Canvas, String) + Send + use<T>> {
        let surface = self.tool.whole()?;
        let also = self.tool.lays(cx);
        let mut tool = self.tool.clone();
        // One touch fills a section.
        *tool.brush() = Brush { shape: Shape::Cube, radius: 8, height: 8 };
        let mut work = tool.work(h, cx)?;
        let around = surface.around(h.pos, h.face);
        let mut canvas = Canvas::over(cx, Bounds { min: around.min.map(|v| v - 2), max: around.max.map(|v| v + 2) });
        Some(move || {
            let mut all = surface.find(&*canvas.blocks, &canvas.states, h.pos, h.face, &also).blocks;
            if let Some(own) = &canvas.selection {
                all.join((**own).clone(), Join::Intersect);
            }
            let path: Vec<Touch> = all.sections().map(|(s, _)| Touch { at: s.map(|v| v * 16 + 8), face: h.face, seconds: 0.05 }).collect();
            canvas.selection = Some(Arc::new(all));
            if !path.is_empty() {
                work.step(&mut canvas, &path);
            }
            (canvas, work.name())
        })
    }
    /// Works out what a click here would do.
    fn try_out(&mut self, h: Hit, cx: &mut Cx<'_>) {
        if self.tool.whole().is_some() {
            let q = question(&(h.pos, h.face, serde_json::to_string(&self.settings()).ok(), *cx.active, cx.selection.bounds(), cx.history.runs, cx.history.busy, cx.mask.as_ref().map(|m| Arc::as_ptr(m).cast::<()>() as usize)));
            if self.tried.is(q) {
                return;
            }
            let Some(f) = self.covering(h, cx) else {
                self.tried = Later::default();
                return;
            };
            self.tried.ask(q, false, move || f().0.look());
            return;
        }
        let brush = *self.tool.brush();
        let wide = f64::from(brush.radius) * 2.0 + 1.0;
        let large = wide * wide * (f64::from(brush.tall()) * 2.0 + 1.0);
        if large > t::TRIED {
            self.tried = Later::default();
            return;
        }
        let q = question(&(h.pos, h.face, serde_json::to_string(&self.settings()).ok(), cx.selection.bounds(), cx.history.runs, cx.history.busy, cx.mask.as_ref().map(|m| Arc::as_ptr(m).cast::<()>() as usize)));
        if self.tried.is(q) {
            return;
        }
        // What a click would refuse, or take long for, is not tried either.
        let work = self.tool.work(h, cx).filter(|w| large * w.effort() <= t::TRIED && never_ends(&**w).is_none());
        let Some(mut work) = work else {
            self.tried = Later::default();
            return;
        };
        let at = self.tool.middle(h);
        let far = work.reach() + 2;
        let blocks = cx.game.snapshot(Bounds { min: at.map(|v| v - far), max: at.map(|v| v + far) });
        let mut canvas = Canvas { blocks, states: cx.states.clone(), mask: cx.mask.clone(), selection: (!cx.selection.is_empty()).then(|| Arc::new(cx.selection.clone())), parts: HashMap::new(), biomes: HashMap::new(), full: false };
        self.tried.ask(q, false, move || {
            work.step(&mut canvas, &[Touch { at, face: h.face, seconds: 0.05 }]);
            canvas.look()
        });
    }
}
impl<T: BrushTool + 'static> Tool for Brushed<T> {
    fn blocks(&mut self) -> Option<&mut dyn crate::api::Shares> {
        self.tool.blocks()
    }
    fn id(&self) -> &'static str {
        T::ID
    }
    fn lists_blocks(&self) -> bool {
        T::LISTS
    }
    fn describe(&self) -> crate::api::About {
        T::ABOUT
    }
    fn clicks(&self) -> bool {
        self.tool.marks()
    }
    #[cfg(test)]
    fn ends(&self) -> Vec<glam::DVec3> {
        self.tool.ends()
    }
    fn name(&self) -> &'static str {
        T::NAME
    }
    fn key(&self) -> Option<egui::Key> {
        T::KEY
    }
    fn settings(&self) -> serde_json::Value {
        Keeper::save(&mut self.tool.clone())
    }
    fn set_settings(&mut self, v: &serde_json::Value) {
        Keeper::load(&mut self.tool, v);
    }
    fn pressed(&mut self, key: egui::Key, m: egui::Modifiers, cx: &mut Cx<'_>) -> bool {
        self.tool.pressed(key, m, cx)
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        self.tool.options(ui, cx);
    }
    fn each_frame(&mut self, cx: &mut Cx<'_>) {
        self.hand.tick(cx);
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        self.hand.hover(e.hit);
        self.tool.hover(e.hit, cx);
        if !self.hand.drawing() && self.tool.takes(&e, cx) {
            self.tried = Later::default();
            self.hand.hover(None);
            return self.hand.tick(cx);
        }
        match (e.phase, e.hit) {
            (Phase::Hover, Some(h)) if T::TRIES => self.try_out(h, cx),
            (Phase::Press, Some(h)) if self.tool.whole().is_some() => {
                self.tried = Later::default();
                if let Some(f) = self.covering(h, cx) {
                    let seen = cx.game.snapshot(Bounds { min: h.pos, max: h.pos });
                    cx.history.attempt(seen, cx.dimension, move |_| {
                        let (canvas, name) = f();
                        Ok(canvas.edit(&name))
                    });
                }
            }
            (Phase::Press, Some(h)) => {
                if let Some(why) = self.tool.brush().too_large() {
                    crate::editor::say(why);
                } else if let Some(w) = self.tool.work(h, cx) {
                    self.hand.start(w);
                    self.hand.touch(self.tool.middle(h), h.face, true);
                }
            }
            (Phase::Drag, Some(h)) => self.hand.touch(self.tool.middle(h), h.face, T::HOLDS),
            (Phase::Drag, None) => self.hand.lift(),
            (Phase::Release, _) => {
                self.hand.release();
                self.tool.done();
            }
            (Phase::Cancel, _) => {
                self.hand.cancel();
                self.tool.done();
            }
            _ => {}
        }
        self.hand.tick(cx);
        if let Some(b) = self.tool.shown().filter(|_| self.tool.whole().is_none()) {
            self.preview.update(b);
        } else {
            self.preview = Preview::default();
        }
    }
    fn draw(&self, out: &mut Overlay) {
        self.hand.draw(out);
        if let Some(h) = self.hand.over()
            && !self.hand.drawing()
        {
            let tried = self.tried.now().filter(|_| T::TRIES && !self.hand.working());
            if let Some(l) = &tried {
                Look::clone(l).draw(out);
            }
            if !self.tool.shows() {
                self.preview.draw(self.tool.middle(h), tried.is_some(), out);
            }
        }
        self.tool.extra(self.hand.over(), out);
    }
}

/// The blocks of `m` in section `s`.
pub fn blocks_of(s: S, m: &Mask) -> impl Iterator<Item = P> + '_ {
    m.iter().map(move |i| block_at(s, i))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    #[test]
    fn sizes_of_the_shapes() {
        let n = |shape| {
            let mut s = Selection::default();
            stroke(shape, 2, [0; 3], [0; 3], &mut s);
            s.count()
        };
        // Sphere: x² + y² + z² < 6.25.
        assert_eq!([n(Shape::Sphere), n(Shape::Cube), n(Shape::Octahedron)], [81, 125, 25]);
        for &shape in Shape::ALL {
            let b = Brush { shape, radius: 4, height: 7 };
            let all = b.blocks([3, 4, 5]).bounds().unwrap();
            let own = b.bounds([3, 4, 5]);
            assert!(own.contains(all.min) && own.contains(all.max), "{shape:?}");
        }
    }
    #[test]
    fn a_sweep_covers_the_same_blocks_as_its_touches() {
        for shape in [Shape::Sphere, Shape::Cube, Shape::Cone] {
            let brush = Brush { shape, radius: 3, height: 4 };
            let path: Vec<Touch> = line([-20, 3, 5], [14, 9, 30]).into_iter().map(|at| Touch { at, face: [0, 1, 0], seconds: 0.0 }).collect();
            let mut s = Swept::new(brush);
            let mut new = 0;
            for part in path.chunks(5) {
                new += s.add(part).iter().map(|m| m.new.count()).sum::<u32>();
            }
            let mut all = Selection::default();
            path.iter().for_each(|p| all.join(brush.blocks(p.at), crate::world::mask::Join::Add));
            assert_eq!(u64::from(new), all.count(), "{shape:?}");
        }
    }
}
