//! `Worlds`: dynamic multi-world. Each connection caches into a fresh world; worlds whose chunk
//! fingerprints agree are merged, ones that disagree are kept apart.
//!
//! The logic only. NBT, region files and chunk decoding are the game module's, which does the
//! returned [`Write`]s and [`Copy`]s in order on the one save thread.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::tracker::ChunkPos;

const MATCH_THRESHOLD: usize = 10;
const MISMATCH_THRESHOLD: usize = 100;

/// `ChunkPos.pack`, `RegionPos.toLong`
pub fn pack(x: i32, z: i32) -> i64 {
    (i64::from(z) << 32) | i64::from(x as u32)
}

pub fn unpack(key: i64) -> (i32, i32) {
    (key as i32, (key >> 32) as i32)
}

fn region_of(chunk: ChunkPos) -> i64 {
    pack(chunk.0 >> 5, chunk.1 >> 5)
}

/// `Worlds.Region`, per chunk of one region: age in millis (0 no chunk, 1 unknown) and
/// fingerprint (0 unknown, 1 low quality).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Region {
    pub chunks: BTreeMap<i64, i64>,
    pub fingerprints: BTreeMap<i64, i64>,
    pub dirty: bool,
}

impl Region {
    /// A region cached before there was any metadata.
    pub fn unknown(region: (i32, i32)) -> Self {
        let mut out = Self::default();
        for x in 0..32 {
            for z in 0..32 {
                let chunk = pack((region.0 << 5) + x, (region.1 << 5) + z);
                out.chunks.insert(chunk, 1);
                out.fingerprints.insert(chunk, 0);
            }
        }
        out
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Match {
    pub matching: BTreeSet<i64>,
    pub mismatching: BTreeSet<i64>,
}

/// One world as `worlds.meta` holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MetaWorld {
    pub id: i32,
    pub version: i32,
    pub regions: Vec<i64>,
    pub merging_into: Option<i32>,
    pub matches: Vec<(i32, Match)>,
    pub non_matching: Vec<i32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub worlds: Vec<MetaWorld>,
    pub next_world: i32,
}

/// A region's metadata file: `None` when there is none yet.
pub type ReadRegion = fn(&Path, (i32, i32)) -> Option<Region>;

/// Work for the save thread.
pub enum Write {
    Meta(PathBuf, Meta),
    Region(PathBuf, Region),
    Copy(CopyJob),
    /// Delete the merged world's files, but never `worlds.meta`, then the folder if empty.
    Delete(PathBuf, Arc<Mutex<bool>>),
}

/// `CopyJob`s of one region.
pub struct CopyJob {
    pub from: PathBuf,
    pub to: PathBuf,
    /// Chunk, source age, target age.
    pub chunks: Vec<(i64, i64, i64)>,
    /// Chunk and the age it was copied with.
    pub done: Arc<Mutex<Option<Vec<(i64, i64)>>>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    BlockedByOtherMerge,
    Idle,
    Copying,
    DeleteSourceStorage,
}

struct Merge {
    stage: Stage,
    active: i64,
    copied: Arc<Mutex<Option<Vec<(i64, i64)>>>>,
    deleted: Arc<Mutex<bool>>,
    jobs: usize,
}

impl Default for Merge {
    fn default() -> Self {
        Self { stage: Stage::BlockedByOtherMerge, active: 0, copied: Default::default(), deleted: Default::default(), jobs: 0 }
    }
}

struct World {
    id: i32,
    version: i32,
    known: BTreeSet<i64>,
    regions: HashMap<i64, Region>,
    merging_into: Option<i32>,
    non_matching: BTreeSet<i32>,
    merge: Option<Merge>,
    meta_dirty: bool,
    content_dirty: bool,
}

impl World {
    fn new(id: i32, version: i32) -> Self {
        Self {
            id,
            version,
            known: BTreeSet::new(),
            regions: HashMap::new(),
            merging_into: None,
            non_matching: BTreeSet::new(),
            merge: None,
            meta_dirty: false,
            content_dirty: false,
        }
    }
}

/// Where `loadTag` looks: the newest of `unknown` by their own `age`, unless `best` is newer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sources {
    pub best: Option<(PathBuf, i64)>,
    pub unknown: Vec<PathBuf>,
}

/// `ComputeLegacyFingerprintJob`
#[derive(Clone, Debug, PartialEq)]
pub struct Legacy {
    pub world: i32,
    pub chunk: ChunkPos,
    pub directory: PathBuf,
}

/// What a command prints: `true` marks an error.
pub type Lines = Vec<(String, bool)>;

pub struct Worlds {
    directory: PathBuf,
    /// The running game's data version.
    version: i32,
    read: ReadRegion,
    worlds: BTreeMap<i32, World>,
    outdated: Vec<World>,
    /// `matchingWorlds`, by the two ids, the lower first.
    matches: BTreeMap<(i32, i32), Match>,
    pending_merges: Vec<(i32, u64)>,
    next: i32,
    current: i32,
    dirty: bool,
    meta_dirty: bool,
    observations: VecDeque<(ChunkPos, i64)>,
    legacy: VecDeque<Legacy>,
    /// The legacy job the first observation waits for.
    blocked: Option<(i32, ChunkPos)>,
    /// `/bobby worlds full` waits for the fingerprints it asked for.
    info_wanted: bool,
    now: u64,
    last_save: u64,
    writes: Vec<Write>,
    /// What Java logs; the game writes it out.
    pub logs: Vec<String>,
}

fn world_directory(directory: &Path, id: i32) -> PathBuf {
    if id == 0 { directory.to_owned() } else { directory.join(id.to_string()) }
}

fn pair(a: i32, b: i32) -> (i32, i32) {
    (a.min(b), a.max(b))
}

/// The regions that have a region file, `FakeChunkStorage.getRegions`.
fn region_files(directory: &Path) -> Vec<i64> {
    std::fs::read_dir(directory)
        .map(|it| {
            it.flatten()
                .filter_map(|e| e.file_name().to_str().and_then(crate::storage::region_of))
                .map(|(x, z)| pack(x, z))
                .collect()
        })
        .unwrap_or_default()
}

impl Worlds {
    /// `Worlds(directory)`: `meta` is `worlds.meta` if it could be read.
    pub fn new(directory: PathBuf, meta: Option<Meta>, version: i32, read: ReadRegion, now: u64) -> Self {
        let mut this = Self {
            directory,
            version,
            read,
            worlds: BTreeMap::new(),
            outdated: Vec::new(),
            matches: BTreeMap::new(),
            pending_merges: Vec::new(),
            next: 1,
            current: 0,
            dirty: false,
            meta_dirty: false,
            observations: VecDeque::new(),
            legacy: VecDeque::new(),
            blocked: None,
            info_wanted: false,
            now,
            last_save: 0,
            writes: Vec::new(),
            logs: Vec::new(),
        };
        this.load(meta);
        this
    }

    fn load(&mut self, meta: Option<Meta>) {
        match meta {
            None if !self.directory.exists() => self.next = 1,
            None => {
                let mut ids = vec![0];
                if let Ok(entries) = std::fs::read_dir(&self.directory) {
                    ids.extend(
                        entries
                            .flatten()
                            .filter(|e| e.path().is_dir())
                            .filter_map(|e| e.file_name().to_str().and_then(|n| n.parse::<i32>().ok())),
                    );
                }
                for id in ids {
                    let mut world = World::new(id, 0);
                    world.known = region_files(&world_directory(&self.directory, id)).into_iter().collect();
                    self.outdated.push(world);
                }
                self.next = self.outdated.iter().map(|w| w.id).max().unwrap_or(0) + 1;
            }
            Some(meta) => {
                for stored in meta.worlds {
                    let mut world = World::new(stored.id, stored.version);
                    world.known = stored.regions.into_iter().collect();
                    world.merging_into = stored.merging_into;
                    world.non_matching = stored.non_matching.into_iter().collect();
                    for (other, found) in stored.matches {
                        let entry = self.matches.entry(pair(stored.id, other)).or_default();
                        entry.matching.extend(found.matching);
                        entry.mismatching.extend(found.mismatching);
                    }
                    if world.version == self.version {
                        self.worlds.insert(world.id, world);
                    } else {
                        self.outdated.push(world);
                    }
                }
                self.next = meta.next_world;
            }
        }
        self.current = self.next;
        self.next += 1;
        self.worlds.insert(self.current, World::new(self.current, self.version));
        let empty: Vec<i32> = self
            .worlds
            .values()
            .filter(|w| w.known.is_empty() && w.merging_into.is_none() && w.id != self.current)
            .map(|w| w.id)
            .collect();
        for id in empty {
            self.merge(id, self.current);
        }
    }

    pub fn has_outdated(&self) -> bool {
        !self.outdated.is_empty()
    }

    pub fn outdated_directories(&self) -> Vec<(i32, PathBuf)> {
        self.outdated.iter().map(|w| (w.id, world_directory(&self.directory, w.id))).collect()
    }

    /// `markAsUpToDate`
    pub fn mark_up_to_date(&mut self, id: i32) {
        let Some(at) = self.outdated.iter().position(|w| w.id == id) else { return };
        let mut world = self.outdated.remove(at);
        world.version = self.version;
        world.meta_dirty = true;
        self.dirty = true;
        self.worlds.insert(id, world);
    }

    /// `startNewWorld`, on each new level.
    pub fn start_new_world(&mut self) {
        if self.worlds.get(&self.current).is_none_or(|w| w.known.is_empty()) {
            return;
        }
        self.current = self.next;
        self.next += 1;
        self.worlds.insert(self.current, World::new(self.current, self.version));
    }

    pub fn current_directory(&self) -> PathBuf {
        world_directory(&self.directory, self.current)
    }

    fn region_file(&self, world: i32, region: i64) -> PathBuf {
        let (x, z) = unpack(region);
        world_directory(&self.directory, world).join(format!("r.{x}.{z}.meta"))
    }

    fn load_region(&mut self, world: i32, region: i64) {
        if self.worlds.get(&world).is_none_or(|w| w.regions.contains_key(&region)) {
            return;
        }
        let loaded = (self.read)(&self.region_file(world, region), unpack(region))
            .unwrap_or_else(|| Region::unknown(unpack(region)));
        if let Some(world) = self.worlds.get_mut(&world) {
            world.regions.insert(region, loaded);
        }
    }

    /// `loadTag`
    pub fn sources(&mut self, chunk: ChunkPos) -> Sources {
        let (region, key) = (region_of(chunk), pack(chunk.0, chunk.1));
        let candidates: Vec<i32> = self
            .worlds
            .values()
            .filter(|w| (w.id == self.current || w.merging_into == Some(self.current)) && w.known.contains(&region))
            .map(|w| w.id)
            .collect();
        let mut out = Sources::default();
        for id in candidates {
            self.load_region(id, region);
            let age = self.worlds[&id].regions.get(&region).and_then(|r| r.chunks.get(&key)).copied().unwrap_or(0);
            let directory = world_directory(&self.directory, id);
            if age == 1 {
                out.unknown.push(directory);
            } else if age > 0 && out.best.as_ref().is_none_or(|(_, best)| age > *best) {
                out.best = Some((directory, age));
            }
        }
        out
    }

    /// `setFingerprint`
    fn set_fingerprint(&mut self, world: i32, chunk: ChunkPos, fingerprint: i64) {
        let (region, key) = (region_of(chunk), pack(chunk.0, chunk.1));
        let now = self.now as i64;
        let Some(w) = self.worlds.get_mut(&world) else { return };
        if w.known.insert(region) {
            w.meta_dirty = true;
            self.dirty = true;
            w.regions.insert(region, Region::default());
        }
        self.load_region(world, region);
        let Some(w) = self.worlds.get_mut(&world) else { return };
        let Some(r) = w.regions.get_mut(&region) else { return };
        if r.fingerprints.insert(key, fingerprint).unwrap_or(0) != fingerprint {
            r.chunks.insert(key, now);
            r.dirty = true;
            w.content_dirty = true;
            self.dirty = true;
        }
    }

    /// `observeChunk`: a chunk of the current world was seen with this fingerprint.
    pub fn observe(&mut self, chunk: ChunkPos, fingerprint: i64) {
        self.observations.push_back((chunk, fingerprint));
        self.process_observations();
    }

    /// `recheckChunks`, after an upgrade.
    pub fn recheck(&mut self, chunks: impl IntoIterator<Item = ChunkPos>) {
        for chunk in chunks {
            let (region, key) = (region_of(chunk), pack(chunk.0, chunk.1));
            let known = self
                .worlds
                .get(&self.current)
                .and_then(|w| w.regions.get(&region))
                .and_then(|r| r.fingerprints.get(&key))
                .copied()
                .unwrap_or(0);
            if known != 0 {
                self.observations.push_back((chunk, known));
            }
        }
        self.process_observations();
    }

    fn process_observations(&mut self) {
        while self.blocked.is_none() {
            let Some(&(chunk, fingerprint)) = self.observations.front() else { break };
            match self.try_observe(chunk, fingerprint) {
                Some(world) => self.blocked = Some((world, chunk)),
                None => {
                    self.observations.pop_front();
                }
            }
        }
    }

    /// `tryObserveChunk`: `Some(world)` when that world's fingerprint of the chunk is computed first.
    fn try_observe(&mut self, chunk: ChunkPos, fingerprint: i64) -> Option<i32> {
        let current = self.current;
        self.set_fingerprint(current, chunk, fingerprint);
        let separate = self.worlds.get(&current)?.non_matching.clone();
        if self.worlds.len() == separate.len() + 1 {
            return None;
        }
        let (region, key) = (region_of(chunk), pack(chunk.0, chunk.1));
        let others: Vec<i32> = self
            .worlds
            .values()
            .filter(|w| {
                w.id != current && w.merging_into.is_none() && !separate.contains(&w.id) && w.known.contains(&region)
            })
            .map(|w| w.id)
            .collect();
        for id in others {
            self.load_region(id, region);
            let Some(r) = self.worlds[&id].regions.get(&region) else { continue };
            if !r.chunks.contains_key(&key) {
                continue;
            }
            let theirs = r.fingerprints.get(&key).copied().unwrap_or(0);
            if theirs == 0 {
                self.request_legacy(id, chunk);
                return Some(id);
            }
            if fingerprint == 1 && theirs == 1 {
                continue;
            }
            let found = self.matches.entry(pair(id, current)).or_default();
            let (changed, count, threshold) = if theirs == fingerprint {
                (found.matching.insert(key), found.matching.len(), MATCH_THRESHOLD)
            } else {
                (found.mismatching.insert(key), found.mismatching.len(), MISMATCH_THRESHOLD)
            };
            if count > threshold && !self.pending_merges.iter().any(|(w, _)| *w == id) {
                self.pending_merges.push((id, self.now));
            }
            if changed {
                for id in [id, current] {
                    if let Some(w) = self.worlds.get_mut(&id) {
                        w.meta_dirty = true;
                    }
                }
            }
        }
        None
    }

    fn request_legacy(&mut self, world: i32, chunk: ChunkPos) {
        if !self.legacy.iter().any(|l| l.world == world && l.chunk == chunk) {
            let directory = world_directory(&self.directory, world);
            self.legacy.push_back(Legacy { world, chunk, directory });
        }
    }

    /// The legacy jobs, oldest first; they stay counted until [`Self::legacy_done`].
    pub fn legacy_jobs(&self, limit: usize) -> Vec<Legacy> {
        self.legacy.iter().take(limit).cloned().collect()
    }

    pub fn legacy_count(&self) -> usize {
        self.legacy.len()
    }

    /// 0: the chunk is not there after all.
    pub fn legacy_done(&mut self, world: i32, chunk: ChunkPos, fingerprint: i64) {
        let Some(at) = self.legacy.iter().position(|l| l.world == world && l.chunk == chunk) else { return };
        self.legacy.remove(at);
        let (region, key) = (region_of(chunk), pack(chunk.0, chunk.1));
        if fingerprint == 0 {
            if let Some(w) = self.worlds.get_mut(&world)
                && let Some(r) = w.regions.get_mut(&region)
            {
                r.chunks.remove(&key);
                r.fingerprints.remove(&key);
                r.dirty = true;
                w.content_dirty = true;
                self.dirty = true;
            }
        } else {
            self.set_fingerprint(world, chunk, fingerprint);
        }
        if self.blocked == Some((world, chunk)) {
            self.blocked = None;
            self.process_observations();
        }
    }

    /// `update`, once a frame. `true` when a world was merged into the current one, so that
    /// missing chunks are loaded from the cache again.
    pub fn update(&mut self, now: u64) -> bool {
        self.now = now;
        // Java saves every 10 s and on every way out; Horizon can quit without telling the mod
        if self.dirty && now.saturating_sub(self.last_save) > 1_000 {
            self.schedule_save();
        }
        let merging: Vec<i32> = self.worlds.values().filter(|w| w.merging_into.is_some()).map(|w| w.id).collect();
        for id in merging {
            if self.process_merge(id) {
                self.worlds.remove(&id);
                self.meta_dirty = true;
                self.dirty = true;
            }
        }
        self.process_pending_merges()
    }

    fn process_pending_merges(&mut self) -> bool {
        let mut merged = false;
        while let Some(&(target, since)) = self.pending_merges.first() {
            if since + 1_000 > self.now {
                break;
            }
            self.pending_merges.remove(0);
            let current = self.current;
            let (Some(t), Some(c)) = (self.worlds.get(&target), self.worlds.get(&current)) else { continue };
            if c.merging_into.is_some() || t.merging_into.is_some() {
                continue;
            }
            let found = self.matches.entry(pair(target, current)).or_default();
            let (matching, mismatching) = (found.matching.len(), found.mismatching.len());
            if matching.saturating_sub(mismatching * 2) > MATCH_THRESHOLD {
                self.logs.push(format!(
                    "Merging world {current} into {target}: {matching} chunks matching, {mismatching} chunks mismatching"
                ));
                self.merge(current, target);
                merged = true;
            } else if mismatching.saturating_sub(matching * 2) > MISMATCH_THRESHOLD {
                self.logs.push(format!(
                    "Marking worlds {current} and {target} as separate: {matching} chunks matching, {mismatching} chunks mismatching"
                ));
                for (a, b) in [(current, target), (target, current)] {
                    if let Some(w) = self.worlds.get_mut(&a) {
                        w.non_matching.insert(b);
                        w.meta_dirty = true;
                    }
                }
                self.matches.remove(&pair(target, current));
            }
        }
        merged
    }

    /// The world `id` ends up in.
    fn target_of(&self, mut id: i32) -> i32 {
        for _ in 0..self.worlds.len() {
            match self.worlds.get(&id).and_then(|w| w.merging_into) {
                Some(next) => id = next,
                None => break,
            }
        }
        id
    }

    fn merge(&mut self, source: i32, target: i32) {
        let target = self.target_of(target);
        let Some(w) = self.worlds.get_mut(&source) else { return };
        w.merging_into = Some(target);
        w.meta_dirty = true;
        for w in self.worlds.values_mut() {
            if w.merging_into == Some(source) {
                w.merging_into = Some(target);
                w.meta_dirty = true;
            }
        }
        if source == self.current {
            self.current = target;
            self.meta_dirty = true;
        }
        self.dirty = true;
    }

    /// `processMerge`: one step per call that has to wait. `true` when the source is gone.
    fn process_merge(&mut self, source: i32) -> bool {
        let Some(target) = self.worlds.get(&source).and_then(|w| w.merging_into) else { return false };
        if !self.worlds.contains_key(&target) {
            return false;
        }
        let Some(mut state) = self.worlds.get_mut(&source).map(|w| w.merge.take().unwrap_or_default()) else {
            return false;
        };
        let mut finished = false;
        loop {
            match state.stage {
                Stage::BlockedByOtherMerge => {
                    if self.worlds.values().any(|w| w.merging_into == Some(source)) {
                        break;
                    }
                    state.stage = Stage::Idle;
                }
                Stage::Idle => {
                    let Some(region) = self.worlds[&source].known.first().copied() else {
                        state.stage = Stage::DeleteSourceStorage;
                        state.deleted = Default::default();
                        let directory = world_directory(&self.directory, source);
                        self.writes.push(Write::Delete(directory, state.deleted.clone()));
                        break;
                    };
                    state.active = region;
                    self.load_region(source, region);
                    if self.worlds[&target].known.contains(&region) {
                        self.load_region(target, region);
                    } else if let Some(w) = self.worlds.get_mut(&target) {
                        w.known.insert(region);
                        w.regions.insert(region, Region::default());
                        w.meta_dirty = true;
                        self.dirty = true;
                    }
                    let from = &self.worlds[&source].regions[&region];
                    let into = &self.worlds[&target].regions[&region];
                    let chunks: Vec<(i64, i64, i64)> = from
                        .chunks
                        .iter()
                        .filter_map(|(&chunk, &age)| {
                            let theirs = into.chunks.get(&chunk).copied().unwrap_or(0);
                            (theirs <= age).then_some((chunk, age, theirs))
                        })
                        .collect();
                    state.jobs = chunks.len();
                    state.copied = Default::default();
                    self.writes.push(Write::Copy(CopyJob {
                        from: world_directory(&self.directory, source),
                        to: world_directory(&self.directory, target),
                        chunks,
                        done: state.copied.clone(),
                    }));
                    state.stage = Stage::Copying;
                }
                Stage::Copying => {
                    let Some(copied) = state.copied.lock().unwrap_or_else(|e| e.into_inner()).take() else { break };
                    let region = state.active;
                    self.load_region(source, region);
                    self.load_region(target, region);
                    let prints: Vec<(i64, i64, i64)> = copied
                        .into_iter()
                        .filter(|(_, age)| *age != 0)
                        .map(|(chunk, age)| {
                            let print = self.worlds[&source]
                                .regions
                                .get(&region)
                                .and_then(|r| r.fingerprints.get(&chunk))
                                .copied()
                                .unwrap_or(0);
                            (chunk, age, print)
                        })
                        .collect();
                    if let Some(w) = self.worlds.get_mut(&target) {
                        if let Some(r) = w.regions.get_mut(&region) {
                            for (chunk, age, print) in prints {
                                r.chunks.insert(chunk, age);
                                r.fingerprints.insert(chunk, print);
                            }
                            r.dirty = true;
                        }
                        w.content_dirty = true;
                    }
                    // the target's metadata is queued before the source's loses the region
                    self.schedule_save();
                    if let Some(w) = self.worlds.get_mut(&source) {
                        w.known.remove(&region);
                        w.regions.remove(&region);
                        w.content_dirty = true;
                        w.meta_dirty = true;
                    }
                    self.dirty = true;
                    state.stage = Stage::Idle;
                    // one region a frame
                    break;
                }
                Stage::DeleteSourceStorage => {
                    if !*state.deleted.lock().unwrap_or_else(|e| e.into_inner()) {
                        break;
                    }
                    for w in self.worlds.values_mut() {
                        if w.non_matching.remove(&source) {
                            w.meta_dirty = true;
                            self.dirty = true;
                        }
                    }
                    let before = self.matches.len();
                    self.matches.retain(|(a, b), _| *a != source && *b != source);
                    if before != self.matches.len() {
                        self.meta_dirty = true;
                        self.dirty = true;
                    }
                    finished = true;
                    break;
                }
            }
        }
        if let Some(w) = self.worlds.get_mut(&source) {
            w.merge = Some(state);
        }
        finished
    }

    fn meta(&self) -> Meta {
        let worlds = self
            .worlds
            .values()
            .chain(&self.outdated)
            .map(|w| MetaWorld {
                id: w.id,
                version: w.version,
                regions: w.known.iter().copied().collect(),
                merging_into: w.merging_into,
                matches: self
                    .matches
                    .iter()
                    .filter_map(|(&(a, b), found)| {
                        let other = if a == w.id { b } else if b == w.id { a } else { return None };
                        Some((other, found.clone()))
                    })
                    .collect(),
                non_matching: w.non_matching.iter().copied().collect(),
            })
            .collect();
        Meta { worlds, next_world: self.next }
    }

    /// `scheduleSave`; `close` calls it for what is still dirty.
    pub fn schedule_save(&mut self) {
        self.last_save = self.now;
        self.dirty = false;
        let mut writes = Vec::new();
        for world in self.worlds.values_mut() {
            self.meta_dirty |= std::mem::take(&mut world.meta_dirty);
            if !std::mem::take(&mut world.content_dirty) {
                continue;
            }
            for (&region, data) in &mut world.regions {
                if std::mem::take(&mut data.dirty) {
                    writes.push((world.id, region, data.clone()));
                }
            }
        }
        for (world, region, data) in writes {
            let file = self.region_file(world, region);
            self.writes.push(Write::Region(file, data));
        }
        if std::mem::take(&mut self.meta_dirty) {
            let meta = self.meta();
            self.writes.push(Write::Meta(self.directory.join("worlds.meta"), meta));
        }
    }

    /// `close`
    pub fn close(&mut self) {
        if self.dirty {
            self.schedule_save();
        }
    }

    pub fn take_writes(&mut self) -> Vec<Write> {
        std::mem::take(&mut self.writes)
    }

    fn count(world: &World, filter: fn(i64) -> bool) -> usize {
        world.regions.values().map(|r| r.fingerprints.values().filter(|&&f| filter(f)).count()).sum()
    }

    /// `sendInfo`
    pub fn info(&mut self, load_all: bool) -> Lines {
        let mut out: Lines = Vec::new();
        let mut line = |text: String| out.push((text, false));
        let mut all_known = true;
        line(String::new());
        for world in self.worlds.values() {
            let unloaded = world.known.len().saturating_sub(world.regions.len());
            let known = Self::count(world, |f| f != 0);
            let low = Self::count(world, |f| f == 1);
            let unknown = Self::count(world, |f| f == 0);
            if unloaded > 0 || unknown > 0 {
                all_known = false;
            }
            line(format!("World {}:", world.id));
            line(format!("  - Regions: {} ({} loaded, 0 loading)", world.known.len(), world.regions.len()));
            line(format!("  - Chunks: {known} ({low} low quality)"));
            if unknown > 0 {
                line(format!("             (+ up to {unknown} of unknown state)"));
            }
            if unloaded > 0 {
                line(format!("             (+ up to {} in non-loaded regions)", unloaded * 32 * 32));
            }
            let found: Vec<(i32, &Match)> = self
                .worlds
                .keys()
                .filter_map(|&other| {
                    (other != world.id).then(|| self.matches.get(&pair(world.id, other)).map(|m| (other, m))).flatten()
                })
                .collect();
            if !found.is_empty() {
                line("  - Matching against other worlds:".into());
                for (other, m) in found {
                    line(format!(
                        "    - World {other}: {}/{} chunks matching/mismatching",
                        m.matching.len(),
                        m.mismatching.len()
                    ));
                }
            }
            if !world.non_matching.is_empty() {
                let ids: Vec<String> = world.non_matching.iter().map(ToString::to_string).collect();
                line(format!("  - Not matching against worlds: {}", ids.join(", ")));
            }
            if let Some(target) = world.merging_into {
                line(format!("  - In the process of being merged into {target}"));
                if let Some(state) = &world.merge {
                    let (x, z) = unpack(state.active);
                    line(format!("    - Region: RegionPos[x={x}, z={z}]"));
                    line(format!("    - Stage: {:?}", state.stage));
                    let (pending, done) = if state.stage == Stage::Copying { (state.jobs, 0) } else { (0, 0) };
                    line(format!("    - Copy jobs: {pending}/0/{done} pending/active/done"));
                }
            }
        }
        if !self.outdated.is_empty() {
            line("Outdated worlds (run `/bobby upgrade`):".into());
            for world in &self.outdated {
                line(format!("  - World {} ({} regions)", world.id, world.known.len()));
            }
        }
        if !self.legacy.is_empty() {
            line(format!("Fingerprint jobs: {} remaining", self.legacy.len()));
        }
        if all_known {
            return out;
        }
        line(String::new());
        if !load_all {
            line("Run `/bobby worlds full` to load non-loaded regions and compute the state of currently unknown chunks.".into());
            return out;
        }
        let unloaded: Vec<(i32, i64)> = self
            .worlds
            .values()
            .flat_map(|w| w.known.iter().filter(|r| !w.regions.contains_key(r)).map(|&r| (w.id, r)))
            .collect();
        if !unloaded.is_empty() {
            line(format!("Loading {} regions.. (run `/bobby worlds` to see progress)", unloaded.len()));
            for (world, region) in unloaded {
                self.load_region(world, region);
            }
            out.extend(self.info(true));
            return out;
        }
        let unknown: Vec<(i32, ChunkPos)> = self
            .worlds
            .values()
            .flat_map(|w| {
                w.regions.values().flat_map(|r| {
                    r.fingerprints.iter().filter(|(_, f)| **f == 0).map(|(&c, _)| (w.id, unpack(c)))
                })
            })
            .collect();
        if !unknown.is_empty() {
            line(format!("Computing fingerprints for {} chunks.. (run `/bobby worlds` to see progress)", unknown.len()));
            for (world, chunk) in unknown {
                let directory = world_directory(&self.directory, world);
                self.legacy.push_back(Legacy { world, chunk, directory });
            }
            self.legacy.make_contiguous().sort_by_key(|l| l.world);
            let mut seen = std::collections::HashSet::new();
            self.legacy.retain(|l| seen.insert((l.world, l.chunk)));
            self.info_wanted = true;
        }
        out
    }

    /// The info `/bobby worlds full` prints once its fingerprints are computed.
    pub fn take_info(&mut self) -> Option<Lines> {
        if !self.info_wanted || !self.legacy.is_empty() {
            return None;
        }
        self.info_wanted = false;
        Some(self.info(false))
    }

    /// `userRequestedFork`
    pub fn user_fork(&mut self) -> Lines {
        let previous = self.current;
        self.current = self.next;
        self.next += 1;
        let mut world = World::new(self.current, self.version);
        world.non_matching.insert(previous);
        self.worlds.insert(self.current, world);
        if let Some(w) = self.worlds.get_mut(&previous) {
            w.non_matching.insert(self.current);
        }
        self.meta_dirty = true;
        self.dirty = true;
        vec![(format!("Created and switched to world {}.", self.current), false)]
    }

    /// `userRequestedMerge`
    pub fn user_merge(&mut self, source: i32, target: i32) -> Lines {
        let mut out = Lines::new();
        for id in [source, target] {
            if !self.worlds.contains_key(&id) {
                out.push((format!("No active world with id {id}. Run `/bobby worlds` for a list of available worlds."), true));
            }
        }
        if !out.is_empty() {
            return out;
        }
        let target = self.target_of(target);
        if target == source {
            return vec![("Target world is already being merged into source world.".into(), true)];
        }
        self.merge(source, target);
        vec![(format!("Queued merge of {source} into {target}. Run `/bobby worlds` for status."), false)]
    }
}

/// FarmHash `Fingerprint64` (farmhashna), as Guava's `farmHashFingerprint64`.
pub fn fingerprint64(s: &[u8]) -> u64 {
    const K0: u64 = 0xc3a5c85c97cb3127;
    const K1: u64 = 0xb492b66fbe98f273;
    const K2: u64 = 0x9ae16a3b2f90404f;
    let n = s.len();
    let f64at = |i: usize| u64::from_le_bytes(s[i..i + 8].try_into().unwrap_or_default());
    let f32at = |i: usize| u64::from(u32::from_le_bytes(s[i..i + 4].try_into().unwrap_or_default()));
    let mix = |v: u64| v ^ (v >> 47);
    let len16 = |u: u64, v: u64, mul: u64| {
        let a = mix((u ^ v).wrapping_mul(mul));
        mix((v ^ a).wrapping_mul(mul)).wrapping_mul(mul)
    };
    let mul = K2.wrapping_add((n as u64).wrapping_mul(2));
    if n <= 16 {
        if n >= 8 {
            let a = f64at(0).wrapping_add(K2);
            let b = f64at(n - 8);
            let c = b.rotate_right(37).wrapping_mul(mul).wrapping_add(a);
            let d = a.rotate_right(25).wrapping_add(b).wrapping_mul(mul);
            return len16(c, d, mul);
        }
        if n >= 4 {
            return len16((n as u64).wrapping_add(f32at(0) << 3), f32at(n - 4), mul);
        }
        if n > 0 {
            let y = u64::from(s[0]) + (u64::from(s[n >> 1]) << 8);
            let z = n as u64 + (u64::from(s[n - 1]) << 2);
            return mix(y.wrapping_mul(K2) ^ z.wrapping_mul(K0)).wrapping_mul(K2);
        }
        return K2;
    }
    if n <= 32 {
        let a = f64at(0).wrapping_mul(K1);
        let b = f64at(8);
        let c = f64at(n - 8).wrapping_mul(mul);
        let d = f64at(n - 16).wrapping_mul(K2);
        return len16(
            a.wrapping_add(b).rotate_right(43).wrapping_add(c.rotate_right(30)).wrapping_add(d),
            a.wrapping_add(b.wrapping_add(K2).rotate_right(18)).wrapping_add(c),
            mul,
        );
    }
    if n <= 64 {
        let a = f64at(0).wrapping_mul(K2);
        let b = f64at(8);
        let c = f64at(n - 8).wrapping_mul(mul);
        let d = f64at(n - 16).wrapping_mul(K2);
        let y = a.wrapping_add(b).rotate_right(43).wrapping_add(c.rotate_right(30)).wrapping_add(d);
        let z = len16(y, a.wrapping_add(b.wrapping_add(K2).rotate_right(18)).wrapping_add(c), mul);
        let e = f64at(16).wrapping_mul(mul);
        let f = f64at(24);
        let g = y.wrapping_add(f64at(n - 32)).wrapping_mul(mul);
        let h = z.wrapping_add(f64at(n - 24)).wrapping_mul(mul);
        return len16(
            e.wrapping_add(f).rotate_right(43).wrapping_add(g.rotate_right(30)).wrapping_add(h),
            e.wrapping_add(f.wrapping_add(a).rotate_right(18)).wrapping_add(g),
            mul,
        );
    }
    let weak = |at: usize, a: u64, b: u64| {
        let (w, x, y, z) = (f64at(at), f64at(at + 8), f64at(at + 16), f64at(at + 24));
        let mut a = a.wrapping_add(w);
        let mut b = b.wrapping_add(a).wrapping_add(z).rotate_right(21);
        let c = a;
        a = a.wrapping_add(x).wrapping_add(y);
        b = b.wrapping_add(a.rotate_right(44));
        (a.wrapping_add(z), b.wrapping_add(c))
    };
    let seed: u64 = 81;
    let mut x = seed;
    let mut y = seed.wrapping_mul(K1).wrapping_add(113);
    let mut z = mix(y.wrapping_mul(K2).wrapping_add(113)).wrapping_mul(K2);
    let mut v = (0u64, 0u64);
    let mut w = (0u64, 0u64);
    x = x.wrapping_mul(K2).wrapping_add(f64at(0));
    let end = (n - 1) / 64 * 64;
    let mut at = 0;
    while at < end {
        x = x.wrapping_add(y).wrapping_add(v.0).wrapping_add(f64at(at + 8)).rotate_right(37).wrapping_mul(K1);
        y = y.wrapping_add(v.1).wrapping_add(f64at(at + 48)).rotate_right(42).wrapping_mul(K1);
        x ^= w.1;
        y = y.wrapping_add(v.0).wrapping_add(f64at(at + 40));
        z = z.wrapping_add(w.0).rotate_right(33).wrapping_mul(K1);
        v = weak(at, v.1.wrapping_mul(K1), x.wrapping_add(w.0));
        w = weak(at + 32, z.wrapping_add(w.1), y.wrapping_add(f64at(at + 16)));
        std::mem::swap(&mut z, &mut x);
        at += 64;
    }
    let mul = K1.wrapping_add((z & 0xff) << 1);
    let at = n - 64;
    w.0 = w.0.wrapping_add(((n - 1) & 63) as u64);
    v.0 = v.0.wrapping_add(w.0);
    w.0 = w.0.wrapping_add(v.0);
    x = x.wrapping_add(y).wrapping_add(v.0).wrapping_add(f64at(at + 8)).rotate_right(37).wrapping_mul(mul);
    y = y.wrapping_add(v.1).wrapping_add(f64at(at + 48)).rotate_right(42).wrapping_mul(mul);
    x ^= w.1.wrapping_mul(9);
    y = y.wrapping_add(v.0.wrapping_mul(9)).wrapping_add(f64at(at + 40));
    z = z.wrapping_add(w.0).rotate_right(33).wrapping_mul(mul);
    v = weak(at, v.1.wrapping_mul(mul), x.wrapping_add(w.0));
    w = weak(at + 32, z.wrapping_add(w.1), y.wrapping_add(f64at(at + 16)));
    std::mem::swap(&mut z, &mut x);
    len16(
        len16(v.0, w.0, mul).wrapping_add(mix(y).wrapping_mul(K0)).wrapping_add(z),
        len16(v.1, w.1, mul).wrapping_add(x),
        mul,
    )
}

/// `ChunkSerializer.fingerprint` of a column's opaque blocks, 4096 bits per section in `y z x`
/// order.
pub fn fingerprint(sections: usize, mut opaque: impl FnMut(usize, usize) -> bool) -> i64 {
    let mut bits = vec![0u8; sections * 4096 / 8];
    let mut low_quality = true;
    for section in 0..sections {
        for y in 0..16 {
            let mut count = 0;
            for cell in 0..256 {
                let i = y << 8 | cell;
                if opaque(section, i) {
                    let bit = section * 4096 + i;
                    bits[bit / 8] |= 1 << (bit % 8);
                    count += 1;
                }
            }
            if count > 0 && count < 256 {
                low_quality = false;
            }
        }
    }
    if low_quality {
        return 1;
    }
    // `BitSet.toByteArray` ends at the last set bit
    let end = bits.iter().rposition(|&b| b != 0).map_or(0, |at| at + 1);
    let print = fingerprint64(&bits[..end]) as i64;
    if print == 0 || print == 1 { print + 2 } else { print }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn absent(_: &Path, _: (i32, i32)) -> Option<Region> {
        None
    }

    fn empty_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bobby-worlds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Runs the merges to their end, doing what the save thread would.
    fn drive(worlds: &mut Worlds, mut now: u64) -> bool {
        let mut merged = false;
        for _ in 0..50 {
            now += 500;
            merged |= worlds.update(now);
            for write in worlds.take_writes() {
                match write {
                    Write::Copy(copy) => {
                        let done = copy.chunks.iter().map(|&(c, age, _)| (c, age)).collect();
                        *copy.done.lock().unwrap() = Some(done);
                    }
                    Write::Delete(_, done) => *done.lock().unwrap() = true,
                    _ => {}
                }
            }
        }
        merged
    }

    #[test]
    fn eleven_matching_chunks_merge_and_a_hundred_mismatches_separate() {
        let mut worlds = Worlds::new(empty_dir("merge"), None, 1, absent, 0);
        for x in 0..11 {
            worlds.observe((x, 0), 100 + i64::from(x));
        }
        worlds.close();
        let first = worlds.current;
        worlds.start_new_world();
        assert_ne!(worlds.current, first);
        worlds.update(1_000);
        for x in 0..11 {
            worlds.observe((x, 0), 100 + i64::from(x));
        }
        assert!(drive(&mut worlds, 1_000));
        assert_eq!(worlds.current, first);
        assert_eq!(worlds.worlds.len(), 1);

        worlds.user_fork();
        let second = worlds.current;
        assert!(worlds.worlds[&second].non_matching.contains(&first));
        worlds.worlds.get_mut(&second).unwrap().non_matching.clear();
        worlds.worlds.get_mut(&first).unwrap().non_matching.clear();
        for x in 0..101 {
            worlds.observe((x % 32, x / 32), 999);
        }
        // only the 11 chunks the first world knows can mismatch
        assert_eq!(worlds.matches[&pair(first, second)].mismatching.len(), 11);
        let text = worlds.info(false);
        assert!(text.iter().any(|(l, _)| l == "    - World 1: 0/11 chunks matching/mismatching"), "{text:?}");
    }

    #[test]
    fn meta_round_trips_through_load() {
        let mut worlds = Worlds::new(empty_dir("meta"), None, 7, absent, 0);
        worlds.observe((40, -3), 55);
        worlds.close();
        let meta = worlds
            .take_writes()
            .into_iter()
            .find_map(|w| match w {
                Write::Meta(_, meta) => Some(meta),
                _ => None,
            })
            .unwrap();
        let mut again = Worlds::new(worlds.directory.clone(), Some(meta.clone()), 7, absent, 0);
        assert_eq!(again.worlds.len(), 2);
        assert!(!again.has_outdated());
        assert_eq!(again.worlds[&1].known.iter().copied().collect::<Vec<_>>(), vec![pack(1, -1)]);
        // another data version keeps them apart until upgraded
        let mut old = Worlds::new(worlds.directory.clone(), Some(meta), 8, absent, 0);
        assert_eq!(old.outdated_directories().len(), 1);
        old.mark_up_to_date(1);
        assert!(!old.has_outdated());
        assert_eq!(again.user_merge(9, 1)[0].1, true);
    }

    #[test]
    fn farmhash_matches_guava() {
        // `Hashing.farmHashFingerprint64` of the bytes `i * 31 + 7`
        for (n, expected) in [
            (0, 0x9ae16a3b2f90404fu64), (1, 0x57821efdee1b7472), (3, 0x5f043801775be181), (4, 0xdcf15d9b38b260fc),
            (7, 0x545ac134b57925ff), (8, 0xd14693440d28f69a), (16, 0xd9b28ec31be83978), (17, 0xffb7cd799a150d69),
            (32, 0x5b0213e62a3ca399), (33, 0xd73bbb576c6c9808), (64, 0x56317ec658bfa4f9), (65, 0x5a5b9a92eb3061d6),
            (128, 0x62d2c1879bd73de5), (129, 0xd8e52f1caf21aae2), (511, 0xbe4d56327e0189f0), (512, 0x27f1f1da8792f8e8),
            (4095, 0xec07326183efbc16), (12288, 0xdcde71bf0c3b8532),
        ] {
            let bytes: Vec<u8> = (0..n).map(|i: usize| (i * 31 + 7) as u8).collect();
            assert_eq!(fingerprint64(&bytes), expected, "length {n}");
        }
    }

    #[test]
    fn fingerprints() {
        assert_eq!(fingerprint(1, |_, _| false), 1);
        assert_eq!(fingerprint(1, |_, i| i >> 8 == 0), 1);
        assert_ne!(fingerprint(1, |_, i| i == 0), 1);
    }
}
