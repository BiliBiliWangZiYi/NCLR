//! Undo and redo. Edits travel to the server's thread through [`send`], and their inverses come
//! back through [`done`]; the history keeps only inverses.
use super::P;
use super::blocks::Blocks;
use super::clip::Clip;
use super::mask::Selection;
use super::edit::Edit;
use crate::tuning::HISTORY_BYTES;
use std::collections::VecDeque;
use std::io::{BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Do,
    Undo,
    Redo,
    /// Part of an animation: not a step of the history.
    Play,
}

/// What [`Job::Act`] does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Update,
    /// Also ticks each block and fluid once.
    Tick,
}
impl Act {
    pub fn name(self) -> &'static str {
        if self == Act::Update { "Trigger Updates" } else { "Trigger Updates & Tick" }
    }
}
pub enum Job {
    Edit { edit: Edit, kind: Kind, dimension: String },
    /// Reads the selected blocks with their data (a chest's items are only known to the server),
    /// counted from `origin`. Air is left out unless `air`; `entities` standing in them come too.
    Copy { at: Selection, origin: P, air: bool, entities: bool, biomes: bool, dimension: String },
    /// Works out the light of the selected columns anew and puts right block entities that are
    /// missing or belong to another block. Answers with [`Answer::Fixed`].
    Fix { at: Selection, dimension: String },
    /// The game's own shape updates and ticks on the selected blocks (package F).
    Act { at: Selection, act: Act, dimension: String },
    /// Reads the server's blocks, light and block entities of the sections (`tests` and `bench`).
    Probe { sections: Vec<super::S>, dimension: String },
}

/// What the server's thread answers.
pub enum Answer {
    /// `left` holds what could not be written (chunks that can't be loaded): it stays in the history.
    Done { inverse: Edit, left: Edit, kind: Kind, stats: Stats },
    Copied(Clip),
    /// Columns lit anew, block entities put right.
    Fixed { columns: usize, tiles: usize },
    Probe { blocks: u64, light: u64, tiles: u64, tile_count: usize },
    Refused { why: String, kind: Option<Kind> },
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Stats {
    pub changed: u64,
    pub sections: usize,
    /// Biome cells of 4x4x4 blocks.
    pub biomes: u64,
    pub entities: usize,
    /// Time on the server's thread, all its slices together, and how many ticks they took.
    pub ms: f32,
    pub worst_ms: f32,
    pub ticks: u32,
    pub first_tile: Option<P>,
}

static JOBS: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());
static ANSWERS: Mutex<Vec<Answer>> = Mutex::new(Vec::new());

/// For the chunk that wakes the level of a job nobody is in.
pub static TICKETS: std::sync::OnceLock<mod_api::TicketController> = std::sync::OnceLock::new();
type Holds = Vec<((String, [i32; 2]), bool)>;
static HOLDS: Mutex<Holds> = Mutex::new(Vec::new());
/// Holds a chunk of a level, so that the level ticks, or lets go of it.
pub fn hold(at: (String, [i32; 2]), on: bool) {
    lock(&HOLDS).push((at, on));
}
/// Every tick of the server, as the mod itself: only then the tickets are its own.
pub fn server_tick(host: &mut dyn mod_api::ServerHost) {
    let holds = std::mem::take(&mut *lock(&HOLDS));
    for ((dimension, chunk), on) in holds {
        let chunk = host.level(&dimension).and_then(|l| l.chunk_ref(host, chunk));
        let done = chunk.zip(TICKETS.get()).is_some_and(|(c, t)| c.set_transient_forced(host, *t, 0, on, false));
        if on && !done {
            log::debug!("{dimension} could not be woken");
        }
    }
}
static WORLD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The world was left: what is still on its way must not reach the next one.
pub fn left_world() {
    // Counted while nobody can send: a thread that still works on the old world finds the new number.
    let mut jobs = lock(&JOBS);
    WORLD.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    jobs.clear();
    lock(&ANSWERS).clear();
    lock(&HOLDS).clear();
}
/// Goes up with every world left.
pub fn world() -> u64 {
    WORLD.load(std::sync::atomic::Ordering::Acquire)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn send(job: Job) {
    lock(&JOBS).push_back(job);
}
/// From another thread: only as long as `world` is still the one played in.
fn send_from(of: u64, job: Job) {
    let mut jobs = lock(&JOBS);
    if of == world() {
        jobs.push_back(job);
    }
}
fn answer_from(of: u64, a: Answer) {
    let _jobs = lock(&JOBS);
    if of == world() {
        answer(a);
    }
}
/// Only a world of one's own has its server in this game: nobody takes the jobs of another one.
pub fn own_world() -> bool {
    cfg!(test) || crate::editor::config::OWN_WORLD.load(Relaxed)
}
pub const NOT_OWN: &str = "Blocks can only be changed in your own world, not on a server";
/// The server's thread takes its next job.
pub fn next() -> Option<Job> {
    lock(&JOBS).pop_front()
}
pub fn answer(a: Answer) {
    lock(&ANSWERS).push(a);
}
pub fn answers() -> Vec<Answer> {
    std::mem::take(&mut *lock(&ANSWERS))
}

/// One step of the history: an edit in memory, or in a file once the history has grown past
/// [`HISTORY_BYTES`].
struct Entry {
    name: String,
    blocks: u64,
    middle: Option<[f64; 3]>,
    /// The bytes it takes in memory now.
    heap: Arc<AtomicUsize>,
    dimension: String,
    /// The run it came from ([`History::runs`]); undone and done again it stays the same.
    run: u64,
    body: Arc<Mutex<Body>>,
}
enum Body {
    Memory(Edit),
    File(PathBuf),
    Taken,
}
impl Entry {
    fn new(edit: Edit, dimension: String, run: u64) -> Self {
        Self {
            name: edit.name.clone(),
            blocks: edit.blocks(),
            middle: edit.middle(),
            heap: Arc::new(AtomicUsize::new(edit.heap_bytes())),
            dimension,
            run,
            body: Arc::new(Mutex::new(Body::Memory(edit))),
        }
    }
    /// The edit itself, read from its file if it is there. Slow then: not on the game's thread.
    fn take(body: &Mutex<Body>) -> std::io::Result<Edit> {
        match std::mem::replace(&mut *lock(body), Body::Taken) {
            Body::Memory(e) => Ok(e),
            Body::File(f) => {
                let read = std::fs::File::open(&f).and_then(|r| Edit::read(&mut BufReader::new(flate2::read::ZlibDecoder::new(r))));
                match read {
                    Ok(e) => {
                        let _ = std::fs::remove_file(&f);
                        Ok(e)
                    }
                    Err(e) => {
                        *lock(body) = Body::File(f);
                        Err(e)
                    }
                }
            }
            Body::Taken => Err(std::io::Error::other("already taken")),
        }
    }
    /// Moves the edit into a file, on a thread of its own.
    fn store(&self) {
        let (body, heap) = (self.body.clone(), self.heap.clone());
        heap.store(0, Relaxed);
        std::thread::spawn(move || {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let mut slot = lock(&body);
            let Body::Memory(edit) = &*slot else { return };
            let file = folder().join(format!("{}.edit", NEXT.fetch_add(1, Relaxed)));
            let write = || -> std::io::Result<()> {
                static OLD: std::sync::Once = std::sync::Once::new();
                OLD.call_once(|| forget_old(&std::env::temp_dir(), std::time::Duration::from_secs(2 * 86400)));
                std::fs::create_dir_all(folder())?;
                let mut z = flate2::write::ZlibEncoder::new(BufWriter::new(std::fs::File::create(&file)?), flate2::Compression::fast());
                edit.write(&mut z)?;
                z.finish()?.flush()
            };
            match write() {
                Ok(()) => *slot = Body::File(file),
                Err(e) => {
                    // Kept in memory: an undo step is worth more than the limit.
                    log::warn!("the history could not be written to disk: {e}");
                    let _ = std::fs::remove_file(&file);
                    heap.store(edit.heap_bytes(), Relaxed);
                }
            }
        });
    }
}
impl Drop for Entry {
    fn drop(&mut self) {
        // One being written is left to its thread; the folder goes with the world.
        if let Ok(mut b) = self.body.try_lock()
            && let Body::File(f) = std::mem::replace(&mut *b, Body::Taken)
        {
            let _ = std::fs::remove_file(f);
        }
    }
}
/// Only for this run of the game.
fn folder() -> PathBuf {
    std::env::temp_dir().join(format!("buildedit-history-{}", std::process::id()))
}
/// A game that ended inside a world leaves its folder: gone once nobody wrote there for `age`.
fn forget_old(temp: &std::path::Path, age: std::time::Duration) {
    for e in std::fs::read_dir(temp).into_iter().flatten().flatten() {
        // Only what `folder` names: our word and a number, a real folder and no link.
        let ours = e.file_name().to_str().and_then(|n| n.strip_prefix("buildedit-history-")?.parse::<u32>().ok()).is_some_and(|n| n != std::process::id());
        let old = || e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t >= age));
        if ours && e.file_type().is_ok_and(|t| t.is_dir()) && old() {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// What the "History" window shows of one step.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub name: String,
    pub blocks: u64,
    pub dimension: String,
    /// Where it was, to turn the camera there.
    pub middle: Option<[f64; 3]>,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    /// An edit is on its way: the next undo waits for its inverse.
    pub busy: bool,
    pub last: Stats,
    /// Something the player should read (an edit that could not be finished); the editor takes it.
    pub notice: Option<String>,
    /// The dimension of the edit on its way.
    going: String,
    /// Steps still to do of a [`History::jump`]: undo if negative.
    jump: i64,
    /// Counts the edits started; the number of the newest one.
    pub runs: u64,
    /// The run on its way: a new one, or that of the step undone.
    run: u64,
    /// The last run that was refused or changed nothing.
    nothing: u64,
}
/// "Filled 315 blocks", "Painter: 12 blocks"
fn did(name: &str, blocks: u64) -> String {
    let past = match name {
        "Paste" => "Pasted",
        "Move" => "Moved",
        "Duplicate" => "Duplicated",
        "Fill" => "Filled",
        "Delete" => "Deleted",
        "Erase" => "Erased",
        "Replace" => "Replaced",
        _ if blocks == 0 => return format!("{name}: done"),
        _ => return format!("{name}: {}", crate::editor::count(blocks)),
    };
    match blocks {
        0 => past.into(),
        // Those that were the same already do not count, so it may be fewer than were copied.
        _ if matches!(name, "Paste" | "Move" | "Duplicate") => format!("{past}: {} changed", crate::editor::count(blocks)),
        _ => format!("{past} {}", crate::editor::count(blocks)),
    }
}
/// What became of a run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fate {
    Going,
    Done,
    /// It was refused, or nothing was different.
    Nothing,
}
impl History {
    pub fn fate(&self, run: u64) -> Fate {
        if self.nothing == run {
            Fate::Nothing
        } else if self.busy && self.run == run {
            Fate::Going
        } else {
            Fate::Done
        }
    }
    /// How many steps lie on top of this run's in what can be undone (or redone); None: it is not there.
    pub fn depth(&self, run: u64, back: bool) -> Option<usize> {
        (if back { &self.undo } else { &self.redo }).iter().rev().position(|e| e.run == run)
    }
    /// Nothing else is on its way, and there is a server to do it; else the player is told.
    pub fn free(&mut self) -> bool {
        if !own_world() {
            self.notice = Some(NOT_OWN.into());
        } else if self.busy {
            self.notice = Some("The last edit is still on its way: try again in a moment".into());
        }
        !self.busy && own_world()
    }
    fn begin(&mut self, dimension: &str) {
        self.runs += 1;
        self.run = self.runs;
        self.start(dimension);
    }
    pub fn run(&mut self, edit: Edit, dimension: &str) {
        if !edit.is_empty() && self.free() {
            self.begin(dimension);
            send(Job::Edit { edit, kind: Kind::Do, dimension: dimension.into() });
        }
    }
    /// Lets the game work on the blocks; one step of the history like an edit.
    pub fn act(&mut self, at: &Selection, act: Act, dimension: &str) {
        if !at.is_empty() && self.free() {
            self.begin(dimension);
            send(Job::Act { at: at.clone(), act, dimension: dimension.into() });
        }
    }
    /// Something is changed already; `undo` takes it back.
    pub fn did(&mut self, undo: Edit, dimension: &str) {
        self.redo.clear();
        self.runs += 1;
        self.undo.push(Entry::new(undo, dimension.into(), self.runs));
        self.shrink();
    }
    fn start(&mut self, dimension: &str) {
        self.busy = true;
        self.going = dimension.into();
    }
    /// Works an edit out on a thread of its own, from the blocks as they are now, then runs it.
    pub fn compute(&mut self, blocks: Arc<dyn Blocks>, dimension: &str, f: impl FnOnce(&dyn Blocks) -> Edit + Send + 'static) {
        self.attempt(blocks, dimension, move |b| Ok(f(b)));
    }
    /// The same for one that can fail: then the status bar says why, and nothing changes.
    pub fn attempt(&mut self, blocks: Arc<dyn Blocks>, dimension: &str, f: impl FnOnce(&dyn Blocks) -> Result<Edit, String> + Send + 'static) {
        if !self.free() {
            return;
        }
        self.begin(dimension);
        let (dimension, world) = (dimension.to_owned(), world());
        std::thread::spawn(move || {
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&*blocks)));
            // None of it if the world was left meanwhile.
            match done {
                Ok(Ok(edit)) if !edit.is_empty() => send_from(world, Job::Edit { edit, kind: Kind::Do, dimension }),
                Ok(Ok(_)) => answer_from(world, Answer::Refused { why: "nothing to change".into(), kind: Some(Kind::Do) }),
                Ok(Err(why)) => answer_from(world, Answer::Refused { why, kind: Some(Kind::Do) }),
                Err(_) => answer_from(world, Answer::Refused { why: "the tool failed".into(), kind: Some(Kind::Do) }),
            }
        });
    }
    /// Undoes the last edit, in the dimension it was made in, whichever is given.
    pub fn undo(&mut self, _: &str) -> bool {
        self.step(Kind::Undo)
    }
    pub fn redo(&mut self, _: &str) -> bool {
        self.step(Kind::Redo)
    }
    /// Undoes (negative) or redoes so many steps, one after the other.
    pub fn jump(&mut self, steps: i64) {
        if !self.busy && steps != 0 {
            self.jump = steps;
            self.follow();
        }
    }
    fn follow(&mut self) {
        let (steps, kind) = (self.jump, if self.jump < 0 { Kind::Undo } else { Kind::Redo });
        if steps != 0 {
            self.jump = if self.step(kind) { steps - steps.signum() } else { 0 };
        }
    }
    fn step(&mut self, kind: Kind) -> bool {
        if self.busy {
            return false;
        }
        let list = if kind == Kind::Undo { &mut self.undo } else { &mut self.redo };
        let Some(entry) = list.pop() else { return false };
        let dimension = entry.dimension.clone();
        self.run = entry.run;
        self.start(&dimension);
        let ready = entry.body.try_lock().is_ok_and(|b| matches!(&*b, Body::Memory(_)));
        if !ready {
            return self.read(entry, kind);
        }
        if let Ok(edit) = Entry::take(&entry.body) {
            send(Job::Edit { edit, kind, dimension });
        }
        true
    }
    fn read(&mut self, entry: Entry, kind: Kind) -> bool {
        let world = world();
        std::thread::spawn(move || {
            match Entry::take(&entry.body) {
                Ok(edit) => send_from(world, Job::Edit { edit, kind, dimension: entry.dimension.clone() }),
                Err(e) => {
                    log::warn!("the history on disk could not be read: {e}");
                    answer_from(world, Answer::Refused { why: format!("the history on disk could not be read: {e}"), kind: Some(kind) });
                }
            }
        });
        true
    }
    pub fn done(&mut self, inverse: Edit, left: Edit, kind: Kind, stats: Stats) {
        if kind == Kind::Play {
            return;
        }
        self.busy = false;
        self.last = stats;
        let at = std::mem::take(&mut self.going);
        let run = self.run;
        let entry = |e: Edit| (!e.is_empty()).then(|| Entry::new(e, at.clone(), run));
        if !left.is_empty() {
            self.jump = 0;
            let what = format!("{} blocks could not be written: their chunks can't be loaded", left.blocks());
            self.notice = Some(if kind == Kind::Do { what } else { format!("{what}. They stay in the history") });
        }
        match kind {
            Kind::Play => {}
            // Nothing was different: nothing to undo.
            Kind::Do if inverse.is_empty() => {
                self.nothing = run;
                self.notice.get_or_insert_with(|| "nothing to change".into());
            }
            Kind::Do => {
                self.notice.get_or_insert_with(|| did(&inverse.name, inverse.blocks()));
                self.redo.clear();
                self.undo.extend(entry(inverse));
            }
            // What is left to undo or redo keeps its place.
            Kind::Redo => {
                self.notice.get_or_insert_with(|| format!("Redone: {}", inverse.name));
                self.undo.extend(entry(inverse));
                self.redo.extend(entry(left));
            }
            Kind::Undo => {
                self.notice.get_or_insert_with(|| format!("Undone: {}", inverse.name));
                self.redo.extend(entry(inverse));
                self.undo.extend(entry(left));
            }
        }
        self.shrink();
        self.follow();
    }
    pub fn refused(&mut self, why: String, kind: Option<Kind>) {
        if kind.is_some_and(|k| k != Kind::Play) {
            if kind == Some(Kind::Do) {
                self.nothing = self.run;
            }
            self.busy = false;
            self.jump = 0;
        }
        self.notice = Some(why);
    }
    /// The oldest entries go to disk until the rest fits.
    fn shrink(&mut self) {
        let mut all = self.heap_bytes();
        for e in self.undo.iter().chain(&self.redo) {
            if all <= HISTORY_BYTES {
                break;
            }
            let own = e.heap.load(Relaxed);
            // Small ones are not worth a file.
            if own > 4096 {
                all -= own;
                e.store();
            }
        }
    }
    /// Steps that can be undone, oldest first, and redone, the next one last.
    pub fn steps(&self) -> (Vec<Step>, Vec<Step>) {
        let of = |l: &[Entry]| l.iter().map(|e| Step { name: e.name.clone(), blocks: e.blocks, dimension: e.dimension.clone(), middle: e.middle }).collect();
        (of(&self.undo), of(&self.redo))
    }
    pub fn names(&self) -> (Vec<String>, Vec<String>) {
        let names = |l: &[Entry]| l.iter().map(|e| format!("{} ({} blocks)", e.name, e.blocks)).collect();
        (names(&self.undo), names(&self.redo))
    }
    pub fn heap_bytes(&self) -> usize {
        self.undo.iter().chain(&self.redo).map(|e| e.heap.load(Relaxed)).sum()
    }
    pub fn clear(&mut self) {
        *self = Self::default();
        let _ = std::fs::remove_dir_all(folder());
    }
}
impl Drop for History {
    fn drop(&mut self) {
        self.undo.clear();
        self.redo.clear();
        let _ = std::fs::remove_dir_all(folder());
    }
}

#[cfg(test)]
mod tests {
    use super::super::Bounds;
    use super::*;
    #[test]
    fn a_step_survives_the_way_over_disk() {
        let e = Edit::fill("Fill", &Selection::of_box(Bounds::of([0, 0, 0], [30, 30, 30])), 9);
        let entry = Entry::new(e, "a".into(), 1);
        entry.store();
        for _ in 0..200 {
            if matches!(&*lock(&entry.body), Body::File(_)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(matches!(&*lock(&entry.body), Body::File(_)));
        assert_eq!(Entry::take(&entry.body).unwrap().blocks(), 31 * 31 * 31);
    }
    #[test]
    fn a_run_is_known_by_its_number() {
        let e = |x| Edit::fill("Fill", &Selection::of_box(Bounds::of([x, 0, 0], [x, 3, 3])), 9);
        let mut h = History::default();
        h.run(e(0), "a");
        let first = h.runs;
        assert_eq!(h.fate(first), Fate::Going);
        h.done(e(0), Edit::default(), Kind::Do, Stats::default());
        assert_eq!((h.fate(first), h.depth(first, true)), (Fate::Done, Some(0)));
        // Nothing was different: no step, and whoever started it hears of it.
        h.run(e(1), "a");
        let second = h.runs;
        h.done(Edit::default(), Edit::default(), Kind::Do, Stats::default());
        assert_eq!((h.fate(second), h.depth(second, true), h.steps().0.len()), (Fate::Nothing, None, 1));
        h.run(e(2), "a");
        let third = h.runs;
        h.refused("no".into(), Some(Kind::Do));
        assert_eq!((h.fate(third), h.busy), (Fate::Nothing, false));
        // Undone and done again it is still the same run.
        assert!(h.undo("a"));
        h.done(e(0), Edit::default(), Kind::Undo, Stats::default());
        assert_eq!((h.depth(first, true), h.depth(first, false)), (None, Some(0)));
        assert!(h.redo("a"));
        h.done(e(0), Edit::default(), Kind::Redo, Stats::default());
        assert_eq!(h.depth(first, true), Some(0));
    }
    #[test]
    fn only_old_folders_of_ours_are_forgotten() {
        let t = std::env::temp_dir().join(format!("buildedit-forget-test-{}", std::process::id()));
        let all = ["buildedit-history-1", "buildedit-history-x", "other-1"];
        all.iter().for_each(|n| std::fs::create_dir_all(t.join(n)).unwrap());
        let left = || all.map(|n| t.join(n).exists());
        forget_old(&t, std::time::Duration::from_secs(3600));
        assert_eq!(left(), [true; 3]);
        forget_old(&t, std::time::Duration::ZERO);
        assert_eq!(left(), [false, true, true]);
        std::fs::remove_dir_all(t).unwrap();
    }
}
