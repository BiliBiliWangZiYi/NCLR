//! Operations that change the selected blocks, each worked out from the blocks around them.
use crate::editor::form::Hint;
use crate::editor::form;
use crate::api::{Cx, Lay, Operation};
use crate::masks::SIDES;
use crate::ops::files::Fetch;
use crate::tools::keep::{BlockList, Keeper, Values, choices};
use crate::tools::terrain::materials::retype;
use crate::tools::terrain::noise_painter::NoisePainter;
use crate::world::blocks::Reader;
use crate::world::clip::Clip;
use crate::world::edit::{Builder, Edit, Tile};
use crate::world::history::Act;
use crate::world::mask::Selection;
use crate::world::states::{States, is};
use crate::world::{AIR, P, block_at};
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};

pub fn all() -> Vec<Box<dyn Operation>> {
    let mut all: Vec<Box<dyn Operation>> = Vec::new();
    all.extend(Part::ALL.iter().map(|p| Box::new(Fill(*p)) as Box<dyn Operation>));
    let simple = |id, name, what, make| Box::new(Simple { id, name, what, make }) as Box<dyn Operation>;
    all.push(simple("fill_nearest", "Fill nearest", "Fills the empty places of the selection with the nearest block, which continues what is there.", |cx| compute(cx, "Fill nearest", nearest)));
    all.push(Box::<Replace>::default());
    all.push(Box::<TypeReplace>::default());
    all.push(Box::<PaletteReplace>::default());
    all.push(Box::<NoiseFill>::default());
    all.push(Box::<Biome>::default());
    all.push(Box::<super::shade::Autoshade>::default());
    all.push(simple("drain", "Drain", "Takes the water and lava out of the selection, also out of waterlogged blocks.", |cx| each(cx, "Drain", |s, _, _, old| drained(s, old))));
    all.push(simple("waterlog", "Waterlog", "Fills every block in the selection that can hold water, such as stairs, slabs and fences.", |cx| each(cx, "Waterlog", |s, _, _, old| watered(s, old))));
    all.push(Box::new(Snow { radius: 3 }));
    all.push(Box::<Fall>::default());
    all.push(simple("trigger_updates", "Trigger updates", "Tells the blocks that their neighbours changed, so that fences join, sand falls and water flows.", |cx| cx.history.act(cx.selection, Act::Update, cx.dimension)));
    all.push(simple("trigger_updates_tick", "Trigger updates & tick", "Triggers updates and also lets each block tick once, for blocks that wait for a tick, such as plants and fluids.", |cx| cx.history.act(cx.selection, Act::Tick, cx.dimension)));
    all.push(simple("hollow", "Hollow", "Clears the inside of solid shapes and keeps a shell one block thick. Useful for walls and to save blocks.", |cx| {
        compute(cx, "Hollow", |w| {
            let open = w.open();
            w.collect(|w, p, old| (w.solid(old) && !shell(&open, w, p)).then_some(AIR))
        })
    }));
    all.push(simple("fill_gaps", "Fill gaps", "Fills the closed holes inside a shape with the blocks in hand. Openings to the outside stay open.", |cx| {
        let with = selected(cx);
        compute(cx, "Fill gaps", move |w| {
            let open = w.open();
            w.collect(|w, p, old| (!w.solid(old) && !open.contains(&p)).then(|| with.at(p)))
        })
    }));
    all.push(simple("fill_unreachable", "Fill unreachable", "Fills everything that air from outside cannot reach, the inside of solid parts as well. The visible shell stays as it is.", |cx| {
        let with = selected(cx);
        compute(cx, "Fill unreachable", move |w| {
            let open = w.open();
            w.collect(|w, p, old| if w.solid(old) { !shell(&open, w, p) } else { !open.contains(&p) }.then(|| with.at(p)))
        })
    }));
    all.push(Box::<super::shade::Field>::default());
    all.push(Box::<super::analyze::Analyze>::default());
    all.push(Box::<super::rebuild::Rebuild>::default());
    all
}

/// The selection and the blocks under it, on the operation's own thread.
pub struct Work<'a> {
    pub at: Selection,
    pub read: Reader<'a>,
    pub states: std::sync::Arc<States>,
}
impl Work<'_> {
    pub fn cells(&self) -> Vec<P> {
        self.at.sections().flat_map(|(s, m)| m.iter().map(move |i| block_at(s, i))).collect()
    }
    fn solid(&self, state: u32) -> bool {
        !self.states.is(state, is::AIR | is::FLUID)
    }
    /// The open cells of the selection that can be reached from outside it.
    fn open(&mut self) -> HashSet<P> {
        let mut open = HashSet::new();
        let mut next: VecDeque<P> = VecDeque::new();
        for p in self.cells() {
            let state = self.read.get(p);
            if !self.solid(state) && around(p).any(|n| !self.at.contains(n)) && open.insert(p) {
                next.push_back(p);
            }
        }
        while let Some(p) = next.pop_front() {
            for n in around(p) {
                if self.at.contains(n) && !open.contains(&n) {
                    let state = self.read.get(n);
                    if !self.solid(state) {
                        open.insert(n);
                        next.push_back(n);
                    }
                }
            }
        }
        open
    }
    fn collect(&mut self, mut f: impl FnMut(&mut Self, P, u32) -> Option<u32>) -> Builder {
        let mut out = Builder::default();
        for p in self.cells() {
            let old = self.read.get(p);
            if let Some(new) = f(self, p, old).filter(|n| *n != old) {
                out.set(p, new);
            }
        }
        out
    }
}
fn around(p: P) -> impl Iterator<Item = P> {
    SIDES.iter().map(move |d| std::array::from_fn(|i| p[i] + d[i]))
}
/// Seen from outside: at the selection's edge, or beside an open cell.
fn shell(open: &HashSet<P>, w: &Work<'_>, p: P) -> bool {
    around(p).any(|n| !w.at.contains(n) || open.contains(&n))
}
/// Works out an edit of the selection that keeps to the tool mask.
pub fn compute(cx: &mut Cx<'_>, name: &'static str, f: impl FnOnce(&mut Work<'_>) -> Builder + Send + 'static) {
    let Some(b) = cx.selection.bounds() else {
        crate::editor::say("Select blocks first");
        return;
    };
    let (at, states, mask) = (cx.selection.clone(), cx.states.clone(), cx.mask.clone());
    let blocks = cx.game.snapshot(b);
    cx.history.compute(blocks, cx.dimension, move |world| {
        let mut w = Work { at, read: Reader::new(world), states: states.clone() };
        let made = f(&mut w);
        let Some(mask) = mask else { return made.finish(name) };
        let (mut read, mut out) = (Reader::new(world), Builder::default());
        for p in w.cells() {
            if let Some(s) = made.get(p).filter(|_| mask.test(&mut read, &states, p)) {
                out.set(p, s);
            }
        }
        out.finish(name)
    });
}
/// The same for one block after the other.
fn each(cx: &mut Cx<'_>, name: &'static str, mut f: impl FnMut(&States, &mut Reader<'_>, P, u32) -> Option<u32> + Send + 'static) {
    compute(cx, name, move |w| {
        let states = w.states.clone();
        w.collect(|w, p, old| f(&states, &mut w.read, p, old))
    });
}

struct Simple {
    id: &'static str,
    name: &'static str,
    what: &'static str,
    make: fn(&mut Cx<'_>),
}
impl Operation for Simple {
    fn id(&self) -> &'static str {
        self.id
    }
    fn describe(&self) -> &'static str {
        self.what
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        (self.make)(cx);
    }
}

choices! {
    pub enum Part {
        Whole = "Fill",
        Outline = "Fill outline",
        Walls = "Fill walls",
        Top = "Fill top",
        Bottom = "Fill bottom",
    }
}
impl Part {
    fn has(self, at: &Selection, p: P) -> bool {
        let bare = |sides: &[P]| sides.iter().any(|d| !at.contains(std::array::from_fn(|i| p[i] + d[i])));
        match self {
            Part::Whole => true,
            Part::Outline => bare(&SIDES),
            Part::Walls => bare(&SIDES[2..]),
            Part::Top => bare(&SIDES[1..2]),
            Part::Bottom => bare(&SIDES[..1]),
        }
    }
}
/// The blocks in hand over the selection.
fn selected(cx: &Cx<'_>) -> Lay {
    cx.selection.bounds().map_or_else(|| cx.lay(), |b| cx.lay().within(b))
}
/// The whole selection becomes the blocks in hand.
pub fn fill(cx: &mut Cx<'_>) {
    let (lay, edit) = (cx.lay(), Edit::fill("Fill", cx.selection, *cx.active));
    if lay.plain() {
        return cx.history.run(edit, cx.dimension);
    }
    let Some(b) = cx.selection.bounds() else { return crate::editor::say("Select blocks first") };
    let blocks = cx.game.snapshot(b);
    cx.history.compute(blocks, cx.dimension, move |_| lay.edit(edit));
}
struct Fill(Part);
impl Operation for Fill {
    fn id(&self) -> &'static str {
        ["fill", "fill_outline", "fill_walls", "fill_top", "fill_bottom"][self.0 as usize]
    }
    fn describe(&self) -> &'static str {
        ["Fills the whole selection with the block in hand.", "Fills only the shell of the selection, on all sides.", "Fills the outer walls of the selection and leaves floor and roof.", "Fills only the topmost layer of the selection, like a floor or a roof.", "Fills only the lowest layer of the selection, like a floor."][self.0 as usize]
    }
    fn name(&self) -> &'static str {
        self.0.name()
    }
    fn key(&self) -> &'static str {
        if self.0 == Part::Whole { "ctrl+f" } else { "" }
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        if cx.mix.on() {
            return crate::mix::window(ui, cx);
        }
        let mut state = *cx.active;
        form::row(ui, "Block", |ui| {
            crate::editor::widgets::slot(ui, cx, "fill with", &mut state);
            ui.add(egui::Label::new(crate::editor::widgets::name(cx.states, state)).truncate());
        });
        // Which way stairs face, for example.
        let states = cx.states.clone();
        form::form(|| crate::editor::widgets::properties(ui, &states, &mut state));
        *cx.active = state;
        cx.mix.follow(state);
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let (lay, part, at) = (selected(cx), self.0, cx.selection.clone());
        if part == Part::Whole && cx.mask.is_none() {
            // Millions of blocks at once, without looking at each.
            return fill(cx);
        }
        each(cx, self.0.name(), move |_, _, p, _| part.has(&at, p).then(|| lay.at(p)));
    }
}

/// Each open cell takes the block nearest to it, by distances from the source block.
fn nearest(w: &mut Work<'_>) -> Builder {
    let mut heap = BinaryHeap::new();
    let mut from: HashMap<P, (i64, P)> = HashMap::new();
    for p in w.cells() {
        let state = w.read.get(p);
        if w.solid(state) {
            from.insert(p, (0, p));
            heap.push((std::cmp::Reverse(0), p, p));
        }
    }
    while let Some((std::cmp::Reverse(d), p, source)) = heap.pop() {
        if from.get(&p).is_none_or(|f| f.0 < d || f.1 != source) {
            continue;
        }
        for n in around(p).filter(|n| w.at.contains(*n)) {
            let d: i64 = (0..3).map(|i| i64::from(n[i] - source[i]).pow(2)).sum();
            if from.get(&n).is_none_or(|f| d < f.0) {
                from.insert(n, (d, source));
                heap.push((std::cmp::Reverse(d), n, source));
            }
        }
    }
    let mut out = Builder::default();
    for (p, (d, source)) in from {
        if d > 0 {
            out.set(p, w.read.get(source));
        }
    }
    out
}

/// Blocks to look for: any state of theirs, or the states as chosen.
fn sought(list: &BlockList, exact: bool, states: &States) -> HashSet<u32> {
    list.states().iter().flat_map(|s| if exact { vec![*s] } else { states.of(*s).map_or_else(Vec::new, |b| b.states.clone()) }).collect()
}
/// One of several blocks by their shares, the same for a place every time.
fn pick(list: &BlockList, p: P) -> Option<u32> {
    let all: f32 = list.0.iter().map(|b| b.1.max(0.0)).sum();
    let mut at = crate::noise::white(p, 7) * all;
    list.0.iter().find(|b| {
        at -= b.1.max(0.0);
        at < 0.0
    }).or(list.0.last()).map(|b| b.0.state)
}
/// Adds all blocks of a tag to a list.
fn add_tag(ui: &mut egui::Ui, cx: &Cx<'_>, salt: &str, list: &mut BlockList) {
    let mut names: Vec<String> = cx.states.tags.keys().cloned().collect();
    names.sort();
    if let Some(i) = crate::editor::widgets::search(ui, salt, "Add tag...", &names) {
        for b in crate::editor::widgets::tagged(&cx.states.clone(), &names[i]) {
            if !list.states().contains(&b) {
                list.0.push((crate::tools::keep::Chosen::new(b, cx.states), 1.0));
            }
        }
    }
}

#[derive(Default)]
pub struct Replace {
    from: BlockList,
    to: BlockList,
    exact: bool,
    copy: bool,
    begun: bool,
}
impl Operation for Replace {
    fn id(&self) -> &'static str {
        "replace"
    }
    fn describe(&self) -> &'static str {
        "Swaps one kind of block in the selection for another, or for a mix."
    }
    fn name(&self) -> &'static str {
        "Replace"
    }
    fn key(&self) -> &'static str {
        "ctrl+r"
    }
    fn verb(&self) -> &'static str {
        "Replace"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        if !std::mem::replace(&mut self.begun, true) {
            self.copy = true;
            self.to = BlockList(vec![(crate::tools::keep::Chosen::new(*cx.active, cx.states), 100.0)]);
        }
        ui.label("From");
        self.from.options(ui, cx, "replace from", Values::None);
        add_tag(ui, cx, "replace tag", &mut self.from);
        ui.separator();
        ui.label("To");
        self.to.options(ui, cx, "replace to", Values::Percent);
        ui.separator();
        form::check(ui, &mut self.copy, "Copy properties").hint("The new block faces as the old one did");
        form::check(ui, &mut self.exact, "Exact state").hint("Only blocks with just these properties");
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        self.from.find(cx.states);
        self.to.find(cx.states);
        if self.from.0.is_empty() || self.to.0.is_empty() {
            return crate::editor::say("Choose the blocks to replace, and the new ones");
        }
        let (from, to, copy) = (sought(&self.from, self.exact, cx.states), self.to.clone(), self.copy);
        each(cx, "Replace", move |s, _, p, old| from.contains(&old).then(|| pick(&to, p)).flatten().map(|new| if copy { s.alike(old, new) } else { new }));
    }
}

/// Oak to birch: every shape of one material becomes the same shape of the other.
#[derive(Default)]
pub struct TypeReplace {
    pair: Option<[u32; 2]>,
}
impl Operation for TypeReplace {
    fn id(&self) -> &'static str {
        "type_replace"
    }
    fn describe(&self) -> &'static str {
        "Changes the material of the selection and keeps every shape: oak stairs become stone stairs."
    }
    fn name(&self) -> &'static str {
        "Type replace"
    }
    fn verb(&self) -> &'static str {
        "Replace"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let active = *cx.active;
        let pair = self.pair.get_or_insert([active, active]);
        for (name, salt, block) in [("From", "type from", 0), ("To", "type to", 1)] {
            form::row(ui, name, |ui| {
                crate::editor::widgets::slot(ui, cx, salt, &mut pair[block]);
                ui.label(crate::editor::widgets::name(cx.states, pair[block]));
            });
        }
        form::note(ui, "Any shape of a material stands for all of it: its stairs, slabs, logs, doors...");
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let Some([from, to]) = self.pair else { return };
        // The blocks whose own shape in the first material is themselves.
        let mut known: HashMap<u32, Option<u32>> = HashMap::new();
        each(cx, "Type replace", move |s, _, _, old| {
            *known.entry(old).or_insert_with(|| (old != AIR && retype(s, old, from) == Some(old)).then(|| retype(s, old, to)).flatten())
        });
    }
}

/// Several replacements in one go: the first block of one list by the first of the other.
#[derive(Default)]
pub struct PaletteReplace {
    pairs: Vec<[u32; 2]>,
    coming: Option<std::sync::mpsc::Receiver<Vec<(u32, u64)>>>,
}
impl Operation for PaletteReplace {
    fn id(&self) -> &'static str {
        "palette_replace"
    }
    fn describe(&self) -> &'static str {
        "Swaps a whole set of blocks for another set at once, each for its partner."
    }
    fn name(&self) -> &'static str {
        "Palette replace"
    }
    fn verb(&self) -> &'static str {
        "Replace"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        if let Some(all) = self.coming.as_ref().and_then(|c| c.try_recv().ok()) {
            self.coming = None;
            for (b, _) in all.into_iter().filter(|(b, _)| *b != AIR).take(64) {
                if !self.pairs.iter().any(|p| cx.states.states.get(p[0] as usize).map(|s| s.block) == cx.states.states.get(b as usize).map(|s| s.block)) {
                    self.pairs.push([b, b]);
                }
            }
        }
        if self.pairs.is_empty() {
            form::note(ui, "List the blocks of the selection, then click the right one of a pair to choose what comes in its place.");
        }
        let mut gone = None;
        egui::ScrollArea::vertical().max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
            for (i, pair) in self.pairs.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    crate::editor::widgets::slot(ui, cx, ("palette from", i), &mut pair[0]);
                    ui.label("to");
                    crate::editor::widgets::slot(ui, cx, ("palette to", i), &mut pair[1]);
                    if pair[0] == pair[1] {
                        ui.weak("Stays");
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if form::small(ui, "close", "Remove", "Takes this pair out of the list.").clicked() {
                            gone = Some(i);
                        }
                    });
                });
            }
        });
        if let Some(i) = gone {
            self.pairs.remove(i);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("List selected blocks").hint("One pair for each kind of block in the selection. Pairs you leave alone change nothing.").clicked() {
                self.coming = super::analyze::count(cx);
            }
            if ui.button("Add a pair").hint("One more block to replace, and the block that comes in its place.").clicked() {
                self.pairs.push([*cx.active; 2]);
            }
            if !self.pairs.is_empty() && ui.button("Clear").clicked() {
                self.pairs.clear();
            }
        });
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let pairs: HashMap<u32, u32> = self.pairs.iter().filter(|[a, b]| a != b).filter_map(|[a, b]| Some((cx.states.states.get(*a as usize)?.block, *b))).collect();
        each(cx, "Palette replace", move |s, _, _, old| Some(s.alike(old, *pairs.get(&s.states.get(old as usize)?.block)?)));
    }
}

#[derive(Default)]
pub struct NoiseFill(NoisePainter);
impl Operation for NoiseFill {
    fn id(&self) -> &'static str {
        "noise_fill"
    }
    fn describe(&self) -> &'static str {
        "Fills the selection with a mix of blocks in natural patches."
    }
    fn name(&self) -> &'static str {
        "Noise fill"
    }
    fn verb(&self) -> &'static str {
        "Fill"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let now = Keeper::save(&mut self.0);
        // The noise painter's own presets.
        if let Some(v) = crate::editor::presets::row(ui, "noise_painter", &now) {
            Keeper::load(&mut self.0, &v);
        }
        self.0.mixture(ui, cx);
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let f = self.0.filler(cx.states);
        each(cx, "Noise fill", move |_, _, p, _| f(p));
    }
}

#[derive(Default)]
pub struct Biome {
    chosen: Option<u16>,
}
impl Operation for Biome {
    fn id(&self) -> &'static str {
        "set_biome"
    }
    fn describe(&self) -> &'static str {
        "Gives the selection another biome, which changes the colour of grass, leaves and water."
    }
    fn name(&self) -> &'static str {
        "Set biome"
    }
    fn verb(&self) -> &'static str {
        "Set"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let all = cx.game.biomes();
        let shown = self.chosen.and_then(|i| all.get(usize::from(i))).cloned().unwrap_or("Choose a biome".into());
        if let Some(i) = crate::editor::widgets::search(ui, "set biome", &shown, &all) {
            self.chosen = Some(i as u16);
        }
        form::note(ui, "Biomes are kept for cubes of 4 blocks");
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        match self.chosen {
            Some(b) => cx.history.run(Edit::set_biomes("Set biome", cx.selection, b), cx.dimension),
            None => crate::editor::say("Choose a biome"),
        }
    }
}

fn drained(s: &States, old: u32) -> Option<u32> {
    let id = s.of(old)?.id.as_str();
    // Plants that are water themselves go with it.
    if ["minecraft:water", "minecraft:bubble_column", "minecraft:kelp", "minecraft:kelp_plant", "minecraft:seagrass", "minecraft:tall_seagrass"].contains(&id) {
        return Some(AIR);
    }
    s.is(old, is::WATERLOGGED).then(|| s.with(old, "waterlogged", "false")).flatten()
}
fn watered(s: &States, old: u32) -> Option<u32> {
    if s.is(old, is::AIR) {
        return s.block("water").map(|b| b.default);
    }
    s.with(old, "waterlogged", "true")
}

/// Snow in 1 to 8 layers on the ground, its height the ground's own, blurred.
pub struct Snow {
    radius: i32,
}
impl Operation for Snow {
    fn id(&self) -> &'static str {
        "smoothsnow"
    }
    fn describe(&self) -> &'static str {
        "Lays snow of matching height on the ground, so that slopes look soft."
    }
    fn name(&self) -> &'static str {
        "Smooth snow"
    }
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        form::slider(ui, &mut self.radius, 1..=8, "Radius").hint("How far the ground around a block shapes the snow on it");
        form::note(ui, "Only air above solid ground becomes snow");
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        let r = self.radius.max(1);
        let columns = cx.selection.bounds().map_or(0.0, |b| f64::from(b.size()[0]) * f64::from(b.size()[2]));
        if columns * (2.0 * f64::from(r) + 1.0).powi(2) > 4e9 {
            return crate::editor::say(crate::editor::TOO_LONG);
        }
        compute(cx, "Smoothsnow", move |w| {
            let Some(snow) = w.states.block("snow").map(|b| b.default) else { return Builder::default() };
            // The highest ground of each column with air of the selection on it.
            let mut top: HashMap<(i32, i32), i32> = HashMap::new();
            for p in w.cells() {
                let below = w.read.get([p[0], p[1] - 1, p[2]]);
                if w.read.get(p) == AIR && w.states.is(below, is::FULL) {
                    let t = top.entry((p[0], p[2])).or_insert(p[1]);
                    *t = p[1].max(*t);
                }
            }
            let mut out = Builder::default();
            for (&(x, z), &y) in &top {
                let near = (-r..=r).flat_map(|dx| (-r..=r).map(move |dz| (x + dx, z + dz))).filter_map(|c| top.get(&c));
                // A cliff's edge is no slope.
                let near: Vec<i32> = near.copied().filter(|v| (v - y).abs() <= r).collect();
                let mean = near.iter().sum::<i32>() as f32 / near.len() as f32;
                let layers = (((mean - y as f32) + 0.5) * 8.0).round().clamp(1.0, 8.0) as i32;
                if let Some(s) = w.states.with(snow, "layers", &layers.to_string()) {
                    out.set([x, y, z], s);
                }
            }
            out
        });
    }
}

/// Every block falls within the selection, with its data.
#[derive(Default)]
pub struct Fall {
    fetch: Fetch,
    wait: bool,
}
impl Operation for Fall {
    fn id(&self) -> &'static str {
        "simulate_gravity"
    }
    fn describe(&self) -> &'static str {
        "Lets the selected blocks fall until they lie on something. Good for ruins and rubble."
    }
    fn name(&self) -> &'static str {
        "Simulate gravity"
    }
    fn options(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        // Block data is only known to the server: it comes a tick later. Asked for only then, so it is never old.
        if self.wait {
            self.fetch.show(ui, cx, true);
        }
        ui.label("All selected blocks fall down onto the lowest ones, chests keep their items");
        if self.wait && self.fetch.got.is_some() {
            self.run(cx);
        }
    }
    fn run(&mut self, cx: &mut Cx<'_>) {
        self.wait = self.fetch.got.is_none();
        if let Some((clip, at)) = self.fetch.got.take() {
            cx.history.run(fallen(&clip).moved(at), cx.dimension);
            self.fetch = Fetch::default();
        }
    }
}
fn fallen(clip: &Clip) -> Edit {
    let mut columns: HashMap<(i32, i32), Vec<(i32, u32)>> = HashMap::new();
    crate::files::cells(clip).for_each(|(p, s)| columns.entry((p[0], p[2])).or_default().push((p[1], s)));
    let (mut out, mut to) = (Builder::default(), HashMap::new());
    for ((x, z), mut cells) in columns {
        cells.sort_unstable();
        // Parts of a column with a gap in the selection between them are on their own.
        for run in cells.chunk_by(|a, b| a.0 + 1 == b.0) {
            let mut y = run[0].0;
            for &(from, s) in run.iter().filter(|c| c.1 != AIR) {
                to.insert([x, from, z], [x, y, z]);
                out.set([x, y, z], s);
                y += 1;
            }
            (y..=run[run.len() - 1].0).for_each(|y| out.set([x, y, z], AIR));
        }
    }
    let tiles = clip.edit.tiles.iter().filter_map(|t| Some(Tile { pos: *to.get(&t.pos)?, nbt: t.nbt.clone() })).collect();
    Edit { tiles, ..out.finish("Simulate gravity") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::blocks::Blocks;
    use crate::world::states::sample;
    use crate::world::{Bounds, S};
    struct World(HashMap<P, u32>);
    impl Blocks for World {
        fn get(&self, p: P) -> u32 {
            self.0.get(&p).copied().unwrap_or(0)
        }
        fn section(&self, s: S, out: &mut [u32; 4096]) -> bool {
            out.iter_mut().enumerate().for_each(|(i, o)| *o = self.get(block_at(s, i)));
            true
        }
    }
    /// A stone cube of 5 with an inner room of one block, in a selection of 7.
    fn run(f: impl FnOnce(&mut Work<'_>) -> Builder) -> Vec<(P, u32)> {
        let cube = (0..125).map(|i| [1 + i % 5, 1 + i / 25, 1 + i / 5 % 5]).filter(|p| *p != [3, 3, 3]).map(|p| (p, 1)).collect();
        let world = World(cube);
        let mut w = Work { at: Selection::of_box(Bounds::of([0; 3], [6; 3])), read: Reader::new(&world), states: std::sync::Arc::new(sample()) };
        let edit = f(&mut w).finish("");
        crate::files::cells(&Clip { edit, ..Default::default() }).collect()
    }
    #[test]
    fn what_cannot_be_reached() {
        let hollow = run(|w| {
            let open = w.open();
            w.collect(|w, p, old| (w.solid(old) && !shell(&open, w, p)).then_some(AIR))
        });
        assert_eq!(hollow.len(), 26);
        let gaps = run(|w| {
            let open = w.open();
            w.collect(|w, p, old| (!w.solid(old) && !open.contains(&p)).then_some(1))
        });
        assert_eq!(gaps, [([3, 3, 3], 1)]);
    }
    #[test]
    fn the_nearest_block_fills() {
        assert_eq!(run(nearest).len(), 343 - 124);
    }
    #[test]
    fn blocks_fall_with_their_data() {
        let mut b = Builder::default();
        [0, 0, 1, 0, 2].iter().enumerate().for_each(|(y, s)| b.set([0, y as i32, 0], *s));
        let edit = Edit { tiles: vec![Tile { pos: [0, 4, 0], nbt: vec![9] }], ..b.finish("") };
        let e = fallen(&Clip { edit, size: [1, 5, 1], entities: vec![], biomes: None });
        assert_eq!(e.tiles[0].pos, [0, 1, 0]);
        let cells: Vec<u32> = crate::files::cells(&Clip { edit: e, ..Default::default() }).map(|c| c.1).collect();
        assert_eq!(cells, [1, 2, 0, 0, 0]);
    }
    #[test]
    fn parts_of_a_box() {
        let at = Selection::of_box(Bounds::of([0; 3], [3; 3]));
        let count = |p: Part| (0..64).filter(|i| p.has(&at, [i % 4, i / 16, i / 4 % 4])).count();
        assert_eq!([Part::Whole, Part::Outline, Part::Walls, Part::Top, Part::Bottom].map(count), [64, 56, 48, 16, 16]);
    }
}
