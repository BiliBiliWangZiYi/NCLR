//! Blocks not placed yet, drawn as the game draws blocks: clips cut into 16x16 columns, each
//! meshed once on threads of its own (`native/ghosts.rs`) and drawn by `native/hook_ghosts.rs`.
//! A column is known by what is in and round it, so a changed clip keeps the rest.
use super::clip::Clip;
use super::edit::{Cells, SectionEdit};
use super::{P, S};
use crate::api::Ghost;
use crate::tuning::{GHOST_COLUMNS, GHOST_THREADS};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, Weak};

/// A clip with its sections found by position.
pub struct Indexed {
    pub clip: Arc<Clip>,
    pub at: HashMap<S, usize>,
}
impl Indexed {
    pub fn section(&self, s: S) -> Option<&SectionEdit> {
        self.at.get(&s).map(|&i| &self.clip.edit.sections[i])
    }
    /// Writes a section's blocks into `out`; false if it has none.
    pub fn unpack(&self, s: S, out: &mut [u32; 4096]) -> bool {
        let Some(e) = self.section(s) else { return false };
        match &e.states {
            Cells::One(v) if e.mask.is_full() => out.fill(*v),
            c => e.mask.iter().for_each(|i| out[i] = c.get(i)),
        }
        true
    }
}

pub type Key = (i32, i32);
/// A column's quads: 4 vertices of 24 bytes each (the game's own terrain vertex), positions from
/// the column's corner at the clip's level 0.
#[derive(Default)]
pub struct Column {
    pub at: Key,
    pub quads: Vec<u8>,
}
/// What the drawing needs of one ghost.
#[derive(Clone)]
pub struct Shown {
    pub columns: Vec<Arc<Column>>,
    pub at: P,
    pub opacity: f32,
    pub tint: [u8; 4],
}
/// The depth of the ghosts drawn in this frame (a `wgpu::TextureView` as large as the picture), left
/// by `native/hook_ghosts.rs` for `native/hook_world.rs`: lines behind a ghost are faint too.
pub static DEPTH: Mutex<Option<Box<dyn std::any::Any + Send>>> = Mutex::new(None);
pub static SHOWN: Mutex<Vec<Shown>> = Mutex::new(Vec::new());

pub type Make = Arc<dyn Fn(&Indexed, Key) -> Column + Send + Sync>;
struct Job {
    clip: Arc<Indexed>,
    at: Key,
    hash: u64,
    make: Make,
}
struct Known {
    clip: Weak<Clip>,
    indexed: Arc<Indexed>,
    columns: Vec<(Key, u64)>,
}
#[derive(Default)]
struct State {
    known: Vec<Known>,
    made: HashMap<(Key, u64), Arc<Column>>,
    asked: HashSet<(Key, u64)>,
    /// Shown last for each ghost: stays until its new form is ready.
    last: Vec<HashMap<Key, Arc<Column>>>,
    make: Option<(u64, Make)>,
    threads: usize,
}
static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
static JOBS: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());
static WAKE: Condvar = Condvar::new();

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The columns of a clip with the hash of everything that shows in each: a block's look depends
/// on the blocks beside it.
fn columns(clip: &Clip) -> Vec<(Key, u64)> {
    let mut own: HashMap<Key, u64> = HashMap::new();
    for s in &clip.edit.sections {
        let mut h = DefaultHasher::new();
        (s.at, &s.mask.0).hash(&mut h);
        match &s.states {
            Cells::One(v) => v.hash(&mut h),
            Cells::Packed { palette, words, .. } => (palette, words).hash(&mut h),
        }
        let e = own.entry((s.at[0], s.at[2])).or_default();
        *e = e.wrapping_add(h.finish());
    }
    let mut out: Vec<_> = own
        .keys()
        .map(|&(x, z)| {
            let mut h = DefaultHasher::new();
            (-1..=1).for_each(|dz| (-1..=1).for_each(|dx| own.get(&(x + dx, z + dz)).hash(&mut h)));
            ((x, z), h.finish())
        })
        .collect();
    out.sort_unstable();
    out
}

/// `with` says what else the meshes depend on (the world's biomes, the video settings); a new
/// value makes all of them anew.
pub fn meshed_by(with: u64, make: impl FnOnce() -> Make) {
    let mut s = lock(&STATE);
    if s.make.as_ref().is_none_or(|m| m.0 != with) {
        s.make = Some((with, make()));
        s.made.clear();
        s.asked.clear();
        lock(&JOBS).clear();
    }
}
pub fn wanted() -> bool {
    !lock(&STATE).known.is_empty()
}
/// No mesh is made or asked for yet: the ghosts have just appeared.
pub fn fresh() -> bool {
    let s = lock(&STATE);
    s.made.is_empty() && s.asked.is_empty()
}
/// The states with data in the clips at hand: their shapes are asked of the game.
pub fn clips() -> Vec<Arc<Indexed>> {
    lock(&STATE).known.iter().map(|k| k.indexed.clone()).collect()
}

fn work() {
    loop {
        let job = {
            let mut jobs = lock(&JOBS);
            loop {
                match jobs.pop_front() {
                    Some(j) => break j,
                    None => jobs = WAKE.wait(jobs).unwrap_or_else(|e| e.into_inner()),
                }
            }
        };
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (job.make)(&job.clip, job.at))).unwrap_or_default();
        let made = Column { at: job.at, ..made };
        let mut s = lock(&STATE);
        // Not one asked before the settings changed.
        if s.make.as_ref().is_some_and(|m| Arc::ptr_eq(&m.1, &job.make)) {
            s.made.insert((job.at, job.hash), Arc::new(made));
        }
        s.asked.remove(&(job.at, job.hash));
    }
}

/// The ghosts of this frame.
pub fn want(ghosts: &[Ghost]) {
    let mut s = lock(&STATE);
    let s = &mut *s;
    if ghosts.is_empty() {
        if !s.known.is_empty() || !s.last.is_empty() {
            (s.known, s.last) = Default::default();
            s.made.clear();
            s.asked.clear();
            lock(&JOBS).clear();
            lock(&SHOWN).clear();
        }
        return;
    }
    let same = |k: &Known, g: &Ghost| std::ptr::eq(k.clip.as_ptr(), Arc::as_ptr(&g.clip));
    s.known.retain(|k| ghosts.iter().any(|g| same(k, g)));
    for g in ghosts {
        if !s.known.iter().any(|k| same(k, g)) {
            let mut columns = columns(&g.clip);
            if columns.len() > GHOST_COLUMNS {
                columns.clear();
            }
            let at = g.clip.edit.sections.iter().enumerate().map(|(i, s)| (s.at, i)).collect();
            s.known.push(Known { clip: Arc::downgrade(&g.clip), indexed: Arc::new(Indexed { clip: g.clip.clone(), at }), columns });
        }
    }
    let Some((_, make)) = &s.make else { return };
    let mut jobs = Vec::new();
    s.last.resize_with(ghosts.len(), HashMap::new);
    let mut shown = Vec::with_capacity(ghosts.len());
    for (g, last) in ghosts.iter().zip(&mut s.last) {
        let Some(k) = s.known.iter().find(|k| same(k, g)) else { continue };
        let mut now = HashMap::with_capacity(k.columns.len());
        for &(at, hash) in &k.columns {
            if let Some(c) = s.made.get(&(at, hash)) {
                now.insert(at, c.clone());
                continue;
            }
            if s.asked.insert((at, hash)) {
                jobs.push(Job { clip: k.indexed.clone(), at, hash, make: make.clone() });
            }
            if let Some(c) = last.get(&at) {
                now.insert(at, c.clone());
            }
        }
        let columns = now.values().filter(|c| !c.quads.is_empty()).cloned().collect();
        *last = now;
        shown.push(Shown { columns, at: g.at, opacity: g.opacity, tint: g.tint });
    }
    *lock(&SHOWN) = shown;
    // What no clip at hand shows any more goes, and so does work nobody waits for.
    if s.made.len() > 2 * s.known.iter().map(|k| k.columns.len()).sum::<usize>() + 64 {
        let used: HashSet<(Key, u64)> = s.known.iter().flat_map(|k| k.columns.iter().copied()).collect();
        s.made.retain(|k, _| used.contains(k));
    }
    if !jobs.is_empty() {
        let mut queue = lock(&JOBS);
        let known: Vec<&Arc<Indexed>> = s.known.iter().map(|k| &k.indexed).collect();
        queue.retain(|j| known.iter().any(|k| Arc::ptr_eq(k, &j.clip)) || !s.asked.remove(&(j.at, j.hash)));
        queue.extend(jobs);
        drop(queue);
        while s.threads < GHOST_THREADS {
            s.threads += 1;
            std::thread::spawn(work);
        }
        WAKE.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::super::edit::Builder;
    use super::*;
    #[test]
    fn a_change_touches_only_the_columns_round_it() {
        let clip = |extra: bool| {
            let mut b = Builder::default();
            (0..160).for_each(|x| b.set([x, 70, 5], 1));
            if extra {
                b.set([3, 71, 5], 2);
            }
            Clip { edit: b.finish(""), ..Default::default() }
        };
        let (a, b) = (columns(&clip(false)), columns(&clip(true)));
        assert_eq!((a.len(), b.len()), (10, 10));
        assert_eq!(a.iter().zip(&b).filter(|(a, b)| a != b).map(|(a, _)| a.0.0).collect::<Vec<_>>(), [0, 1]);
    }
}
