//! Runs of custom tools on threads of their own: strokes of a brush, and whole runs with a
//! preview that are placed as one step of the history.
use super::{Entry, Version, lock, note};
use crate::api::{Cx, Lay, Overlay};
use crate::script::Trouble;
use crate::script::declare::Chosen;
use crate::script::engine::{Engine, Give};
use crate::script::kit::Work as Rules;
use crate::script::lua::Answered;
use crate::tools::brush::{Brush, Canvas, Cover, Look, Touch, Work, parallel};
use crate::tuning::{script as t, terrain::SETTLE_MS};
use crate::world::blocks::{Blocks, Reader};
use crate::world::edit::{Builder, Edit};
use crate::world::{Bounds, P, block_at};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A script that breaks the interpreter itself ends with a message too.
pub fn guarded<T>(f: impl FnOnce() -> Result<T, Trouble>) -> Result<T, Trouble> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err(Trouble::new(None, "the script interpreter failed")))
}
/// The selection, the mask and the rest a run may ask for.
pub fn rules(cx: &Cx<'_>, seed: u64, area: Bounds, stop: Arc<AtomicBool>) -> Rules {
    Rules { seed, active: *cx.active, selection: (!cx.selection.is_empty()).then(|| Arc::new(cx.selection.clone())), mask: cx.mask.clone(), biomes: Arc::new(cx.game.biomes()), area: Some(area), stop }
}
/// `b` and as far round it as the tool asks for; all heights.
pub fn area(b: Bounds, reach: i32) -> Bounds {
    Bounds { min: [b.min[0] - reach, -2032, b.min[2] - reach], max: [b.max[0] + reach, 2031, b.max[2] + reach] }
}

// ---- whole runs ----

/// What a run made: only blocks that change, within selection and mask.
pub struct Made {
    pub edit: Edit,
    look: Look,
}
type Done = Result<Arc<Made>, Trouble>;
struct Job {
    question: u64,
    began: Instant,
    stop: Arc<AtomicBool>,
    done: Arc<Mutex<Option<Done>>>,
}
/// One that is placed when it is there, whatever windows are open by then.
struct Waiting {
    entry: Arc<Entry>,
    name: String,
    dimension: String,
    world: u64,
    job: Job,
}
static WAITING: Mutex<Vec<Waiting>> = Mutex::new(Vec::new());
/// The history's runs of tools that waited, until the tool asks for its own.
static STARTED: Mutex<Vec<(&'static str, u64)>> = Mutex::new(Vec::new());
/// Grows when the world has changed through the editor.
static CHANGES: AtomicU64 = AtomicU64::new(0);
static BUSY: Mutex<Option<Instant>> = Mutex::new(None);

/// The world holds still: what is asked now has an answer that stays right.
fn quiet() -> bool {
    lock(&BUSY).is_none()
}
/// To be part of a run's question.
pub fn changes() -> u64 {
    CHANGES.load(Ordering::Relaxed)
}
pub fn frame(cx: &mut Cx<'_>) {
    {
        let mut b = lock(&BUSY);
        if cx.history.busy {
            *b = Some(Instant::now());
        } else if b.is_some_and(|b| b.elapsed().as_millis() as u64 > SETTLE_MS) {
            *b = None;
            CHANGES.fetch_add(1, Ordering::Relaxed);
        }
    }
    let mut all = lock(&WAITING);
    all.retain(|w| w.world == crate::world::history::world());
    if cx.history.busy {
        return;
    }
    let Some(i) = all.iter().position(|w| lock(&w.job.done).is_some()) else { return };
    let w = all.remove(i);
    drop(all);
    match lock(&w.job.done).take() {
        Some(Ok(made)) if !made.edit.is_empty() => {
            w.entry.ran(Ok(()));
            let before = cx.history.runs;
            cx.history.run(Edit { name: w.name.clone(), ..made.edit.clone() }, &w.dimension);
            if cx.history.runs != before {
                lock(&STARTED).push((w.entry.id, cx.history.runs));
            }
        }
        Some(Ok(_)) => crate::editor::say(format!("{}: nothing to change", w.name)),
        Some(Err(e)) => w.entry.ran(Err(&e)),
        None => {}
    }
}

/// The runs of one tool: the newest answer, and the one being worked out.
#[derive(Default)]
pub struct Runs {
    job: Option<Job>,
    made: Option<(u64, Done)>,
}
/// Everything one run needs.
pub struct Order {
    pub version: Arc<Version>,
    pub values: Chosen,
    pub rules: Rules,
    pub give: Give,
    pub blocks: Arc<dyn Blocks>,
    pub who: String,
    /// The blocks in hand, if the script lays the active block.
    pub lay: Option<Lay>,
}
impl Order {
    fn start(self, question: u64) -> Job {
        let job = Job { question, began: Instant::now(), stop: self.rules.stop.clone(), done: Arc::default() };
        let done = job.done.clone();
        std::thread::spawn(move || {
            let r = guarded(|| self.run());
            *lock(&done) = Some(r.map(|edit| Arc::new(Made { look: Look::of(edit.clone(), &HashMap::new()), edit })));
        });
        job
    }
    fn run(self) -> Result<Edit, Trouble> {
        let mut now = Reader::new(&*self.blocks);
        let mut e = Engine::new(&self.version.source, &self.values, self.rules.clone(), true)?;
        let r = e.call("run", [0; 3], &[self.give], &mut now, t::RUN);
        e.said().iter().for_each(|l| note(&self.who, l));
        r?;
        let (all, states) = (e.blocks().finish(""), &self.version.source.states);
        let all = match &self.lay {
            Some(l) => l.edit(all),
            None => all,
        };
        let mut out = Builder::default();
        for s in &all.sections {
            for i in s.mask.iter() {
                let (p, state) = (block_at(s.at, i), s.states.get(i));
                if now.get(p) != state && self.rules.selection.as_ref().is_none_or(|c| c.contains(p)) && self.rules.mask.as_ref().is_none_or(|m| m.test(&mut now, states, p)) {
                    out.set(p, state);
                }
            }
        }
        Ok(out.finish(""))
    }
}
#[derive(PartialEq)]
pub enum Placed {
    Not,
    Now,
    /// [`waits`] says until when.
    Soon,
}
impl Runs {
    /// Once a frame: works out the answer to `question`, unless it is there or on its way. What
    /// was asked before runs to its end for a moment, so a moving point still shows something.
    pub fn ask(&mut self, entry: &Entry, question: u64, order: impl FnOnce() -> Order) {
        self.look(entry);
        if let Some(j) = &self.job {
            if j.question != question && j.began.elapsed() > Duration::from_millis(700) {
                j.stop.store(true, Ordering::Relaxed);
            }
        } else if self.made.as_ref().is_none_or(|m| m.0 != question) && quiet() {
            self.job = Some(order().start(question));
        }
    }
    fn look(&mut self, entry: &Entry) {
        let Some(done) = self.job.as_ref().and_then(|j| lock(&j.done).take()) else { return };
        let Some(j) = self.job.take() else { return };
        // One that was let go for a newer question says nothing.
        if done.is_ok() || !j.stop.load(Ordering::Relaxed) {
            entry.ran(done.as_ref().map(drop).map_err(|e| e));
        }
        self.made = Some((j.question, done));
    }
    /// Places the answer to `question`: at once if it is there, else as soon as it is.
    pub fn place(&mut self, entry: &Arc<Entry>, question: u64, cx: &mut Cx<'_>, order: impl FnOnce(&Cx<'_>) -> Order) -> Placed {
        self.look(entry);
        let name = entry.title();
        if waits(entry) || !cx.history.free() {
            return Placed::Not;
        }
        match self.made.as_ref().filter(|m| m.0 == question) {
            Some((_, Ok(m))) if m.edit.is_empty() => {
                crate::editor::say(format!("{name}: nothing to change"));
                return Placed::Not;
            }
            Some((_, Ok(m))) => {
                cx.history.run(Edit { name, ..m.edit.clone() }, cx.dimension);
                return Placed::Now;
            }
            _ => {}
        }
        let job = self.job.take().filter(|j| j.question == question).unwrap_or_else(|| order(cx).start(question));
        lock(&WAITING).push(Waiting { entry: entry.clone(), name, dimension: cx.dimension.into(), world: crate::world::history::world(), job });
        Placed::Soon
    }
    pub fn forget(&mut self) {
        self.stop();
        (self.job, self.made) = (None, None);
    }
    /// The player presses "Stop": the same question is not asked again.
    pub fn stop(&mut self) {
        if let Some(j) = &self.job {
            j.stop.store(true, Ordering::Relaxed);
        }
    }
    /// How long it has been running.
    pub fn running(&self) -> Option<Duration> {
        self.job.as_ref().map(|j| j.began.elapsed())
    }
    pub fn count(&self) -> Option<u64> {
        self.made.as_ref()?.1.as_ref().ok().map(|m| m.edit.blocks())
    }
    pub fn draw(&self, out: &mut Overlay) {
        if let Some((_, Ok(m))) = &self.made {
            m.look.clone().draw(out);
        }
    }
}
/// A run of this tool is to be placed and not done.
pub fn waits(entry: &Entry) -> bool {
    lock(&WAITING).iter().any(|w| w.entry.id == entry.id)
}
/// The history's run of a tool that no longer [`waits`]; None if there was nothing to place.
pub fn started(entry: &Entry) -> Option<u64> {
    let mut all = lock(&STARTED);
    let run = all.iter().rev().find(|s| s.0 == entry.id).map(|s| s.1);
    all.retain(|s| s.0 != entry.id);
    run
}
pub fn stop_waiting(entry: &Entry) {
    lock(&WAITING).iter().filter(|w| w.entry.id == entry.id).for_each(|w| w.job.stop.store(true, Ordering::Relaxed));
}
impl Drop for Waiting {
    fn drop(&mut self) {
        // The world was left, or it is done anyway.
        self.job.stop.store(true, Ordering::Relaxed);
    }
}

// ---- strokes ----

/// A stroke: `paint` for each new block of the brush, or `touch` for each place it passes.
pub struct Painting {
    pub entry: Arc<Entry>,
    pub version: Arc<Version>,
    pub values: Chosen,
    pub rules: Rules,
    pub brush: Brush,
    pub touch: bool,
    pub cover: Cover,
    /// The blocks in hand, if the script lays the active block.
    pub lay: Option<Lay>,
    pub failed: Option<String>,
}
type Part = (Vec<(P, u32)>, Vec<String>, Option<Trouble>);
impl Painting {
    fn area(&self, at: P) -> Bounds {
        let b = self.brush.bounds(at);
        Bounds { min: b.min.map(|v| v - self.version.spec.reach), max: b.max.map(|v| v + self.version.spec.reach) }
    }
    fn paint(&self, canvas: &Canvas, part: &[(P, f32)], began: Instant) -> Part {
        let (mut out, mut said) = (Vec::new(), Vec::new());
        let r = guarded(|| {
            let (mut here, mut reader) = (canvas.here(), Reader::new(&*canvas.blocks));
            let mut rules = self.rules.clone();
            rules.area = part.iter().map(|p| self.area(p.0)).reduce(|a, b| a.union(&b));
            let mut e = Engine::new(&self.version.source, &self.values, rules, false)?;
            for (p, far) in part {
                if !here.may(*p) {
                    continue;
                }
                if began.elapsed() > t::STEP {
                    return Err(Trouble::new(None, "it takes too long for so many blocks"));
                }
                let r = e.call("paint", *p, &[Give::Whole(p[0]), Give::Whole(p[1]), Give::Whole(p[2]), Give::Number(f64::from(*far))], &mut reader, t::ONE);
                said.extend(e.said());
                let r = r?;
                out.extend(e.taken());
                if let Answered::State(s) = r {
                    out.push((*p, s));
                }
                if out.len() > t::BLOCKS_PART {
                    return Err(Trouble::new(None, "it sets too many blocks"));
                }
            }
            Ok(())
        });
        (out, said, r.err())
    }
    fn touches(&self, canvas: &Canvas, path: &[Touch]) -> Part {
        let (mut out, mut said) = (Vec::new(), Vec::new());
        let r = guarded(|| {
            let mut reader = Reader::new(&*canvas.blocks);
            let mut rules = self.rules.clone();
            rules.area = path.iter().map(|p| self.area(p.at)).reduce(|a, b| a.union(&b));
            let mut e = Engine::new(&self.version.source, &self.values, rules, true)?;
            for p in path {
                let r = e.call("touch", p.at, &[Give::At(p.at), Give::At(p.face)], &mut reader, t::ONE);
                said.extend(e.said());
                r?;
            }
            let edit = e.blocks().finish("");
            out.extend(edit.sections.iter().flat_map(|s| s.mask.iter().map(move |i| (block_at(s.at, i), s.states.get(i)))));
            Ok(())
        });
        (out, said, r.err())
    }
}
impl Work for Painting {
    fn name(&self) -> String {
        self.version.spec.name.clone()
    }
    fn effort(&self) -> f64 {
        t::EFFORT
    }
    fn reach(&self) -> i32 {
        self.brush.radius + self.version.spec.reach
    }
    fn step(&mut self, canvas: &mut Canvas, path: &[Touch]) {
        if self.failed.is_some() {
            return;
        }
        let done: Vec<Part> = if self.touch {
            let new: Vec<Touch> = path.iter().filter(|p| !self.cover.has(p.at)).copied().collect();
            new.iter().for_each(|p| self.cover.set(p.at));
            if new.is_empty() { vec![] } else { vec![self.touches(canvas, &new)] }
        } else {
            let mut new: Vec<(P, f32)> = Vec::new();
            for p in path {
                let b = self.brush.bounds(p.at);
                for y in b.min[1]..=b.max[1] {
                    for z in b.min[2]..=b.max[2] {
                        for x in b.min[0]..=b.max[0] {
                            let far = self.brush.at([x - p.at[0], y - p.at[1], z - p.at[2]]);
                            if far < 1.0 && !self.cover.has([x, y, z]) {
                                self.cover.set([x, y, z]);
                                new.push(([x, y, z], far));
                            }
                        }
                    }
                }
            }
            let parts: Vec<&[(P, f32)]> = new.chunks((new.len() / 32).clamp(256, 4096)).collect();
            let (this, began) = (&*canvas, Instant::now());
            parallel(&parts, |part| self.paint(this, part, began))
        };
        let mut trouble = None;
        for (set, said, e) in done {
            // The tool mask was only asked for blocks of the brush, not for others a script set.
            let mut here = canvas.here();
            let set: Vec<(P, u32)> = set.into_iter().filter(|s| here.may(s.0)).collect();
            drop(here);
            let blocks = canvas.blocks.clone();
            let mut now = Reader::new(&*blocks);
            set.into_iter().for_each(|(p, state)| canvas.put(p, self.lay.as_ref().map_or(state, |l| l.blend(p, state)), &mut now));
            said.iter().take(t::LINES).for_each(|l| note(&self.version.spec.name, l));
            trouble = trouble.or(e);
        }
        if let Some(e) = trouble {
            // All of a stroke or nothing.
            canvas.parts.clear();
            self.failed = Some(super::failed(&self.version.spec.name, &e));
            self.entry.ran(Err(&e));
        }
    }
    fn end(&mut self, _: &mut Canvas) {
        if self.failed.is_none() {
            self.entry.ran(Ok(()));
        }
    }
    fn failed(&self) -> Option<String> {
        self.failed.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::engine::Source;
    use crate::tools::terrain::field::tests::{canvas, draw, now};
    use crate::world::mask::Selection;
    fn painting(c: &Canvas, body: &str) -> Painting {
        let (source, spec) = Source::new(&format!("tool {{ name = 'T', kind = 'brush', reach = 256 }}\n{body}"), &c.states).unwrap_or_else(|e| panic!("{body}: {e}"));
        let rules = Rules { selection: c.selection.clone(), mask: c.mask.clone(), area: Some(Bounds::of([0; 3], [0; 3])), ..Rules::idle() };
        let (values, touch) = (spec.values(&Chosen::new(), 1), source.touch);
        let entry = Arc::new(Entry { id: "custom_test", path: "test.lua".into(), now: Mutex::default() });
        Painting { entry, version: Arc::new(Version { number: 1, source, spec }), values, rules, brush: Brush { radius: 3, ..Default::default() }, touch, cover: Cover::default(), lay: None, failed: None }
    }
    struct NoGrass;
    impl crate::api::BlockMask for NoGrass {
        fn test(&self, blocks: &mut Reader<'_>, _: &crate::world::states::States, p: P) -> bool {
            blocks.get(p) != 2
        }
    }
    /// Blocks a script sets far from its place stay within the selection, the mask and its reach.
    #[test]
    fn nothing_is_written_outside() {
        let everywhere = "for x = -9, 9 do for y = -9, 9 do for z = -9, 9 do pcall(setBlock, 0 + x, 40 + y, 0 + z, blocks.dirt) end end end pcall(setBlock, 5000, 40, 0, blocks.dirt) pcall(setBlock, 0, 1e9, 0, blocks.dirt)";
        for head in ["function touch(p) ", "function paint(x, y, z) "] {
            let mut c = canvas(|_, _| 40);
            let inside = Bounds::of([-2, 38, -2], [2, 41, 2]);
            c.selection = Some(Arc::new(Selection::of_box(inside)));
            c.mask = Some(Arc::new(NoGrass));
            let mut w = painting(&c, &format!("{head}{everywhere} end"));
            draw(&mut w, &mut c, &[[0, 40, 0]], 1);
            assert_eq!(w.failed, None, "{head}");
            let edit = c.edit("");
            let set: Vec<P> = edit.sections.iter().flat_map(|s| s.mask.iter().map(|i| block_at(s.at, i))).collect();
            assert!(!set.is_empty() && set.iter().all(|p| inside.contains(*p) && p[1] != 40), "{head}: {set:?}");
        }
    }
    /// A stroke whose script fails late takes back what it had set, and says why.
    #[test]
    fn a_stroke_is_whole_or_not_at_all() {
        for body in ["function touch(p) setBlock(p, blocks.dirt) if p.x > 2 then error('late') end end", "function paint(x, y, z) if x > 6 then local a = nil return a.b end return blocks.dirt end", "function touch(p) setBlock(p, blocks.dirt) while p.x > 2 do end end"] {
            let mut c = canvas(|_, _| 40);
            let mut w = painting(&c, body);
            draw(&mut w, &mut c, &[[0, 40, 0], [5, 40, 0], [9, 40, 0]], 1);
            let why = Work::failed(&w).unwrap_or_else(|| panic!("{body} went through"));
            assert!(why.contains("the script failed, nothing is placed"), "{why}");
            assert!(c.edit("").is_empty() && now(&c, [0, 40, 0]) == 2, "{body}");
        }
    }
    /// Runs that make blocks of the active one take the whole mix; what else they set stays.
    #[test]
    fn scripts_lay_the_mix() {
        let mut c = canvas(|_, _| 40);
        let mix = crate::api::Mix { parts: vec![crate::mix::Part { state: 1, share: 1.0 }, crate::mix::Part { state: 3, share: 1.0 }], ..Default::default() };
        let mut w = painting(&c, "function touch(p) fillBox(-6, 50, -6, 6, 51, 6, activeBlock()) fillBox(-6, 52, -6, 6, 52, 6, blocks.grass_block) end");
        w.rules.active = 1;
        w.lay = Some(Lay::new(&mix, 1, &c.states));
        draw(&mut w, &mut c, &[[0, 40, 0]], 1);
        let count = |s: u32| (0..169 * 3).filter(|i| now(&c, [i % 13 - 6, 50 + i / 169, i / 13 % 13 - 6]) == s).count();
        assert_eq!((count(1) + count(3), count(2)), (338, 169));
        assert!((120..220).contains(&count(1)), "{}", count(1));
    }
}
