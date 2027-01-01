//! `SavedStains.java`: blood on blocks stays with its world. Chunks are read as they come into
//! view and written as they go; a thread of its own does the files.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::blocks::{World, detailed};
use super::geom::{Dir, pos_long, pos_of};
use super::store::{self, Chunks, FaceKey, Failure, SavedTile};
use super::tile::{CanvasTile, Id, Key};
use super::Surfaces;
use crate::vec::V3;

const POLL_TICKS: i32 = 20;
const FLUSH_TICKS: i32 = 20 * 30;
const RESTORES_PER_TICK: usize = 48;
const SWAPS_PER_POLL: usize = 32;
const SWAP_MARGIN: f64 = 8.0;
const MAX_PARKED: usize = 2048;
const FLUSH_CHUNKS_PER_TICK: usize = 8;
const SAME_FACE: f32 = 1.0e-3;

type Job = Box<dyn FnOnce() + Send>;
/// A block's name by its state.
type Names<'a> = &'a dyn Fn(u32) -> Option<String>;

/// What the file thread has to say.
enum Answer {
    Listed { generation: i32, regions: Vec<[i32; 2]> },
    Read { generation: i32, region: i64, chunks: Chunks },
    Bad { file: PathBuf, what: String, why: Option<Failure> },
}

#[derive(Clone, Debug)]
struct Parked {
    tile: SavedTile,
    at: i32,
}

struct Pending {
    chunk: i64,
    tile: SavedTile,
    generation: i32,
}

/// Something that lies parked, or is drawn, and how far off.
struct Near {
    chunk: i64,
    distance: f64,
    parked: Option<FaceKey>,
    tile: Option<Id>,
}

/// `BloodSurfaces.Restored`
#[derive(Clone, Copy, PartialEq, Eq)]
enum Restored {
    Drawn,
    /// Its face is not what it was.
    Dropped,
    /// Made with other settings: it stays in its file.
    Held,
}

#[derive(Default)]
pub struct Stains {
    /// The world's folder, and the dimension's.
    world: Option<String>,
    dimension: String,
    generation: i32,
    listed: bool,
    regions: HashSet<i64>,
    known: HashSet<i64>,
    reading: HashSet<i64>,
    arrived: HashSet<i64>,
    unsaved: HashSet<i64>,
    parked: HashMap<i64, BTreeMap<FaceKey, Parked>>,
    away: HashMap<i64, HashSet<FaceKey>>,
    flushing: VecDeque<i64>,
    to_restore: VecDeque<Pending>,
    pending: HashMap<i64, i32>,
    answers: Arc<Mutex<Vec<Answer>>>,
    reported: HashSet<String>,
    clock: i32,
    unkeyed: bool,
    /// `otherSizes`: asked of its file the first time.
    resizes: Option<bool>,
    io: Option<Sender<Job>>,
}

fn root() -> PathBuf {
    PathBuf::from("simpleblood").join("stains")
}

fn chunk_key(x: i32, z: i32) -> i64 {
    i64::from(z) << 32 | i64::from(x) & 0xFFFF_FFFF
}
fn chunk_of(pos: [i32; 3]) -> i64 {
    chunk_key(pos[0] >> 4, pos[2] >> 4)
}
fn chunk_xz(key: i64) -> [i32; 2] {
    [key as i32, (key >> 32) as i32]
}
fn region_of(chunk: i64) -> i64 {
    let [x, z] = chunk_xz(chunk);
    chunk_key(x >> 5, z >> 5)
}

fn face_key(t: &CanvasTile) -> FaceKey {
    let shapes = store::shapes_of(t.made_detailed);
    (pos_long(t.key.pos), t.key.face as u8, t.key.part, t.pw as i16, t.ph as i16, shapes)
}

fn dir_of(n: u8) -> Dir {
    [Dir::Down, Dir::Up, Dir::North, Dir::South, Dir::West, Dir::East][usize::from(n.min(5))]
}

/// `aged`: it dried on while it was parked.
fn aged(p: &Parked, now: i32) -> SavedTile {
    let mut tile = p.tile.clone();
    for e in &mut tile.pixels.elapsed {
        *e = e.saturating_add((now - p.at).max(0));
    }
    tile
}

/// `saveTile`
fn save_tile(t: &CanvasTile, now: i32, name: Names<'_>) -> Option<SavedTile> {
    if t.is_empty() {
        return None;
    }
    let pixels = t.save_pixels(now);
    if pixels.index.is_empty() {
        return None;
    }
    let ask = if t.custom { Dir::nearest(t.n) } else { t.face };
    let (pos, face, part, pw, ph, shapes) = face_key(t);
    Some(SavedTile {
        pos,
        face,
        part,
        hit_face: ask as u8,
        block: name(t.state)?,
        centre: t.center().0,
        origin: t.o.0.map(|c| c as f32),
        w: t.w as f32,
        h: t.h as f32,
        pw,
        ph,
        shapes,
        pixels,
    })
}

fn same_coordinate(now: f64, saved: f32) -> bool {
    let ulp = saved.abs().next_up() - saved.abs();
    (now as f32 - saved).abs() <= SAME_FACE.max(ulp)
}

impl Stains {
    fn submit(&mut self, job: impl FnOnce() + Send + 'static) {
        let io = self.io.get_or_insert_with(|| {
            let (send, jobs) = channel::<Job>();
            let _ = std::thread::Builder::new().name("Simple Blood stain store".into()).spawn(move || {
                for job in jobs {
                    job();
                }
            });
            send
        });
        let _ = io.send(Box::new(job));
    }
    /// Waits until every file is written, but not longer than this.
    pub fn settle(&mut self, most: Duration) {
        if self.io.is_some() {
            let (send, done) = channel();
            self.submit(move || {
                let _ = send.send(());
            });
            let _ = done.recv_timeout(most);
        }
    }
    pub fn active(&self) -> bool {
        self.world.is_some()
    }
    pub(super) fn changed(&mut self, pos: [i32; 3]) {
        if self.world.is_some() {
            self.unsaved.insert(chunk_of(pos));
        }
    }
    fn parked_count(&self) -> usize {
        self.parked.values().map(BTreeMap::len).sum()
    }
    /// Takes one out of the parked.
    fn unpark(&mut self, chunk: i64, key: &FaceKey) -> Option<Parked> {
        let here = self.parked.get_mut(&chunk)?;
        let parked = here.remove(key);
        if here.is_empty() {
            self.parked.remove(&chunk);
        }
        parked
    }
    fn put_away(&mut self, chunk: i64, tile: SavedTile, now: i32) {
        self.parked.entry(chunk).or_default().insert(tile.key(), Parked { tile, at: now });
        self.unsaved.insert(chunk);
    }

    /// `keepInFile`: neither drawn nor parked, but not lost.
    fn keep_in_file(&mut self, chunk: i64, key: FaceKey) {
        self.away.entry(chunk).or_default().insert(key);
    }
    fn resizes(&mut self) -> bool {
        *self.resizes.get_or_insert_with(|| store::resizes(&root()))
    }
    /// `otherSizes`: is saved blood of another pixel size resized, or kept as it is?
    pub fn set_resizes(&mut self, resize: bool) {
        self.resizes = Some(resize);
        self.submit(move || {
            if let Err(e) = store::set_resizes(&root(), resize) {
                log::warn!("Simple Blood: could not keep the choice for saved blood of other pixel sizes: {e}");
            }
        });
    }

    fn enter(&mut self, (world, dimension): (String, String)) {
        self.generation += 1;
        self.listed = false;
        self.world = Some(world.clone());
        self.dimension.clone_from(&dimension);
        let (generation, answers) = (self.generation, self.answers.clone());
        self.submit(move || match store::regions(&root(), &world, &dimension) {
            Ok(regions) => tell(&answers, Answer::Listed { generation, regions }),
            Err(e) => log::warn!("Simple Blood: could not list the saved blood in {world}/{dimension}: {e}"),
        });
    }
    fn forget(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            answers: std::mem::take(&mut self.answers),
            reported: std::mem::take(&mut self.reported),
            clock: self.clock,
            resizes: self.resizes,
            io: self.io.take(),
            ..Self::default()
        };
    }
    fn read(&mut self, region: i64) {
        let Some(world) = &self.world else { return };
        let file = store::region_file(&root(), world, &self.dimension, chunk_xz(region));
        let (generation, answers) = (self.generation, self.answers.clone());
        self.submit(move || {
            tell(&answers, match store::read(&file) {
                Ok(chunks) => Answer::Read { generation, region, chunks },
                Err(e) => Answer::Bad { file, what: "read".into(), why: Some(e) },
            });
        });
    }
    fn hear(&mut self, answer: Answer) {
        match answer {
            Answer::Listed { generation, regions } if generation == self.generation => {
                self.regions.extend(regions.into_iter().map(|[x, z]| chunk_key(x, z)));
                self.listed = true;
            }
            Answer::Read { generation, region, mut chunks } if generation == self.generation => {
                let waiting: Vec<i64> = self.reading.iter().copied().collect();
                for c in waiting {
                    if region_of(c) != region || self.pending.contains_key(&c) {
                        continue;
                    }
                    let tiles = chunks.remove(&c).unwrap_or_default();
                    if tiles.is_empty() {
                        self.reading.remove(&c);
                        self.known.insert(c);
                        continue;
                    }
                    self.pending.insert(c, tiles.len() as i32);
                    self.to_restore.extend(tiles.into_iter().map(|tile| Pending { chunk: c, tile, generation }));
                }
            }
            Answer::Bad { file, what, why } => self.report(&file.display().to_string(), &what, why),
            _ => {}
        }
    }
    /// `reportOnce`
    fn report(&mut self, file: &str, what: &str, why: Option<Failure>) {
        if !self.reported.insert(format!("{file}{what}")) {
            return;
        }
        match why {
            Some(e @ Failure::Newer(_)) => log::warn!(
                "Simple Blood: saved blood in {file} is {e}; left as it is, and the blood there is not saved this time"
            ),
            Some(Failure::Corrupt(e)) => {
                log::warn!("Simple Blood: saved blood in {file} could not be read ({e}); skipped");
            }
            None => log::warn!("Simple Blood: saved blood in {file} could not be read; {what}"),
            Some(e) => log::warn!("Simple Blood: could not {what} saved blood in {file}: {e}"),
        }
    }
}

fn tell(answers: &Mutex<Vec<Answer>>, answer: Answer) {
    answers.lock().unwrap_or_else(|e| e.into_inner()).push(answer);
}

impl Surfaces {
    /// `SavedStains.tick`
    pub(super) fn tick_saved(&mut self, w: &dyn World) {
        if !self.saved.active() {
            if self.saved.unkeyed {
                return;
            }
            match w.place() {
                Some(place) => self.saved.enter(place),
                None => {
                    self.saved.unkeyed = true;
                    return;
                }
            }
        }
        let name = |state: u32| Some(w.info(state).id.clone());
        let answers = std::mem::take(&mut *self.saved.answers.lock().unwrap_or_else(|e| e.into_inner()));
        for answer in answers {
            self.saved.hear(answer);
        }
        self.restore_some(w);
        self.saved.clock += 1;
        if self.saved.clock % POLL_TICKS == 0 {
            self.drop_gone_chunks(w, &name);
            self.claim_loaded_chunks(w);
            self.swap(w, &name);
        }
        if !self.saved.parked.is_empty() {
            self.cap_parked(w, &name);
        }
        let saved = &mut self.saved;
        if saved.clock % FLUSH_TICKS == 0 && saved.flushing.is_empty() && !saved.unsaved.is_empty() {
            let mut all: Vec<i64> = saved.unsaved.iter().copied().collect();
            all.sort_by_key(|c| region_of(*c));
            saved.flushing = all.into();
        }
        let mut slice = HashSet::new();
        while slice.len() < FLUSH_CHUNKS_PER_TICK
            && let Some(c) = saved.flushing.pop_front()
        {
            if saved.unsaved.contains(&c) {
                slice.insert(c);
            }
        }
        self.write_saved(&slice, &name);
    }

    /// `leave`: writes everything; the world is gone.
    pub fn leave(&mut self, name: Names<'_>) {
        if self.saved.active() {
            let s = &self.saved;
            let mut all: HashSet<i64> = s.unsaved.iter().chain(s.parked.keys()).copied().collect();
            all.extend(self.tiles.values().map(|t| chunk_of(t.pos)));
            self.write_saved(&all, name);
        }
        self.saved.forget();
    }
    /// `wipe`: deletes what is saved of this world.
    pub fn wipe(&mut self, w: &dyn World) {
        let Some(world) = self.saved.world.clone().or_else(|| w.place().map(|p| p.0)) else { return };
        self.saved.forget();
        self.saved.submit(move || {
            if let Err(e) = store::wipe(&root(), &world) {
                log::warn!("Simple Blood: could not delete the saved blood of {world}: {e}");
            }
        });
    }
    /// `anyBloodSaved`, of any world.
    pub fn any_blood_saved(&self) -> bool {
        fn holds(folder: &std::path::Path, depth: i32) -> bool {
            std::fs::read_dir(folder).into_iter().flatten().flatten().any(|f| {
                f.file_name().to_string_lossy().ends_with(".bin") || depth > 1 && holds(&f.path(), depth - 1)
            })
        }
        !self.tiles.is_empty() || !self.saved.parked.is_empty() || holds(&root(), 3)
    }

    fn drop_gone_chunks(&mut self, w: &dyn World, name: Names<'_>) {
        let s = &self.saved;
        let gone: HashSet<i64> =
            s.known.iter().chain(&s.reading).chain(s.parked.keys()).copied().filter(|c| !w.loaded(chunk_xz(*c))).collect();
        if !gone.is_empty() {
            self.chunks_gone(&gone, name);
        }
    }
    /// `chunkGone`
    pub(super) fn chunk_gone(&mut self, w: &dyn World, pos: [i32; 3]) {
        self.chunks_gone(&HashSet::from([chunk_of(pos)]), &|state| Some(w.info(state).id.clone()));
    }
    fn chunks_gone(&mut self, gone: &HashSet<i64>, name: Names<'_>) {
        let tiles: Vec<(Id, i64)> =
            self.tiles.iter().map(|(&id, t)| (id, chunk_of(t.pos))).filter(|(_, c)| gone.contains(c)).collect();
        if self.saved.active() {
            let with_blood: HashSet<i64> = tiles.iter().map(|(_, c)| *c).collect();
            let s = &self.saved;
            let write = |c: &&i64| with_blood.contains(*c) || s.unsaved.contains(*c) || s.parked.contains_key(*c);
            let to_write: HashSet<i64> = gone.iter().filter(write).copied().collect();
            self.write_saved(&to_write, name);
        }
        for (id, _) in tiles {
            self.remove(id);
        }
        let s = &mut self.saved;
        for c in gone {
            s.known.remove(c);
            s.reading.remove(c);
            s.unsaved.remove(c);
            s.parked.remove(c);
            s.away.remove(c);
            if s.pending.remove(c).is_some() {
                s.to_restore.retain(|p| p.chunk != *c);
            }
        }
    }

    fn claim_loaded_chunks(&mut self, w: &dyn World) {
        let Some(eye) = w.player().filter(|_| self.saved.listed) else { return };
        let [x, _, z] = eye.block();
        let (cx, cz, r) = (x >> 4, z >> 4, w.view_chunks() + 1);
        let s = &mut self.saved;
        let (mut to_read, mut arrived) = (HashSet::new(), HashSet::new());
        for x in cx - r..=cx + r {
            for z in cz - r..=cz + r {
                let c = chunk_key(x, z);
                if s.known.contains(&c) || s.reading.contains(&c) || !w.loaded([x, z]) {
                    continue;
                }
                let region = region_of(c);
                if !s.regions.contains(&region) {
                    s.known.insert(c);
                } else if !s.arrived.contains(&c) {
                    arrived.insert(c);
                } else {
                    s.reading.insert(c);
                    to_read.insert(region);
                }
            }
        }
        s.arrived = arrived;
        for region in to_read {
            s.read(region);
        }
    }

    fn restore_some(&mut self, w: &dyn World) {
        for _ in 0..RESTORES_PER_TICK {
            let Some(p) = self.saved.to_restore.pop_front() else { return };
            if p.generation != self.saved.generation || !self.saved.pending.contains_key(&p.chunk) {
                continue;
            }
            if !w.loaded(chunk_xz(p.chunk)) {
                self.chunk_gone(w, pos_of(p.tile.pos));
                continue;
            }
            let full = self.tiles.len() as i64 >= i64::from(self.s.max_tiles);
            if full && self.saved.parked_count() >= MAX_PARKED {
                self.saved.keep_in_file(p.chunk, p.tile.key());
            } else if full {
                let now = self.now;
                self.saved.put_away(p.chunk, p.tile, now);
            } else {
                self.bring_back(w, p.chunk, &p.tile);
            }
            let s = &mut self.saved;
            let left = s.pending.get_mut(&p.chunk).map_or(0, |n| {
                *n -= 1;
                *n
            });
            if left <= 0 {
                s.pending.remove(&p.chunk);
                s.reading.remove(&p.chunk);
                s.known.insert(p.chunk);
            }
        }
    }
    fn bring_back(&mut self, w: &dyn World, chunk: i64, tile: &SavedTile) {
        match self.restore(w, tile) {
            Restored::Drawn => {}
            Restored::Dropped => {
                self.saved.unsaved.insert(chunk);
            }
            Restored::Held => self.saved.keep_in_file(chunk, tile.key()),
        }
    }
    fn restore(&mut self, w: &dyn World, saved: &SavedTile) -> Restored {
        let pos = pos_of(saved.pos);
        if w.info(w.state(pos)).id != saved.block {
            return Restored::Dropped;
        }
        let other_shapes = saved.shapes != store::UNKNOWN_SHAPES && saved.shapes != store::shapes_of(detailed());
        let lost = if other_shapes { Restored::Held } else { Restored::Dropped };
        let resize = self.saved.resizes();
        let key = Key { pos, face: dir_of(saved.face), part: saved.part };
        let there = self.tile_by_key(&key).filter(|id| !self.tiles[id].is_empty());
        let found = there.or_else(|| self.tile_at(w, pos, dir_of(saved.hit_face), V3(saved.centre), true));
        let now = self.now;
        let Some(id) = found else { return lost };
        let Some(t) = self.tiles.get_mut(&id) else { return lost };
        let same_key = if other_shapes { (t.key.pos, t.key.face) == (key.pos, key.face) } else { t.key == key };
        let same = same_key
            && (0..3).all(|i| same_coordinate(t.o.0[i], saved.origin[i]))
            && same_coordinate(t.w, saved.w)
            && same_coordinate(t.h, saved.h);
        if !same {
            return lost;
        }
        let (was, is) = ((i32::from(saved.pw), i32::from(saved.ph)), (t.pw, t.ph));
        if was == is {
            t.load_pixels(&saved.pixels, now);
        } else if resize {
            let mix = |a, b, share| crate::kinds::mix::mix(a, b, share, 0.5);
            t.load_pixels(&store::resample(&saved.pixels, was, is, mix), now);
        } else {
            return Restored::Held;
        }
        if t.is_empty() {
            self.remove(id);
            return Restored::Dropped;
        }
        Restored::Drawn
    }

    /// `park`: off the blocks, but not forgotten.
    pub(super) fn park(&mut self, id: Id, name: Names<'_>) -> bool {
        if !self.saved.active() {
            return false;
        }
        if let Some(t) = self.tiles.get(&id)
            && let Some(tile) = save_tile(t, self.now, name)
        {
            self.saved.put_away(chunk_of(t.pos), tile, self.now);
        }
        true
    }
    fn parked_by_distance(&self, eye: V3) -> Vec<Near> {
        let mut out: Vec<Near> = Vec::new();
        for (&chunk, here) in &self.saved.parked {
            out.extend(here.iter().map(|(key, p)| Near {
                chunk,
                distance: eye.distance_sqr(V3(p.tile.centre)).sqrt(),
                parked: Some(*key),
                tile: None,
            }));
        }
        out.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        out
    }
    fn drawn_by_distance(&self, eye: V3) -> Vec<Near> {
        let near = |(&id, t): (&Id, &CanvasTile)| Near {
            chunk: chunk_of(t.pos),
            distance: eye.distance_sqr(t.center()).sqrt(),
            parked: None,
            tile: Some(id),
        };
        let mut out: Vec<Near> = self.tiles.iter().map(near).collect();
        out.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        out
    }
    /// Near ones that are parked change places with far ones that are drawn.
    fn swap(&mut self, w: &dyn World, name: Names<'_>) {
        if self.saved.parked.is_empty() {
            return;
        }
        let Some(eye) = w.player() else { return };
        let mut drawn: Option<Vec<Near>> = None;
        for next in self.parked_by_distance(eye).into_iter().take(SWAPS_PER_POLL) {
            if self.tiles.len() as i64 >= i64::from(self.s.max_tiles) {
                let far = drawn.get_or_insert_with(|| self.drawn_by_distance(eye));
                let Some(victim) = far.pop().filter(|v| next.distance + SWAP_MARGIN < v.distance).and_then(|v| v.tile)
                else {
                    break;
                };
                if self.park(victim, name) {
                    self.remove(victim);
                }
            }
            self.unpark_near(w, &next);
        }
    }
    fn unpark_near(&mut self, w: &dyn World, near: &Near) {
        let parked = near.parked.and_then(|key| self.saved.unpark(near.chunk, &key));
        if let Some(parked) = parked {
            self.bring_back(w, near.chunk, &aged(&parked, self.now));
        }
    }
    /// Too many: the farthest go to their files alone.
    fn cap_parked(&mut self, w: &dyn World, name: Names<'_>) {
        let over = self.saved.parked_count().saturating_sub(MAX_PARKED);
        if over == 0 {
            return;
        }
        let Some(eye) = w.player() else { return };
        let mut held = self.parked_by_distance(eye);
        held.extend(self.drawn_by_distance(eye));
        held.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        let farthest = held.split_off(held.len() - over);
        let (mut chunks, mut let_go, mut freed) = (HashSet::new(), Vec::new(), 0);
        for n in farthest {
            chunks.insert(n.chunk);
            if let Some(key) = n.parked {
                let_go.push((n.chunk, key));
            } else if let Some(id) = n.tile
                && let Some(key) = self.tiles.get(&id).map(face_key)
                && self.park(id, name)
            {
                if self.saved.parked.get(&n.chunk).is_some_and(|here| here.contains_key(&key)) {
                    let_go.push((n.chunk, key));
                }
                self.remove(id);
                freed += 1;
            }
        }
        self.write_saved(&chunks, name);
        for (chunk, key) in let_go {
            if self.saved.unpark(chunk, &key).is_some() {
                self.saved.keep_in_file(chunk, key);
            }
        }
        for near in self.parked_by_distance(eye).into_iter().take(freed) {
            self.unpark_near(w, &near);
        }
    }

    /// `write`
    fn write_saved(&mut self, chunks: &HashSet<i64>, name: Names<'_>) {
        let Some(world) = self.saved.world.clone().filter(|_| !chunks.is_empty()) else { return };
        let now = self.now;
        let mut live: HashMap<i64, Vec<SavedTile>> = HashMap::new();
        for t in self.tiles.values() {
            let c = chunk_of(t.pos);
            if chunks.contains(&c)
                && let Some(tile) = save_tile(t, now, name)
            {
                live.entry(c).or_default().push(tile);
            }
        }
        /// What a region is to be given: replaced, merged and kept.
        type Change = (Chunks, Chunks, HashMap<i64, HashSet<FaceKey>>);
        let mut changes: BTreeMap<i64, Change> = BTreeMap::new();
        let s = &mut self.saved;
        for &c in chunks {
            let region = region_of(c);
            let mut tiles = live.remove(&c).unwrap_or_default();
            tiles.extend(s.parked.get(&c).into_iter().flat_map(BTreeMap::values).map(|p| aged(p, now)));
            let known = s.known.contains(&c);
            s.unsaved.remove(&c);
            if let Some(away) = s.away.get_mut(&c) {
                for t in &tiles {
                    away.remove(&t.key());
                }
                if away.is_empty() {
                    s.away.remove(&c);
                } else if known {
                    changes.entry(region).or_default().2.insert(c, away.clone());
                }
            }
            if tiles.is_empty() && (!known || !s.regions.contains(&region)) {
                continue;
            }
            if !tiles.is_empty() {
                s.regions.insert(region);
            }
            let change = changes.entry(region).or_default();
            if known { &mut change.0 } else { &mut change.1 }.insert(c, tiles);
        }
        for (region, (replace, merge, keep)) in changes {
            if replace.is_empty() && merge.is_empty() {
                continue;
            }
            let file = store::region_file(&root(), &world, &s.dimension, chunk_xz(region));
            let answers = s.answers.clone();
            s.submit(move || match store::update(&file, replace, merge, &keep) {
                Ok(None) => {}
                Ok(Some(aside)) => {
                    tell(&answers, Answer::Bad { file, what: format!("kept aside as {aside}"), why: None });
                }
                Err(e) => tell(&answers, Answer::Bad { file, what: "write".into(), why: Some(e) }),
            });
        }
    }
}
