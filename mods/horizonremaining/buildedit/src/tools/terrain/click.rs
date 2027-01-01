//! Tools of one click: what they would change is worked out while the mouse hovers, and shown.
use crate::editor::form::Hint;
use crate::editor::form;
use crate::api::{Cx, Hit, Lay, Line, Overlay, Phase, Pointer, Region, Tool};
use crate::masks::SIDES;
use crate::tools::brush::{Canvas, Cover, Hand, Touch, Work};
use crate::tools::keep::{Keep, Keeper, choices};
use crate::tuning::terrain as t;
use crate::world::blocks::{Blocks, Reader};
use crate::world::mesh::{self, Quad};
use crate::world::states::{States, is};
use crate::world::{AIR, Bounds, P, section_of};
use super::field::plus;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

/// What hovering found.
#[derive(Clone, Default)]
pub struct Found {
    quads: Arc<Vec<Quad>>,
    count: usize,
    /// The limit was reached; and with "Detect leaks" the way to the block farthest off.
    full: bool,
    leak: Arc<Vec<P>>,
}
pub trait Click: Clone + PartialEq + Default + Send + Keep + 'static {
    const ID: &'static str;
    /// What it does, for its hover card and the status bar.
    const ABOUT: crate::api::About;
    const NAME: &'static str;
    const KEY: Option<egui::Key>;
    fn options(&mut self, ui: &mut egui::Ui);
    /// The blocks a click takes hold of, at most `limit`.
    fn find(&self, blocks: &mut Reader<'_>, states: &States, at: Hit, limit: usize) -> Hold;
    fn limit(&self) -> usize;
    /// Where the blocks it finds are shown, from where they are.
    fn shown(&self, _: P) -> Vec<P> {
        vec![[0; 3]]
    }
    /// Blocks it changes for each one it takes hold of.
    fn times(&self) -> f64 {
        1.0
    }
    /// Writes the change.
    fn change(&self, c: &mut Canvas, hold: &Hold, at: Hit, lay: &Lay);
}
#[derive(Default)]
pub struct Hold {
    pub blocks: Vec<P>,
    pub full: bool,
    pub leak: Vec<P>,
}
/// Where the mouse was, and with which options.
type Asked<T> = (T, Hit);
pub struct Clicked<T> {
    tool: T,
    hand: Hand,
    asked: Option<Asked<T>>,
    /// The thread's answer, and whether it still works.
    found: Arc<Mutex<(Option<Found>, bool)>>,
}
impl<T: Click> Default for Clicked<T> {
    fn default() -> Self {
        Self { tool: T::default(), hand: Hand::default(), asked: None, found: Arc::default() }
    }
}
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
impl<T: Click + Sync> Tool for Clicked<T> {
    fn id(&self) -> &'static str {
        T::ID
    }
    fn describe(&self) -> crate::api::About {
        T::ABOUT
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
    fn options(&mut self, ui: &mut egui::Ui, _: &mut Cx<'_>) {
        self.tool.options(ui);
        if let Some(f) = lock(&self.found).0.as_ref().filter(|_| self.asked.is_some()) {
            ui.label(format!("{}{} blocks", if f.full { "more than " } else { "" }, f.count));
        }
    }
    fn each_frame(&mut self, cx: &mut Cx<'_>) {
        self.hand.tick(cx);
    }
    fn pointer(&mut self, e: Pointer, cx: &mut Cx<'_>) {
        self.hand.hover(e.hit);
        if let (Phase::Press, Some(h)) = (e.phase, e.hit) {
            let around = self.tool.limit().isqrt().clamp(32, 1024) as i32;
            self.hand.start(Box::new(Doing { tool: self.tool.clone(), at: h, lay: cx.lay(), failed: None }));
            self.hand.also(Bounds { min: h.pos.map(|v| v - around), max: h.pos.map(|v| v + around) });
            self.hand.touch(h.pos, h.face, true);
            self.hand.release();
            self.asked = None;
        }
        self.hand.tick(cx);
        let Some(h) = e.hit.filter(|_| e.phase == Phase::Hover && !cx.history.busy) else {
            self.asked = None;
            return;
        };
        let new = self.asked.as_ref().is_none_or(|a| a.0 != self.tool || a.1.pos != h.pos || a.1.face != h.face);
        if new && !std::mem::replace(&mut lock(&self.found).1, true) {
            self.asked = Some((self.tool.clone(), h));
            let limit = self.tool.limit().min(t::PREVIEW_LIMIT);
            let around = limit.isqrt().clamp(32, 128) as i32;
            let blocks = cx.game.snapshot(Bounds { min: h.pos.map(|v| v - around), max: h.pos.map(|v| v + around) });
            let (tool, states, to) = (self.tool.clone(), cx.states.clone(), self.found.clone());
            std::thread::spawn(move || {
                let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let hold = tool.find(&mut Reader::new(&*blocks), &states, h, limit);
                    let mut cover = Cover::default();
                    hold.blocks.iter().for_each(|p| cover.set(*p));
                    Found { quads: Arc::new(mesh::build(&cover.selection())), count: hold.blocks.len(), full: hold.full, leak: Arc::new(hold.leak) }
                }));
                *lock(&to) = (found.ok(), false);
            });
        }
    }
    fn draw(&self, out: &mut Overlay) {
        self.hand.draw(out);
        if self.asked.is_none() || self.hand.over().is_none() {
            return;
        }
        if let Some(f) = &lock(&self.found).0 {
            if !f.quads.is_empty() {
                let face = self.asked.as_ref().map_or([0; 3], |a| a.1.face);
                out.regions.extend(self.tool.shown(face).into_iter().map(|at| Region { quads: f.quads.clone(), at, rgba: t::BRUSH }));
            }
            let middle = |p: P| p.map(|v| f64::from(v) + 0.5);
            out.lines.extend(f.leak.windows(2).map(|w| Line { from: middle(w[0]), to: middle(w[1]), rgba: [255, 70, 60, 255], width: 3.0 }));
        }
    }
}
struct Doing<T> {
    tool: T,
    at: Hit,
    lay: Lay,
    failed: Option<String>,
}
impl<T: Click + Sync> Work for Doing<T> {
    fn name(&self) -> String {
        T::NAME.into()
    }
    fn reach(&self) -> i32 {
        2
    }
    fn step(&mut self, c: &mut Canvas, _: &[Touch]) {
        let blocks: Arc<dyn Blocks> = c.blocks.clone();
        let limit = self.tool.limit();
        let room = (t::CLICK_BLOCKS as f64 / self.tool.times()).max(1.0) as usize;
        let hold = self.tool.find(&mut Reader::new(&*blocks), &c.states, self.at, limit.min(room));
        // More than the options let it take is only cut off; more than there is room for is not begun.
        let all = if hold.full && limit > room { limit } else { hold.blocks.len() };
        self.failed = crate::editor::too_large(all as f64 * self.tool.times(), t::CLICK_BLOCKS as f64);
        if self.failed.is_none() {
            self.tool.change(c, &hold, self.at, &self.lay);
        }
    }
    fn failed(&self) -> Option<String> {
        self.failed.clone()
    }
}
/// Groups single changes by section and writes them.
fn write(c: &mut Canvas, changes: impl Iterator<Item = (P, u32)>) {
    let mut by: HashMap<P, Vec<(P, u32)>> = HashMap::new();
    changes.for_each(|(p, s)| by.entry(section_of(p)).or_default().push((p, s)));
    let by: Vec<_> = by.into_iter().collect();
    c.each(&by, |b| b.0, true, |h, _, b| b.1.iter().for_each(|(p, s)| h.set(*p, *s)));
}
/// Walks from `start` over blocks `open` takes, nearest first. With `trace`, the way to the last one.
fn spread(start: P, steps: &[P], limit: usize, trace: bool, mut open: impl FnMut(P, P) -> bool) -> Hold {
    let mut seen = Cover::default();
    let mut from: HashMap<P, P> = HashMap::new();
    let mut next = VecDeque::from([start]);
    let mut out = Hold::default();
    seen.set(start);
    while let Some(p) = next.pop_front() {
        if out.blocks.len() >= limit {
            out.full = true;
            if trace {
                let mut at = p;
                out.leak.push(at);
                while let Some(b) = from.get(&at) {
                    at = *b;
                    out.leak.push(at);
                }
            }
            break;
        }
        out.blocks.push(p);
        for d in steps {
            let q = plus(p, *d);
            // No world is higher or deeper; the air above would go on for ever.
            if (-2032..2032).contains(&q[1]) && !seen.has(q) && open(p, q) {
                seen.set(q);
                next.push_back(q);
                if trace {
                    from.insert(q, p);
                }
            }
        }
    }
    out
}

// ---- Floodfill

#[derive(Clone, PartialEq)]
pub struct Flood {
    limit: i32,
    up: bool,
    down: bool,
    horizontal: bool,
    corners: bool,
    leaks: bool,
}
impl Default for Flood {
    fn default() -> Self {
        Self { limit: crate::tuning::CONNECTED_LIMIT as i32, up: false, down: true, horizontal: true, corners: false, leaks: false }
    }
}
impl Keep for Flood {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("limit", &mut self.limit);
        k.field("up", &mut self.up);
        k.field("down", &mut self.down);
        k.field("horizontal", &mut self.horizontal);
        k.field("corners", &mut self.corners);
        k.field("detect_leaks", &mut self.leaks);
    }
}
fn limit_slider(ui: &mut egui::Ui, limit: &mut i32) {
    form::Number::new(limit, 1..=1_000_000, "Block limit").log().show(ui);
}
impl Click for Flood {
    const ID: &'static str = "floodfill";
    const ABOUT: crate::api::About = crate::api::About { what: "Fills a hollow up to the height you click, like water in a basin.", verb: "Fill", hands: &[("use", "Click inside the hollow")] };
    const NAME: &'static str = "Floodfill";
    const KEY: Option<egui::Key> = None;
    fn options(&mut self, ui: &mut egui::Ui) {
        limit_slider(ui, &mut self.limit);
        form::check(ui, &mut self.leaks, "Show leaks").hint("If the hollow is open somewhere, a line in the world shows the way out.");
        form::group_with(ui, "How it spreads", &form::spreads(self.up, self.down, self.horizontal), false, |ui| {
            form::check(ui, &mut self.up, "Up");
            form::check(ui, &mut self.down, "Down");
            form::check(ui, &mut self.horizontal, "Sideways");
            ui.add_enabled_ui(self.horizontal, |ui| form::check(ui, &mut self.corners, "Across corners"));
        });
    }
    fn limit(&self) -> usize {
        self.limit.max(1) as usize
    }
    fn find(&self, blocks: &mut Reader<'_>, states: &States, at: Hit, limit: usize) -> Hold {
        let mut steps: Vec<P> = Vec::new();
        for z in -1..=1i32 {
            for x in -1..=1i32 {
                let far = x.abs() + z.abs();
                if self.horizontal && (far == 1 || far == 2 && self.corners) {
                    steps.push([x, 0, z]);
                }
            }
        }
        steps.extend([(self.up, [0, 1, 0]), (self.down, [0, -1, 0])].iter().filter(|d| d.0).map(|d| d.1));
        // Clicking into water or plants starts there, clicking a wall beside it.
        let start = if states.is(blocks.get(at.pos), is::SOLID) { plus(at.pos, at.face) } else { at.pos };
        if states.is(blocks.get(start), is::SOLID) {
            return Hold::default();
        }
        spread(start, &steps, limit, self.leaks, |_, q| !states.is(blocks.get(q), is::SOLID))
    }
    fn change(&self, c: &mut Canvas, hold: &Hold, _: Hit, lay: &Lay) {
        let all = hold.blocks.iter().map(|p| Bounds::of(*p, *p)).reduce(|a, b| a.union(&b));
        let Some(lay) = all.map(|b| lay.clone().within(b)) else { return };
        write(c, hold.blocks.iter().map(|p| (*p, lay.at(*p))));
    }
}

// ---- Extrude

choices! {
    pub enum Way {
        Expand = "Expand" => "Pull out",
        Shrink = "Shrink" => "Push in",
    }
}
choices! {
    pub enum Compare {
        Block = "Block" => "Same block",
        State = "Block state" => "Same direction too",
        Solid = "Solid" => "Any solid block",
        Any = "Any but air",
    }
}
impl Compare {
    pub fn same(self, states: &States, a: u32, b: u32) -> bool {
        let block = |s: u32| states.states.get(s as usize).map(|s| s.block);
        match self {
            Compare::Block => block(a) == block(b),
            Compare::State => a == b,
            Compare::Solid => states.is(b, is::SOLID),
            Compare::Any => !states.is(b, is::AIR),
        }
    }
}
#[derive(Clone, PartialEq)]
pub struct Extrude {
    way: Way,
    compare: Compare,
    limit: i32,
    corners: bool,
    displace: bool,
    count: i32,
}
impl Default for Extrude {
    fn default() -> Self {
        Self { way: Way::Expand, compare: Compare::Block, limit: crate::tuning::CONNECTED_LIMIT as i32, corners: false, displace: false, count: 1 }
    }
}
impl Keep for Extrude {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("mode", &mut self.way);
        k.field("compare", &mut self.compare);
        k.field("limit", &mut self.limit);
        k.field("corners", &mut self.corners);
        k.field("displace", &mut self.displace);
        k.field("count", &mut self.count);
    }
}
impl Click for Extrude {
    const ID: &'static str = "extrude";
    const ABOUT: crate::api::About = crate::api::About { what: "Pulls a flat surface out by one layer or pushes it in, as far as the same blocks reach.", verb: "Pull", hands: &[("use", "Click a surface")] };
    const NAME: &'static str = "Extrude";
    const KEY: Option<egui::Key> = Some(egui::Key::Y);
    fn options(&mut self, ui: &mut egui::Ui) {
        self.way.pick(ui, "Direction");
        form::Number::new(&mut self.count, 1..=32, "Layers").show(ui);
        self.compare.combo(ui, "Match");
        let state = form::on(&[(self.displace, "Moves it"), (self.corners, "Across corners")], "Standard");
        form::group_with(ui, "More", &state, false, |ui| {
            form::check(ui, &mut self.displace, "Move the layer").hint("Moves the blocks of the surface instead of copying them or taking them away.");
            form::check(ui, &mut self.corners, "Across corners");
            limit_slider(ui, &mut self.limit);
        });
    }
    fn limit(&self) -> usize {
        self.limit.max(1) as usize
    }
    fn find(&self, blocks: &mut Reader<'_>, states: &States, at: Hit, limit: usize) -> Hold {
        let axis = at.face.iter().position(|v| *v != 0).unwrap_or(1);
        let steps: Vec<P> = if self.corners {
            (0..27).map(|i| [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1]).filter(|d: &P| d[axis] == 0 && *d != [0; 3]).collect()
        } else {
            SIDES.into_iter().filter(|d| d[axis] == 0).collect()
        };
        let own = blocks.get(at.pos);
        spread(at.pos, &steps, limit, false, |_, q| {
            let (s, over) = (blocks.get(q), blocks.get(plus(q, at.face)));
            s != AIR && self.compare.same(states, own, s) && !states.is(over, is::SOLID)
        })
    }
    /// The layers it adds or takes away.
    fn shown(&self, face: P) -> Vec<P> {
        let n = self.count.clamp(1, 32);
        let layers = match (self.way, self.displace) {
            (Way::Expand, false) => 1..=n,
            (Way::Expand, true) => n..=n,
            (Way::Shrink, false) => 1 - n..=0,
            (Way::Shrink, true) => -n..=-n,
        };
        layers.map(|by| face.map(|f| f * by)).collect()
    }
    fn times(&self) -> f64 {
        if self.displace { 1.0 } else { f64::from(self.count.max(1)) }
    }
    fn change(&self, c: &mut Canvas, hold: &Hold, at: Hit, _: &Lay) {
        let blocks = c.blocks.clone();
        let mut r = Reader::new(&*blocks);
        let away = |p: P, n: i32| std::array::from_fn(|i| p[i] + at.face[i] * n);
        let n = self.count.max(1);
        let mut out: Vec<(P, u32)> = Vec::new();
        for &p in &hold.blocks {
            let own = r.get(p);
            match (self.way, self.displace) {
                (Way::Expand, false) => out.extend((1..=n).map(|i| (away(p, i), own))),
                (Way::Shrink, false) => {
                    let air = r.get(away(p, 1));
                    let air = if c.states.is(air, is::FLUID) { air } else { AIR };
                    out.extend((0..n).map(|i| (away(p, -i), air)));
                }
                (way, true) => {
                    let to = away(p, if way == Way::Expand { n } else { -n });
                    out.extend([(p, AIR), (to, own)]);
                }
            }
        }
        write(c, out.into_iter());
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::{canvas, now, top};
    use super::*;
    fn click<T: Click + Sync>(tool: T, c: &mut Canvas, pos: P, face: P) {
        let at = Hit { pos, face, point: [0.0; 3] };
        Doing { tool, at, lay: Lay::one(3), failed: None }.step(c, &[]);
    }
    fn pool(x: i32, z: i32) -> i32 {
        if (0..6).contains(&x) && (0..6).contains(&z) { 36 } else { 40 }
    }
    #[test]
    fn floods_stay_in_the_pool_and_leaks_are_found() {
        let mut c = canvas(pool);
        click(Flood::default(), &mut c, [2, 36, 2], [0, 1, 0]);
        assert_eq!([now(&c, [5, 37, 5]), now(&c, [5, 38, 5]), now(&c, [6, 37, 5])], [3, 0, 1]);
        let states = c.states.clone();
        let tool = Flood { up: true, leaks: true, ..Default::default() };
        let blocks = c.blocks.clone();
        let hold = tool.find(&mut Reader::new(&*blocks), &states, Hit { pos: [2, 36, 2], face: [0, 1, 0], point: [0.0; 3] }, 1000);
        assert!(hold.full && hold.blocks.len() == 1000 && hold.leak.last() == Some(&[2, 37, 2]) && hold.leak.len() > 3);
    }
    #[test]
    fn faces_grow_and_shrink() {
        let mut c = canvas(pool);
        click(Extrude { count: 2, ..Default::default() }, &mut c, [2, 36, 2], [0, 1, 0]);
        assert_eq!([top(&c, 0, 0), top(&c, 5, 5), top(&c, 6, 5)], [38, 38, 40]);
        let mut c = canvas(pool);
        click(Extrude { way: Way::Shrink, ..Default::default() }, &mut c, [2, 36, 2], [0, 1, 0]);
        assert_eq!([top(&c, 0, 0), top(&c, 6, 5)], [35, 40]);
        let mut c = canvas(pool);
        click(Extrude { displace: true, count: 3, ..Default::default() }, &mut c, [2, 36, 2], [0, 1, 0]);
        assert_eq!([now(&c, [2, 36, 2]), now(&c, [2, 39, 2]), now(&c, [2, 38, 2])], [0, 2, 0]);
    }
}
