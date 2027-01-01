//! Persistence: region files under `data_files()` with an in-memory LRU cache, dirty tracking and
//! debounced flushing, plus checked JSON read/write helpers.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use mod_api::{ClientHost, ConfigFileError, ConfigPath};

use crate::identity as paths;
use crate::model::coords::{self, RegionKey};
use crate::model::region::RegionData;
use crate::model::tile::Tile;

/// Encoded dirty regions held while evicted from cache; bounded so persistent write failures
/// cannot grow memory without limit.
const MAX_EVICTED_REGIONS: usize = 256;
/// Minimum delay between automatic flushes.
const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(3);

pub fn config_path(path: &str) -> Option<ConfigPath> {
    ConfigPath::new(path).ok()
}

pub fn read_bytes(host: &dyn ClientHost, path: &str) -> Option<Vec<u8>> {
    let p = config_path(path)?;
    match host.data_files().read(&p) {
        Ok(bytes) => Some(bytes),
        Err(ConfigFileError::NotFound) => None,
        Err(ConfigFileError::NoWorld) | Err(ConfigFileError::NoCallingMod) => None,
        Err(e) => {
            eprintln!("wayfinder: cannot read {path}: {e}");
            None
        }
    }
}

pub fn write_bytes(host: &dyn ClientHost, path: &str, bytes: &[u8]) -> Result<(), ConfigFileError> {
    let Some(p) = config_path(path) else {
        return Err(ConfigFileError::InvalidPath);
    };
    host.data_files().write(&p, bytes)
}

pub fn delete_file(host: &dyn ClientHost, path: &str) -> bool {
    let Some(p) = config_path(path) else {
        return false;
    };
    matches!(host.data_files().delete(&p), Ok(()))
}

/// List a folder's entry names (all pages).
pub fn list_folder(host: &dyn ClientHost, folder: &str) -> Vec<String> {
    let trimmed = folder.trim_end_matches('/');
    let root = if trimmed.is_empty() {
        ConfigPath::root()
    } else {
        let Some(p) = config_path(trimmed) else {
            return Vec::new();
        };
        p
    };
    let mut out = Vec::new();
    let mut after: Option<String> = None;
    loop {
        match host.data_files().list(&root, after.as_deref(), 1024) {
            Ok(entries) if entries.is_empty() => break,
            Ok(entries) => {
                after = entries.last().map(|e| e.name.clone());
                out.extend(entries.into_iter().map(|e| e.name));
                if out.len() >= 100_000 {
                    break;
                }
            }
            Err(e) => {
                eprintln!("wayfinder: cannot list {folder}: {e}");
                break;
            }
        }
    }
    out
}

pub fn read_json<T: serde::de::DeserializeOwned>(host: &dyn ClientHost, path: &str) -> Option<T> {
    let bytes = read_bytes(host, path)?;
    match serde_json::from_slice(&bytes) {
        Ok(value) => Some(value),
        Err(e) => {
            eprintln!("wayfinder: cannot parse {path}: {e}");
            None
        }
    }
}

pub fn write_json<T: serde::Serialize>(host: &dyn ClientHost, path: &str, value: &T) -> bool {
    match serde_json::to_vec_pretty(value) {
        Ok(bytes) => match write_bytes(host, path, &bytes) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("wayfinder: cannot write {path}: {e}");
                false
            }
        },
        Err(e) => {
            eprintln!("wayfinder: cannot encode {path}: {e}");
            false
        }
    }
}

/// The region cache of the currently open (source, dimension, map).
pub struct MapStore {
    source: String,
    dim_folder: String,
    map_id: String,
    regions: HashMap<RegionKey, RegionData>,
    dirty: HashSet<RegionKey>,
    /// Access order (front = most recent) for LRU eviction.
    lru: VecDeque<RegionKey>,
    last_flush: Option<Instant>,
    pub max_loaded: usize,
    /// The latest storage error shown to the player.
    pub last_error: Option<String>,
    /// Regions confirmed absent on disk, so a missing region costs one stat per session
    /// instead of one per recompose.
    absent: HashSet<RegionKey>,
    /// Regions the current view needs; eviction never drops them.
    pinned: HashSet<RegionKey>,
    /// Monotonic revision assigned to region contents for baked-tile invalidation.
    next_version: u64,
    /// Recent tile writes (seq, storage layer, chunk x, chunk z) so views only recompose when a
    /// change touches them.
    writes: VecDeque<(u64, i32, i32, i32)>,
    write_seq: u64,
    write_epoch: u64,
    /// Encoded regions evicted while dirty, written on the next flush instead of blocking the
    /// frame that evicted them.
    evicted: VecDeque<(RegionKey, Vec<u8>)>,
    /// Regions already reported corrupt this session so read-only reloads do not spam backups.
    corrupt: HashSet<RegionKey>,
    /// Monotonic counter incremented whenever a region is evicted from RAM.
    evict_epoch: u64,
}

impl MapStore {
    pub fn new() -> Self {
        Self {
            source: String::new(),
            dim_folder: String::new(),
            map_id: String::new(),
            regions: HashMap::new(),
            dirty: HashSet::new(),
            lru: VecDeque::new(),
            last_flush: None,
            max_loaded: 64,
            last_error: None,
            absent: HashSet::new(),
            pinned: HashSet::new(),
            next_version: 1,
            writes: VecDeque::new(),
            write_seq: 0,
            write_epoch: 0,
            evicted: VecDeque::new(),
            corrupt: HashSet::new(),
            evict_epoch: 0,
        }
    }

    pub fn evict_epoch(&self) -> u64 {
        self.evict_epoch
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn map_id(&self) -> &str {
        &self.map_id
    }

    /// Switch to another (source, dim, map), dropping the in-memory cache (call `flush` first).
    pub fn configure(&mut self, source: &str, dim_folder: &str, map_id: &str) {
        if self.source == source && self.dim_folder == dim_folder && self.map_id == map_id {
            return;
        }
        self.source = source.to_owned();
        self.dim_folder = dim_folder.to_owned();
        self.map_id = map_id.to_owned();
        self.regions.clear();
        self.dirty.clear();
        self.lru.clear();
        self.absent.clear();
        self.pinned.clear();
        self.writes.clear();
        self.write_seq = self.write_seq.wrapping_add(1);
        self.write_epoch = self.write_epoch.wrapping_add(1);
        self.evicted.clear();
        self.corrupt.clear();
    }

    pub fn write_seq(&self) -> u64 {
        self.write_seq
    }

    /// Tile writes (storage layer, chunk x, chunk z) with sequence > `since_seq`.
    pub fn recent_writes_since(
        &self,
        since_seq: u64,
    ) -> impl Iterator<Item = (i32, i32, i32)> + '_ {
        self.writes
            .iter()
            .filter(move |&&(seq, _, _, _)| seq > since_seq)
            .map(|&(_, layer, cx, cz)| (layer, cx, cz))
    }

    pub fn is_cached(&self, key: &RegionKey) -> bool {
        self.regions.contains_key(key)
    }

    pub fn region(&self, key: &RegionKey) -> Option<&RegionData> {
        self.regions.get(key)
    }

    pub fn region_keys(&self) -> impl Iterator<Item = RegionKey> + '_ {
        self.regions.keys().copied()
    }

    fn next_version(&mut self) -> u64 {
        let version = self.next_version;
        self.next_version = self.next_version.wrapping_add(1).max(1);
        version
    }

    fn touch(&mut self, key: RegionKey) {
        if self.lru.front() == Some(&key) {
            return;
        }
        if let Some(pos) = self.lru.iter().position(|k| *k == key) {
            self.lru.remove(pos);
        }
        self.lru.push_front(key);
    }

    /// Load a region from disk into the cache when missing. Read-only: a region that does not
    /// exist on disk is remembered in the negative cache and no empty entry is created.
    pub fn ensure(&mut self, host: &dyn ClientHost, key: RegionKey) {
        self.load_region(host, key, false);
    }

    fn take_evicted(&mut self, key: RegionKey) -> Option<Vec<u8>> {
        let pos = self.evicted.iter().position(|(k, _)| *k == key)?;
        self.evicted.remove(pos).map(|(_, bytes)| bytes)
    }

    fn push_evicted(&mut self, host: &dyn ClientHost, key: RegionKey, bytes: Vec<u8>) {
        if let Some(pos) = self.evicted.iter().position(|(k, _)| *k == key) {
            self.evicted.remove(pos);
        }
        self.evicted.push_back((key, bytes));
        while self.evicted.len() > MAX_EVICTED_REGIONS {
            let Some((old_key, old_bytes)) = self.evicted.pop_front() else {
                break;
            };
            if self.write_encoded(host, old_key, &old_bytes) {
                self.absent.remove(&old_key);
            } else {
                let msg = crate::i18n::tr(
                    host,
                    "wayfinder.msg.region_dropped",
                    "Map save failed; oldest unsaved region dropped",
                );
                eprintln!(
                    "wayfinder: dropping unsaved region layer {} ({}, {}) after write failure",
                    old_key.layer, old_key.x, old_key.z
                );
                if self.last_error.as_deref() != Some(&msg) {
                    self.last_error = Some(msg);
                }
            }
        }
    }

    fn load_region(&mut self, host: &dyn ClientHost, key: RegionKey, create_if_missing: bool) {
        if self.regions.contains_key(&key) {
            self.touch(key);
            return;
        }
        if self.source.is_empty() {
            return;
        }
        // Recover pending dirty bytes evicted to `self.evicted` before checking `absent` or disk.
        let mut from_evicted = false;
        let data = if let Some(bytes) = self.take_evicted(key) {
            from_evicted = true;
            self.absent.remove(&key);
            match RegionData::decode(&bytes) {
                Ok(data) => data,
                Err(e) => {
                    eprintln!("wayfinder: corrupt evicted region {key:?}: {e}");
                    RegionData::new()
                }
            }
        } else {
            if !create_if_missing && (self.absent.contains(&key) || self.corrupt.contains(&key)) {
                return;
            }
            let path = paths::region_path(
                &self.source,
                &self.dim_folder,
                &self.map_id,
                key.layer,
                key.x,
                key.z,
            );
            match read_bytes(host, &path) {
                Some(bytes) => match RegionData::decode(&bytes) {
                    Ok(data) => {
                        self.corrupt.remove(&key);
                        data
                    }
                    Err(e) => {
                        eprintln!(
                            "wayfinder: corrupt region {path}: {e}; backing up before resetting"
                        );
                        let backup_path = format!("{path}.corrupt");
                        match write_bytes(host, &backup_path, &bytes) {
                            Ok(()) => {
                                let msg = crate::i18n::tr_args(
                                    host,
                                    "wayfinder.msg.corrupt_backup",
                                    "Corrupt region file backed up to {0}",
                                    &[&backup_path],
                                );
                                self.last_error = Some(msg);
                            }
                            Err(be) => {
                                eprintln!("wayfinder: cannot write backup {backup_path}: {be}");
                                let err_s = be.to_string();
                                let msg = crate::i18n::tr_args(
                                    host,
                                    "wayfinder.msg.region_save_failed",
                                    "Could not save map region: {0}",
                                    &[&err_s],
                                );
                                self.last_error = Some(msg);
                            }
                        }
                        self.corrupt.insert(key);
                        RegionData::new()
                    }
                },
                None => {
                    if !create_if_missing {
                        self.absent.insert(key);
                        return;
                    }
                    RegionData::new()
                }
            }
        };
        let mut data = data;
        let version = self.next_version();
        data.set_version(version);
        self.regions.insert(key, data);
        if from_evicted {
            self.dirty.insert(key);
        }
        self.touch(key);
        self.evict(host);
    }

    /// Drop regions past `max_loaded`, least recently used first. Pinned regions are skipped,
    /// and dirty regions are queued for flushing before they are dropped.
    fn evict(&mut self, host: &dyn ClientHost) {
        let limit = self.max_loaded.max(4);
        let max_attempts = self.lru.len().saturating_add(4);
        let mut attempts = 0usize;
        while self.regions.len() > limit && attempts <= max_attempts {
            attempts += 1;
            let Some(key) = self
                .lru
                .iter()
                .rev()
                .find(|key| !self.pinned.contains(*key))
                .copied()
            else {
                break;
            };
            if let Some(pos) = self.lru.iter().position(|k| *k == key) {
                self.lru.remove(pos);
            }
            if self.dirty.contains(&key) {
                let encoded = {
                    let region = self.regions.get_mut(&key).expect("dirty region is cached");
                    if region.is_empty() {
                        None
                    } else {
                        Some(region.encode())
                    }
                };
                self.dirty.remove(&key);
                if let Some(bytes) = encoded {
                    self.push_evicted(host, key, bytes);
                }
            }
            self.regions.remove(&key);
            self.absent.remove(&key);
            self.evict_epoch = self.evict_epoch.wrapping_add(1);
        }
    }

    /// Mutate the region for `layer`/`(cx, cz)`'s region, interning palette entries and writing one
    /// chunk tile. Returns false when no world/map is configured.
    pub fn write_tile<F>(
        &mut self,
        host: &dyn ClientHost,
        layer: i32,
        cx: i32,
        cz: i32,
        build: F,
    ) -> bool
    where
        F: FnOnce(&mut RegionData) -> Tile,
    {
        if self.source.is_empty() {
            return false;
        }
        let key = RegionKey::new(
            layer,
            coords::region_of_chunk(cx),
            coords::region_of_chunk(cz),
        );
        self.absent.remove(&key);
        self.corrupt.remove(&key);
        if !self.regions.contains_key(&key) {
            self.load_region(host, key, true);
        } else {
            self.touch(key);
        }
        let slot = coords::chunk_slot(coords::local_chunk(cx), coords::local_chunk(cz));
        let Some(region) = self.regions.get_mut(&key) else {
            return false;
        };
        let tile = build(region);
        region.set_tile(slot, tile);
        let version = self.next_version;
        self.next_version = self.next_version.wrapping_add(1).max(1);
        region.set_version(version);
        self.dirty.insert(key);
        self.write_seq = self.write_seq.wrapping_add(1);
        self.writes.push_back((self.write_seq, layer, cx, cz));
        self.write_epoch = self.write_epoch.wrapping_add(1);
        while self.writes.len() > 4096 {
            self.writes.pop_front();
        }
        true
    }

    pub fn clear_pinned(&mut self) {
        self.pinned.clear();
    }

    /// Make the regions covering `rect` (block corners `[min_x, max_x, min_z, max_z]`) available
    /// in memory, loading at most `budget` missing regions from disk this call and pinning at
    /// most `cap` regions (the ones nearest the view centre when the view is larger). Returns
    /// `(complete, loaded)`: `complete` is false while some chosen regions still wait for the
    /// budget, `loaded` counts regions actually read into memory this call.
    pub fn preload_rect(
        &mut self,
        host: &dyn ClientHost,
        layer: i32,
        rect: [i32; 4],
        budget: usize,
        cap: usize,
    ) -> (bool, usize) {
        self.preload_rect_with_budget(
            host,
            layer,
            rect,
            budget,
            cap,
            Some(Duration::from_micros(1500)),
        )
    }

    pub fn preload_rect_with_budget(
        &mut self,
        host: &dyn ClientHost,
        layer: i32,
        rect: [i32; 4],
        budget: usize,
        cap: usize,
        time_budget: Option<Duration>,
    ) -> (bool, usize) {
        let [min_rx, max_rx, min_rz, max_rz] = region_range(rect);
        if max_rx < min_rx || max_rz < min_rz {
            return (true, 0);
        }
        let cap = cap.max(1);
        let span_x = (max_rx as i64 - min_rx as i64 + 1) as u64;
        let span_z = (max_rz as i64 - min_rz as i64 + 1) as u64;
        let total = span_x.saturating_mul(span_z);
        let chosen: Vec<(i32, i32)> = if total <= cap as u64 {
            let mut keys = Vec::with_capacity(total as usize);
            for rz in min_rz..=max_rz {
                for rx in min_rx..=max_rx {
                    keys.push((rx, rz));
                }
            }
            keys
        } else {
            let center_rx = (min_rx as i64 + max_rx as i64) / 2;
            let center_rz = (min_rz as i64 + max_rz as i64) / 2;
            let side = (cap as f64).sqrt().ceil() as i64;
            let half = (side / 2) + 1;
            let lo_rx = (center_rx - half).max(min_rx as i64) as i32;
            let hi_rx = (center_rx + half).min(max_rx as i64) as i32;
            let lo_rz = (center_rz - half).max(min_rz as i64) as i32;
            let hi_rz = (center_rz + half).min(max_rz as i64) as i32;
            let mut keys = Vec::new();
            for rz in lo_rz..=hi_rz {
                for rx in lo_rx..=hi_rx {
                    keys.push((rx, rz));
                }
            }
            keys.sort_by_key(|&(rx, rz)| {
                let dx = rx as i64 - center_rx;
                let dz = rz as i64 - center_rz;
                dx * dx + dz * dz
            });
            keys.truncate(cap);
            keys
        };
        for &(rx, rz) in &chosen {
            let key = RegionKey::new(layer, rx, rz);
            if self.regions.contains_key(&key) {
                self.pinned.insert(key);
                self.touch(key);
            }
        }
        let mut attempts = 0usize;
        let mut loaded = 0usize;
        let mut incomplete = false;
        let started = Instant::now();
        for (rx, rz) in chosen {
            let key = RegionKey::new(layer, rx, rz);
            if self.regions.contains_key(&key) {
                continue;
            }
            if self.absent.contains(&key) || self.corrupt.contains(&key) {
                continue;
            }
            if attempts >= budget
                || (loaded > 0 && time_budget.is_some_and(|tb| started.elapsed() >= tb))
            {
                incomplete = true;
                continue;
            }
            attempts += 1;
            self.pinned.insert(key);
            self.load_region(host, key, false);
            if self.regions.contains_key(&key) {
                loaded += 1;
            }
        }
        (!incomplete, loaded)
    }

    /// Whether an automatic flush is due.
    pub fn autosave_due(&self, now: Instant) -> bool {
        (!self.dirty.is_empty() || !self.evicted.is_empty())
            && self
                .last_flush
                .map(|t| now.duration_since(t) >= AUTOSAVE_INTERVAL)
                .unwrap_or(true)
    }

    fn write_encoded(&mut self, host: &dyn ClientHost, key: RegionKey, bytes: &[u8]) -> bool {
        let path = paths::region_path(
            &self.source,
            &self.dim_folder,
            &self.map_id,
            key.layer,
            key.x,
            key.z,
        );
        match write_bytes(host, &path, bytes) {
            Ok(()) => true,
            Err(e) => {
                let e = e.to_string();
                let msg = crate::i18n::tr_args(
                    host,
                    "wayfinder.msg.region_save_failed",
                    "Could not save map region: {0}",
                    &[&e],
                );
                eprintln!("wayfinder: {path}: {e}");
                if self.last_error.as_deref() != Some(&msg) {
                    self.last_error = Some(msg);
                }
                false
            }
        }
    }

    fn flush_key(&mut self, host: &dyn ClientHost, key: RegionKey) -> bool {
        let Some(region) = self.regions.get_mut(&key) else {
            self.dirty.remove(&key);
            return true;
        };
        if region.is_empty() {
            self.dirty.remove(&key);
            return true;
        }
        let bytes = region.encode();
        let ok = self.write_encoded(host, key, &bytes);
        if ok {
            self.dirty.remove(&key);
        }
        ok
    }

    /// Write up to `batch` dirty regions within a soft wall-clock budget (used by autosave so
    /// periodic saves never cause noticeable tick hitches). Always writes at least one region.
    pub fn flush_budgeted(
        &mut self,
        host: &dyn ClientHost,
        batch: usize,
        budget: Duration,
    ) -> usize {
        if self.source.is_empty() || (self.dirty.is_empty() && self.evicted.is_empty()) {
            return 0;
        }
        self.last_flush = Some(Instant::now());
        let started = Instant::now();
        let batch = batch.max(1);
        let mut written = 0;
        let mut evicted_tries = self.evicted.len();
        while written < batch && evicted_tries > 0 {
            if written > 0 && started.elapsed() >= budget {
                return written;
            }
            evicted_tries -= 1;
            let Some((key, bytes)) = self.evicted.pop_front() else {
                break;
            };
            if self.write_encoded(host, key, &bytes) {
                self.absent.remove(&key);
                written += 1;
            } else {
                // Move failing entry to the tail so it never blocks other evicted regions.
                self.evicted.push_back((key, bytes));
            }
        }
        if written >= batch {
            return written;
        }
        let mut keys: Vec<RegionKey> = self.dirty.iter().copied().collect();
        keys.sort();
        for key in keys {
            if written >= batch {
                break;
            }
            if written > 0 && started.elapsed() >= budget {
                break;
            }
            if self.flush_key(host, key) {
                self.absent.remove(&key);
                written += 1;
            }
        }
        written
    }

    /// Write up to `batch` dirty regions. Returns how many were written.
    #[cfg(test)]
    #[allow(dead_code)]
    pub fn flush(&mut self, host: &dyn ClientHost, batch: usize) -> usize {
        self.flush_budgeted(host, batch, Duration::from_secs(60))
    }

    /// Flush everything (used on level unload and the autosave pass). Returns true when all dirty
    /// regions were written.
    pub fn flush_all(&mut self, host: &dyn ClientHost) -> bool {
        let mut remaining_evicted = self.evicted.len();
        while remaining_evicted > 0 {
            remaining_evicted -= 1;
            let Some((key, bytes)) = self.evicted.pop_front() else {
                break;
            };
            if self.write_encoded(host, key, &bytes) {
                self.absent.remove(&key);
            } else {
                self.evicted.push_back((key, bytes));
            }
        }
        let mut keys: Vec<RegionKey> = self.dirty.iter().copied().collect();
        keys.sort();
        for key in keys {
            if self.flush_key(host, key) {
                self.absent.remove(&key);
            }
        }
        self.dirty.is_empty() && self.evicted.is_empty()
    }

    /// Forget the open map (after flushing) without dropping the cache size setting.
    pub fn reset(&mut self) {
        self.source.clear();
        self.dim_folder.clear();
        self.map_id.clear();
        self.regions.clear();
        self.dirty.clear();
        self.lru.clear();
        self.absent.clear();
        self.pinned.clear();
        self.evicted.clear();
        self.corrupt.clear();
        self.evict_epoch = self.evict_epoch.wrapping_add(1);
        self.writes.clear();
        self.write_seq = self.write_seq.wrapping_add(1);
        self.write_epoch = self.write_epoch.wrapping_add(1);
    }
}

/// Region coordinate range covering block rectangle `[min_x, max_x, min_z, max_z]`.
fn region_range(rect: [i32; 4]) -> [i32; 4] {
    let min_rx = coords::region_of_chunk(coords::chunk_of(rect[0]));
    let max_rx = coords::region_of_chunk(coords::chunk_of(rect[1]));
    let min_rz = coords::region_of_chunk(coords::chunk_of(rect[2]));
    let max_rz = coords::region_of_chunk(coords::chunk_of(rect[3]));
    [min_rx, max_rx, min_rz, max_rz]
}

impl Default for MapStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_writes_since_returns_only_newer_entries() {
        let mut store = MapStore::new();
        store.write_seq = 1;
        store.writes.push_back((1, i32::MAX, 0, 0));
        store.write_seq = 2;
        store.writes.push_back((2, i32::MAX, 1, 2));
        store.write_seq = 3;
        store.writes.push_back((3, i32::MAX, 3, 4));
        let newer: Vec<_> = store.recent_writes_since(1).collect();
        assert_eq!(newer, vec![(i32::MAX, 1, 2), (i32::MAX, 3, 4)]);
        assert_eq!(store.recent_writes_since(3).count(), 0);
    }

    #[test]
    fn take_evicted_and_inverted_region_range() {
        let mut store = MapStore::new();
        let key = RegionKey::new(i32::MAX, 2, -1);
        store.evicted.push_back((key, vec![1, 2, 3]));
        store.absent.insert(key);
        assert_eq!(store.take_evicted(key), Some(vec![1, 2, 3]));
        assert!(store.take_evicted(key).is_none());

        // Inverted rect produces max_rx < min_rx so preload_rect_with_budget exits early.
        let r = region_range([512, 0, 0, 512]);
        assert!(r[1] < r[0]);
    }
}
