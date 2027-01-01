//! `FakeChunkManager`, `FakeChunkStorage`, `ChunkSerializer` and what the mixins call, on
//! Horizon's `Game`.
//!
//! A real column that leaves while it is still within the render distance stays resident and is
//! marked fake, which draws the same as Bobby's copy of its sections and light.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use crate::game::Game;
use horizon_client::chunk::{Chunk, ColumnLayout, LevelShape, Light};
use horizon_core::nbt::{Limits, NamedTag, Tag};
use horizon_world::compression::Compression;
use horizon_world::region::{ChunkRecord, RegionFile};
use mod_bobby::config;
use mod_bobby::manager::Manager;
use mod_bobby::storage::{self, LastAccess};
use mod_bobby::tracker::ChunkPos;
use mod_bobby::worlds::{self, Meta, MetaWorld, Region, Sources, Worlds};

type Registry = &'static horizon_world::registry::BlockRegistry;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What decoding and encoding a level's chunks needs.
struct Codec {
    registry: Registry,
    biomes: Arc<horizon_client::biome::Biomes>,
    shape: LevelShape,
    dimension: String,
}

/// One level's caches: its own folder, then the `bobby-fallback` world's.
struct Store {
    codec: Codec,
    directory: PathBuf,
    fallback: Option<PathBuf>,
    /// By block state: `BlockState.canOcclude`.
    opaque: Vec<bool>,
    /// The loads still wanted, by ticket; one missing or renumbered is cancelled.
    wanted: Mutex<HashMap<ChunkPos, u64>>,
    done: Mutex<Sender<(ChunkPos, u64, Option<Chunk>)>>,
    prints: Mutex<Sender<Print>>,
}

/// The region files and `last_access` files in use, as `FakeChunkStorage.active`.
#[derive(Default)]
struct Files {
    regions: HashMap<PathBuf, RegionFile>,
    access: HashMap<PathBuf, LastAccess>,
    /// A region was used since `last_access` was last written.
    touched: bool,
}

impl Files {
    /// The region file of `pos`. A level's own are opened for writing, the fallback world's for
    /// reading only; `create` makes a missing one.
    fn region(&mut self, directory: &Path, pos: ChunkPos, own: bool, create: bool) -> Option<&mut RegionFile> {
        let path = directory.join(format!("r.{}.{}.mca", pos.0 >> 5, pos.1 >> 5));
        if !self.regions.contains_key(&path) {
            if !create && !path.exists() {
                return None;
            }
            if create {
                let _ = std::fs::create_dir_all(directory);
            }
            let opened = if own { RegionFile::open_writable(&path, create) } else { RegionFile::open(&path) };
            match opened {
                Ok(file) => {
                    self.regions.insert(path.clone(), file);
                }
                Err(e) => {
                    log::error!("[bobby] Failed to open {}: {e}", path.display());
                    return None;
                }
            }
        }
        self.regions.get_mut(&path)
    }

    fn touch(&mut self, directory: &Path, pos: ChunkPos) {
        if !self.access.contains_key(directory) {
            let _ = std::fs::create_dir_all(directory);
            match LastAccess::open(directory) {
                Ok(access) => {
                    self.access.insert(directory.to_owned(), access);
                }
                Err(e) => {
                    log::error!("[bobby] Failed to read last_access file: {e}");
                    return;
                }
            }
        }
        if let Some(access) = self.access.get_mut(directory) {
            self.touched = true;
            access.touch((pos.0 >> 5, pos.1 >> 5));
        }
    }

    fn flush(&mut self) {
        for (path, region) in &mut self.regions {
            if region.has_staged_changes()
                && let Err(e) = region.flush()
            {
                log::error!("[bobby] Failed to write {}: {e}", path.display());
            }
        }
    }

    fn save_access(&self) {
        for access in self.access.values() {
            if let Err(e) = access.save() {
                log::error!("[bobby] Failed to save last access file: {e}");
            }
        }
    }

    /// `FakeChunkStorage.close`
    fn close(&mut self, directory: &Path) {
        self.flush();
        // its own folder and, with Dynamic World Management, its worlds'
        self.regions.retain(|path, _| !path.starts_with(directory));
        let inside: Vec<PathBuf> = self.access.keys().filter(|d| d.starts_with(directory)).cloned().collect();
        for directory in inside {
            if let Some(mut access) = self.access.remove(&directory)
                && let Err(e) = access.close()
            {
                log::error!("[bobby] Failed to close storage: {e}");
            }
        }
    }
}

fn files() -> MutexGuard<'static, Files> {
    static FILES: OnceLock<Mutex<Files>> = OnceLock::new();
    lock(FILES.get_or_init(Default::default))
}

enum Save {
    Chunk(Arc<Store>, Box<Chunk>, PathBuf),
    Close(Arc<Store>),
    /// Metadata, merge copies and deletions of Dynamic World Management.
    World(worlds::Write),
}

/// The one save thread: chunks in the order they left, then the close of their level.
fn saver() -> Sender<Save> {
    static SAVER: OnceLock<Mutex<Sender<Save>>> = OnceLock::new();
    lock(SAVER.get_or_init(|| {
        let (send, receive) = mpsc::channel::<Save>();
        std::thread::Builder::new()
            .name("bobby-saving".into())
            .spawn(move || {
                loop {
                    match receive.recv_timeout(Duration::from_millis(500)) {
                        Ok(Save::Chunk(store, chunk, directory)) => write_chunk(&store, &chunk, &directory),
                        Ok(Save::World(write)) => write_world(write),
                        Ok(Save::Close(store)) => files().close(&store.directory),
                        // Idle: written now, as the game can quit without closing the level.
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            let mut files = files();
                            files.flush();
                            if std::mem::take(&mut files.touched) {
                                files.save_access();
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .expect("bobby save thread");
        Mutex::new(send)
    }))
    .clone()
}

fn write_chunk(store: &Store, chunk: &Chunk, directory: &Path) {
    let codec = &store.codec;
    let mut root = horizon_client::save::encode_with(chunk, codec.registry, &codec.biomes, None, codec.shape);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    if let Tag::Compound(entries) = &mut root.tag {
        entries.insert("age".into(), Tag::Long(now.as_millis() as i64));
    }
    let record = match ChunkRecord::from_nbt(&root, Compression::Zlib, now.as_secs() as u32, Limits::saved()) {
        Ok(record) => record,
        Err(e) => return log::error!("[bobby] Failed to encode chunk {} {}: {e}", chunk.x, chunk.z),
    };
    let pos = (chunk.x, chunk.z);
    write_record(directory, pos, &record);
}

fn write_record(directory: &Path, pos: ChunkPos, record: &ChunkRecord) {
    let mut files = files();
    files.touch(directory, pos);
    if let Some(region) = files.region(directory, pos, true, true)
        && let Err(e) = region.write(horizon_core::position::ChunkPos::new(pos.0, pos.1), record)
    {
        log::error!("[bobby] Failed to save chunk {} {}: {e}", pos.0, pos.1);
    }
}

/// `FakeChunkStorage.loadTag`: the stored chunk, if it is of this version.
fn read_tag(directory: &Path, pos: ChunkPos, own: bool) -> Option<NamedTag> {
    let at = horizon_core::position::ChunkPos::new(pos.0, pos.1);
    let record = {
        let mut files = files();
        let record = match files.region(directory, pos, own, false) {
            Some(region) => region.read(at).unwrap_or_else(|e| {
                log::warn!("[bobby] Error reading chunk {}/{}: {e}", pos.0, pos.1);
                None
            }),
            None => None,
        };
        if record.is_some() && own {
            files.touch(directory, pos);
        }
        record
    }?;
    let root: NamedTag = match record.nbt(Limits::saved()) {
        Ok(root) => root,
        Err(e) => {
            log::warn!("[bobby] Error reading chunk {}/{}: {e}", pos.0, pos.1);
            return None;
        }
    };
    if !matches!(root.tag.get("DataVersion"), Some(Tag::Int(v)) if *v == horizon_world::DATA_VERSION) {
        mod_bobby::outdated(own);
        return None;
    }
    Some(root)
}

/// The saved `age`, 0 without one.
fn age_of(root: &NamedTag) -> i64 {
    match root.tag.get("age") {
        Some(Tag::Long(age)) => *age,
        _ => 0,
    }
}

fn decode(store: &Store, pos: ChunkPos, root: &NamedTag) -> Option<Chunk> {
    let codec = &store.codec;
    let layout = ColumnLayout::of_level(codec.shape.min_y, codec.shape.height);
    let mut chunk = horizon_client::save::decode_lit(root, codec.registry, &codec.biomes, layout, codec.shape.sky_light)?;
    if (chunk.x, chunk.z) != pos {
        log::error!("[bobby] Chunk file at {pos:?} is in the wrong location");
        (chunk.x, chunk.z) = pos;
    }
    Some(chunk)
}

/// `loadTag` over the storages (`Worlds.loadTag` or the level's own, then the fallback world's),
/// then `deserialize`.
fn read_chunk(store: &Store, pos: ChunkPos, sources: &Sources) -> Option<Chunk> {
    let mut found: Option<NamedTag> = None;
    let mut age = -1;
    for directory in &sources.unknown {
        if let Some(root) = read_tag(directory, pos, true)
            && age_of(&root) > age
        {
            age = age_of(&root);
            found = Some(root);
        }
    }
    if let Some((directory, best)) = &sources.best
        && *best > age
    {
        found = read_tag(directory, pos, true);
    }
    let root = found.or_else(|| read_tag(store.fallback.as_ref()?, pos, false))?;
    decode(store, pos, &root)
}

type Load = (Arc<Store>, ChunkPos, u64, Sources);

/// `loadExecutor`
fn loaders() -> Sender<Load> {
    static LOADERS: OnceLock<Mutex<Sender<Load>>> = OnceLock::new();
    lock(LOADERS.get_or_init(|| {
        let (send, receive) = mpsc::channel::<Load>();
        let receive = Arc::new(Mutex::new(receive));
        for i in 0..8 {
            let receive: Arc<Mutex<Receiver<Load>>> = receive.clone();
            std::thread::Builder::new()
                .name(format!("bobby-loading-{i}"))
                .spawn(move || {
                    loop {
                        let job = lock(&receive).recv();
                        let Ok((store, pos, ticket, sources)) = job else { break };
                        if lock(&store.wanted).get(&pos) != Some(&ticket) {
                            continue;
                        }
                        let chunk = read_chunk(&store, pos, &sources);
                        let _ = lock(&store.done).send((pos, ticket, chunk));
                    }
                })
                .expect("bobby loading thread");
        }
        Mutex::new(send)
    }))
    .clone()
}

fn epoch_millis() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

fn read_nbt(path: &Path) -> std::io::Result<Tag> {
    let bytes = Compression::Gzip.decode(&std::fs::read(path)?, 1 << 28)?;
    let (root, _) = horizon_core::nbt::read_named(&bytes, Limits::saved())
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(root.tag)
}

/// Through a temporary file, as the metadata must not be left half written.
fn write_nbt(path: &Path, tag: Tag) -> std::io::Result<()> {
    let root = NamedTag { name: "".into(), tag };
    let bytes = horizon_core::nbt::write_named(&root, Limits::saved()).map_err(|e| std::io::Error::other(e.to_string()))?;
    let Some(folder) = path.parent() else { return Ok(()) };
    std::fs::create_dir_all(folder)?;
    let temporary = path.with_extension("meta.tmp");
    std::fs::write(&temporary, Compression::Gzip.encode(&bytes)?)?;
    std::fs::rename(&temporary, path)
}

fn longs(tag: &Tag, key: &str) -> Vec<i64> {
    match tag.get(key) {
        Some(Tag::LongArray(v)) => v.clone(),
        _ => Vec::new(),
    }
}

fn int(tag: &Tag, key: &str) -> Option<i32> {
    match tag.get(key) {
        Some(Tag::Int(v)) => Some(*v),
        _ => None,
    }
}

fn list<'t>(tag: &'t Tag, key: &str) -> &'t [Tag] {
    match tag.get(key) {
        Some(Tag::List(v)) => v,
        _ => &[],
    }
}

/// `Worlds.Region.read`
fn read_region(path: &Path, _region: (i32, i32)) -> Option<Region> {
    if !path.exists() {
        return None;
    }
    let root = match read_nbt(path) {
        Ok(root) => root,
        Err(e) => {
            log::error!("[bobby] Failed to load {}: {e}", path.display());
            return Some(Region::default());
        }
    };
    let coords = longs(&root, "chunk_coords");
    Some(Region {
        chunks: coords.iter().copied().zip(longs(&root, "chunk_ages")).collect(),
        fingerprints: coords.iter().copied().zip(longs(&root, "chunk_fingerprints")).collect(),
        dirty: false,
    })
}

fn region_tag(region: &Region) -> Tag {
    let coords: Vec<i64> = region.chunks.keys().copied().collect();
    let ages = region.chunks.values().copied().collect();
    let prints = coords.iter().map(|c| region.fingerprints.get(c).copied().unwrap_or(0)).collect();
    Tag::compound([
        ("chunk_coords", Tag::LongArray(coords)),
        ("chunk_ages", Tag::LongArray(ages)),
        ("chunk_fingerprints", Tag::LongArray(prints)),
    ])
}

fn read_meta(path: &Path) -> Option<Meta> {
    if !path.exists() {
        return None;
    }
    let root = match read_nbt(path) {
        Ok(root) => root,
        Err(e) => {
            log::error!("[bobby] Failed to read {}: {e}", path.display());
            return None;
        }
    };
    let stored = list(&root, "worlds").iter().filter_map(|w| {
        let matches = list(w, "matches").iter().filter_map(|m| {
            let found = worlds::Match {
                matching: longs(m, "matching").into_iter().collect(),
                mismatching: longs(m, "mismatching").into_iter().collect(),
            };
            Some((int(m, "world")?, found))
        });
        Some(MetaWorld {
            id: int(w, "id")?,
            version: int(w, "version")?,
            regions: longs(w, "regions"),
            merging_into: int(w, "merging_into"),
            matches: matches.collect(),
            non_matching: match w.get("non_matching") {
                Some(Tag::IntArray(v)) => v.clone(),
                _ => Vec::new(),
            },
        })
    });
    Some(Meta { worlds: stored.collect(), next_world: int(&root, "next_world").unwrap_or(0) })
}

fn meta_tag(meta: &Meta) -> Tag {
    let stored = meta.worlds.iter().map(|w| {
        let matches = w.matches.iter().map(|(other, m)| {
            Tag::compound([
                ("world", Tag::Int(*other)),
                ("matching", Tag::LongArray(m.matching.iter().copied().collect())),
                ("mismatching", Tag::LongArray(m.mismatching.iter().copied().collect())),
            ])
        });
        let mut entries = vec![
            ("id", Tag::Int(w.id)),
            ("version", Tag::Int(w.version)),
            ("regions", Tag::LongArray(w.regions.clone())),
            ("matches", Tag::List(matches.collect())),
            ("non_matching", Tag::IntArray(w.non_matching.clone())),
        ];
        if let Some(into) = w.merging_into {
            entries.push(("merging_into", Tag::Int(into)));
        }
        Tag::compound(entries)
    });
    Tag::compound([("worlds", Tag::List(stored.collect())), ("next_world", Tag::Int(meta.next_world))])
}

fn write_world(write: worlds::Write) {
    match write {
        worlds::Write::Meta(path, meta) => {
            if let Err(e) = write_nbt(&path, meta_tag(&meta)) {
                log::error!("[bobby] Failed to save worlds metadata to {}: {e}", path.display());
            }
        }
        worlds::Write::Region(path, region) => {
            if let Err(e) = write_nbt(&path, region_tag(&region)) {
                log::error!("[bobby] Failed to save {}: {e}", path.display());
            }
        }
        // `CopyJob`
        worlds::Write::Copy(job) => {
            let mut done = Vec::with_capacity(job.chunks.len());
            for (key, source_age, target_age) in job.chunks {
                let pos = worlds::unpack(key);
                let Some(root) = read_tag(&job.from, pos, true) else {
                    done.push((key, 0));
                    continue;
                };
                let age = if source_age == 1 { age_of(&root) } else { source_age };
                done.push((key, age));
                if source_age == 1 && age < target_age {
                    continue;
                }
                let now = (epoch_millis() / 1000) as u32;
                match ChunkRecord::from_nbt(&root, Compression::Zlib, now, Limits::saved()) {
                    Ok(record) => write_record(&job.to, pos, &record),
                    Err(e) => log::error!("[bobby] Failed to copy chunk {} {}: {e}", pos.0, pos.1),
                }
            }
            files().flush();
            *lock(&job.done) = Some(done);
        }
        worlds::Write::Delete(directory, done) => {
            files().close(&directory);
            if let Ok(entries) = std::fs::read_dir(&directory) {
                for entry in entries.flatten() {
                    if entry.path().is_file()
                        && entry.file_name() != "worlds.meta"
                        && let Err(e) = std::fs::remove_file(entry.path())
                    {
                        log::error!("[bobby] Failed to delete {}: {e}", entry.path().display());
                    }
                }
            }
            // only an empty folder goes
            let _ = std::fs::remove_dir(&directory);
            *lock(&done) = true;
        }
    }
}

type SharedWorlds = Arc<Mutex<Worlds>>;

/// `Worlds.active`
static WORLDS: Mutex<Vec<(PathBuf, SharedWorlds)>> = Mutex::new(Vec::new());

/// Queues what `worlds` wants written and logs what it did.
fn drain(worlds: &mut Worlds) {
    for write in worlds.take_writes() {
        let _ = saver().send(Save::World(write));
    }
    for line in std::mem::take(&mut worlds.logs) {
        log::info!("[bobby] {line}");
    }
}

/// `Worlds.getFor`
fn worlds_for(directory: &Path) -> SharedWorlds {
    let mut active = lock(&WORLDS);
    if let Some((_, worlds)) = active.iter().find(|(d, _)| d == directory) {
        return worlds.clone();
    }
    let meta = read_meta(&directory.join("worlds.meta"));
    let worlds = Worlds::new(directory.to_owned(), meta, horizon_world::DATA_VERSION, read_region, epoch_millis());
    let worlds = Arc::new(Mutex::new(worlds));
    active.push((directory.to_owned(), worlds.clone()));
    worlds
}

/// `Worlds.closeAll`, on disconnect.
fn close_worlds() {
    for (_, worlds) in std::mem::take(&mut *lock(&WORLDS)) {
        let mut worlds = lock(&worlds);
        worlds.close();
        drain(&mut worlds);
    }
}

enum PrintJob {
    /// A real column, by its latest job number.
    Real(Arc<Store>, ChunkPos, u64, Arc<Chunk>),
    /// A stored chunk without a fingerprint.
    Legacy(Arc<Store>, worlds::Legacy),
}

enum Print {
    Real(ChunkPos, u64, i64),
    Legacy(i32, ChunkPos, i64),
}

/// `ChunkSerializer.fingerprint`
fn fingerprint(chunk: &Chunk, opaque: &[bool]) -> i64 {
    worlds::fingerprint(chunk.sections.len(), |section, i| {
        opaque.get(chunk.sections[section].get(i) as usize).copied().unwrap_or(false)
    })
}

fn printer() -> Sender<PrintJob> {
    static PRINTER: OnceLock<Mutex<Sender<PrintJob>>> = OnceLock::new();
    lock(PRINTER.get_or_init(|| {
        let (send, receive) = mpsc::channel::<PrintJob>();
        std::thread::Builder::new()
            .name("bobby-fingerprint".into())
            .spawn(move || {
                while let Ok(job) = receive.recv() {
                    match job {
                        PrintJob::Real(store, pos, number, chunk) => {
                            let print = fingerprint(&chunk, &store.opaque);
                            let _ = lock(&store.prints).send(Print::Real(pos, number, print));
                        }
                        PrintJob::Legacy(store, job) => {
                            let print = read_tag(&job.directory, job.chunk, true)
                                .and_then(|root| decode(&store, job.chunk, &root))
                                .map_or(0, |chunk| fingerprint(&chunk, &store.opaque));
                            let _ = lock(&store.prints).send(Print::Legacy(job.world, job.chunk, print));
                        }
                    }
                }
            })
            .expect("bobby fingerprint thread");
        Mutex::new(send)
    }))
    .clone()
}

/// What makes one `ClientLevel`.
#[derive(Clone, PartialEq, Debug)]
struct LevelKey {
    server: String,
    level: String,
    seed: i64,
}

/// The `FakeChunkManager` of the level being played.
struct Active {
    store: Arc<Store>,
    loaded: Receiver<(ChunkPos, u64, Option<Chunk>)>,
    manager: Manager,
    fake: HashSet<ChunkPos>,
    /// Loaded chunks waiting for their turn on the frame.
    ready: std::collections::VecDeque<(ChunkPos, u64, Option<Chunk>)>,
    ticket: u64,
    taint: bool,
    /// Dynamic World Management, when it was on as the level began.
    worlds: Option<SharedWorlds>,
    prints: Receiver<Print>,
    /// Real columns not fingerprinted yet, and the latest job of each.
    arrived: Vec<ChunkPos>,
    printing: HashMap<ChunkPos, u64>,
    /// Legacy jobs handed to the fingerprint thread.
    computing: HashSet<(i32, ChunkPos)>,
    /// Worlds an upgrade finished.
    upgraded: Option<Receiver<i32>>,
}

/// `None` in a level: Bobby was off when it began.
struct Level {
    key: LevelKey,
    active: Option<Active>,
}

static LEVEL: Mutex<Option<Level>> = Mutex::new(None);
/// Set while Bobby itself unloads fake chunks.
static UNLOADING: AtomicBool = AtomicBool::new(false);
static LAST_FRAME: Mutex<Option<Instant>> = Mutex::new(None);

/// `Bobby.isEnabled`
fn enabled(game: &Game<'_>) -> bool {
    let c = config::get();
    c.enabled && (game.integrated.is_none() || c.view_distance_overwrite != 0)
}

fn level_key(game: &Game<'_>) -> Option<LevelKey> {
    let remote = game.remote.as_ref()?;
    if game.title.is_some() || game.replay.playing() {
        return None;
    }
    // `getCurrentWorldOrServerName`
    let server = match game.integrated.as_ref() {
        Some(integrated) => integrated.world_name.clone(),
        None => remote.session.address.trim().replace(':', "_"),
    };
    Some(LevelKey { server, level: remote.level.clone(), seed: remote.hashed_seed })
}

fn close(level: Option<Level>) {
    if let Some(active) = level.and_then(|l| l.active) {
        lock(&active.store.wanted).clear();
        let _ = saver().send(Save::Close(active.store));
        mod_bobby::set_in_level(false);
    }
    for (_, worlds) in lock(&WORLDS).iter() {
        let mut worlds = lock(worlds);
        worlds.close();
        drain(&mut worlds);
    }
}

fn open(game: &Game<'_>, key: LevelKey) -> Level {
    if !enabled(game) {
        return Level { key, active: None };
    }
    let Some(remote) = game.remote.as_ref() else { return Level { key, active: None } };
    let game_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let directory = storage::level_directory(&game_dir, &key.server, key.seed, &key.level);
    let (namespace, path) = key.level.split_once(':').unwrap_or(("minecraft", &key.level));
    let fallback = Some(game_dir.join("saves/bobby-fallback/dimensions").join(namespace).join(path).join("region"))
        .filter(|d| d.is_dir());
    let dimension = &remote.dimension;
    let (done, loaded) = mpsc::channel();
    let (printed, prints) = mpsc::channel();
    let worlds = config::get().dynamic_multi_world.then(|| {
        let worlds = worlds_for(&directory);
        let mut held = lock(&worlds);
        held.start_new_world();
        drain(&mut held);
        drop(held);
        worlds
    });
    let store = Arc::new(Store {
        codec: Codec {
            registry: game.pack.assets.registry,
            biomes: game.res.biomes().clone(),
            shape: LevelShape {
                sky_light: dimension.has_skylight,
                has_ceiling: dimension.has_ceiling,
                min_y: dimension.min_y,
                height: dimension.height,
                logical_height: dimension.logical_height,
            },
            dimension: key.level.clone(),
        },
        directory,
        fallback,
        opaque: game.res.facts().states.iter().map(|s| s.can_occlude).collect(),
        wanted: Mutex::default(),
        done: Mutex::new(done),
        prints: Mutex::new(printed),
    });
    mod_bobby::set_in_level(true);
    mod_bobby::set_worlds(worlds.is_some());
    if worlds.as_ref().is_some_and(|w| lock(w).has_outdated()) {
        mod_bobby::outdated(true);
    }
    let active = Active {
        store,
        loaded,
        manager: Manager::default(),
        fake: HashSet::new(),
        ready: Default::default(),
        ticket: 0,
        taint: config::get().taint_fake_chunks,
        worlds,
        prints,
        arrived: Vec::new(),
        printing: HashMap::new(),
        computing: HashSet::new(),
        upgraded: None,
    };
    Level { key, active: Some(active) }
}

/// The level's manager, made when the level changes.
fn sync<'l>(game: &Game<'_>, level: &'l mut Option<Level>) -> Option<&'l mut Active> {
    if game.remote.is_none() && !lock(&WORLDS).is_empty() {
        close(level.take());
        close_worlds();
    }
    let key = level_key(game);
    if level.as_ref().map(|l| &l.key) != key.as_ref() {
        close(level.take());
        *level = key.map(|key| open(game, key));
    }
    level.as_mut()?.active.as_mut()
}

/// `FakeChunk.setTainted`, on the column's own light.
fn taint(game: &mut Game<'_>, pos: ChunkPos) {
    let gamma = f64::from(game.settings.gamma);
    let sky_delta = -3 + (-7.0 * gamma) as i32;
    let Some(chunk) = game.world.chunks.get_mut(&pos) else { return };
    let chunk = Arc::make_mut(chunk);
    let count = chunk.sections.len();
    for section in &mut chunk.sections {
        let mut light = [0u8; 4096];
        for (i, cell) in light.iter_mut().enumerate() {
            let packed = section.light.get(i);
            let sky = (i32::from(packed >> 4) + sky_delta).clamp(0, 15) as u8;
            let block = (packed & 15).saturating_add(5).min(15);
            *cell = sky << 4 | block;
        }
        Arc::make_mut(section).light = Light::from_slice(&light);
    }
    let all: Vec<usize> = (0..count).collect();
    horizon_client::streaming::Streaming::light_updated(&mut game.world, pos.0, pos.1, &all);
}

/// What a column loses on becoming a `FakeChunk`.
fn make_fake(game: &mut Game<'_>, pos: ChunkPos) {
    let c = config::get();
    if c.no_block_entities {
        game.world.block_entities.unload_chunks(&[pos]);
    }
    if c.taint_fake_chunks {
        taint(game, pos);
    }
}

/// `FakeChunkManager.fingerprint`
fn print(game: &Game<'_>, active: &mut Active, pos: ChunkPos) {
    if active.worlds.is_none() {
        return;
    }
    let Some(chunk) = game.world.chunks.get(&pos) else { return };
    active.ticket += 1;
    active.printing.insert(pos, active.ticket);
    let _ = printer().send(PrintJob::Real(active.store.clone(), pos, active.ticket, chunk.clone()));
}

/// `FakeChunkManager.save`: a copy of the column for the save thread.
fn save(game: &Game<'_>, active: &mut Active, pos: ChunkPos) {
    print(game, active, pos);
    let Some(chunk) = game.world.chunks.get(&pos) else { return };
    let directory =
        active.worlds.as_ref().map_or_else(|| active.store.directory.clone(), |w| lock(w).current_directory());
    let copies = horizon_client::save::chunks_with_revised_block_entities(
        std::iter::once(chunk),
        &game.world.block_entities,
        &game.world.block_names,
    );
    for copy in copies {
        let _ = saver().send(Save::Chunk(active.store.clone(), Box::new(copy), directory.clone()));
    }
}

/// HEAD of `forget_remote_columns`: `ClientChunkCacheMixin`'s drop, updateViewCenter and
/// updateViewRadius. What stays as a fake chunk is taken out of `gone`.
pub(crate) fn forgetting(game: &mut Game<'_>, gone: &mut horizon_client::fast_hash::FxHashSet<ChunkPos>, keep_terrain: bool) {
    if UNLOADING.load(Ordering::Relaxed) {
        return;
    }
    let mut level = lock(&LEVEL);
    if !keep_terrain {
        // the client level goes
        close(level.take());
        return;
    }
    let Some(active) = sync(game, &mut level) else { return };
    let leaving: Vec<ChunkPos> = gone.iter().copied().collect();
    for pos in leaving {
        if active.fake.contains(&pos) {
            gone.remove(&pos);
            continue;
        }
        if !game.world.chunks.contains_key(&pos) {
            continue;
        }
        save(game, active, pos);
        if active.manager.should_be_loaded(pos) {
            gone.remove(&pos);
            active.fake.insert(pos);
            make_fake(game, pos);
        }
    }
}

/// HEAD of `remote_chunk`: the real chunk takes the fake one's place (`replaceWithPacketData`).
pub(crate) fn arriving(game: &mut Game<'_>, pos: ChunkPos) {
    if !game.remote_chunk_in_range(pos.0, pos.1) {
        return;
    }
    let mut level = lock(&LEVEL);
    let Some(active) = sync(game, &mut level) else { return };
    active.fake.remove(&pos);
    lock(&active.store.wanted).remove(&pos);
    if active.worlds.is_some() {
        active.arrived.push(pos);
    }
}

fn request(active: &mut Active, load: Vec<ChunkPos>) {
    for pos in load {
        active.ticket += 1;
        lock(&active.store.wanted).insert(pos, active.ticket);
        let sources = match &active.worlds {
            Some(worlds) => lock(worlds).sources(pos),
            None => Sources { best: None, unknown: vec![active.store.directory.clone()] },
        };
        let _ = loaders().send((active.store.clone(), pos, active.ticket, sources));
    }
}

fn update_tracker(game: &Game<'_>, active: &mut Active, view_distance: i32, now: u64) {
    let Some(player) = game.player.as_ref() else { return };
    let center = ((player.position.x.floor() as i32) >> 4, (player.position.z.floor() as i32) >> 4);
    let changes = active.manager.update(center, view_distance, now, |p| game.world.chunks.contains_key(&p));
    {
        let mut wanted = lock(&active.store.wanted);
        for pos in &changes.cancel {
            wanted.remove(pos);
        }
    }
    request(active, changes.load);
}

fn unload(game: &mut Game<'_>, active: &mut Active, gone: Vec<ChunkPos>) {
    let mut set: horizon_client::fast_hash::FxHashSet<ChunkPos> =
        gone.into_iter().filter(|p| active.fake.remove(p)).collect();
    if set.is_empty() {
        return;
    }
    UNLOADING.store(true, Ordering::Relaxed);
    game.forget_remote_columns(&mut set, true);
    UNLOADING.store(false, Ordering::Relaxed);
}

/// `FakeChunkManager.update`, once a frame.
pub(crate) fn frame(game: &mut Game<'_>) {
    let now_instant = Instant::now();
    let frame_time = lock(&LAST_FRAME).replace(now_instant).map_or(Duration::ZERO, |last| now_instant - last);
    let budget = (frame_time / 4).min(Duration::from_millis(50));

    let mut level = lock(&LEVEL);
    let Some(active) = sync(game, &mut level) else { return };
    let now = mod_bobby::millis();
    update_tracker(game, active, game.settings.render_distance, now);

    let delay = config::get().unload_delay_secs;
    let mut gone = Vec::new();
    while let Some(pos) = active.manager.next_unload(now, delay) {
        gone.push(pos);
        if gone.len() % 12 == 0 && now_instant.elapsed() >= budget {
            break;
        }
    }
    unload(game, active, gone);

    // `TaintChunksConfigHandler`: the light is rebuilt from the cache, which holds it untainted.
    if active.taint != config::get().taint_fake_chunks {
        active.taint = !active.taint;
        if active.taint {
            for pos in active.fake.clone() {
                taint(game, pos);
            }
        } else {
            let all: Vec<ChunkPos> = active.fake.iter().copied().collect();
            unload(game, active, all);
            reload(game, active, now);
        }
    }

    if mod_bobby::take_upgrade() {
        let stores = match &active.worlds {
            Some(worlds) => lock(worlds).outdated_directories(),
            None => vec![(-1, active.store.directory.clone())],
        };
        active.upgraded = Some(upgrade_later(&active.store, stores));
    }
    if let (Some(worlds), Some(upgraded)) = (&active.worlds, &active.upgraded) {
        let mut worlds = lock(worlds);
        for id in upgraded.try_iter() {
            worlds.mark_up_to_date(id);
        }
        drain(&mut worlds);
    }
    // `/bobby upgrade` finished
    if mod_bobby::take_reload() {
        if let Some(worlds) = &active.worlds {
            let real: Vec<ChunkPos> =
                game.world.chunks.keys().copied().filter(|p| !active.fake.contains(p)).collect();
            let mut worlds = lock(worlds);
            worlds.recheck(real);
            drain(&mut worlds);
        }
        reload(game, active, now);
    }
    update_worlds(game, active, now);

    loop {
        match active.loaded.try_recv() {
            Ok(result) => active.ready.push_back(result),
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
        }
    }
    while let Some((pos, ticket, chunk)) = active.ready.pop_front() {
        {
            let mut wanted = lock(&active.store.wanted);
            if wanted.get(&pos) != Some(&ticket) {
                continue;
            }
            wanted.remove(&pos);
        }
        let Some(mut chunk) = chunk else { continue };
        if game.world.chunks.contains_key(&pos) || !active.manager.should_be_loaded(pos) {
            continue;
        }
        let block_entities = std::mem::take(&mut chunk.block_entities);
        game.streaming.insert_remote(&mut game.world, chunk);
        active.fake.insert(pos);
        if !config::get().no_block_entities {
            for (at, block_entity) in block_entities {
                game.world.block_entities.insert(at, block_entity);
            }
        }
        if config::get().taint_fake_chunks {
            taint(game, pos);
        }
        if now_instant.elapsed() >= budget {
            break;
        }
    }
    mod_bobby::set_counts(
        active.fake.len(),
        lock(&active.store.wanted).len(),
        active.manager.waiting_to_unload(),
        active.printing.len(),
    );
}

/// The Dynamic World Management part of `FakeChunkManager.update`, and its commands.
fn update_worlds(game: &Game<'_>, active: &mut Active, now: u64) {
    let Some(shared) = active.worlds.clone() else { return };
    // real columns that just arrived
    for pos in std::mem::take(&mut active.arrived) {
        if !active.fake.contains(&pos) {
            print(game, active, pos);
        }
    }
    let mut worlds = lock(&shared);
    let merged = {
        let prints: Vec<Print> = active.prints.try_iter().collect();
        for print in prints {
            match print {
                Print::Real(pos, number, print) => {
                    if active.printing.get(&pos) == Some(&number) {
                        active.printing.remove(&pos);
                        worlds.observe(pos, print);
                    }
                }
                Print::Legacy(world, pos, print) => {
                    active.computing.remove(&(world, pos));
                    worlds.legacy_done(world, pos, print);
                }
            }
        }
        for command in mod_bobby::take_commands() {
            mod_bobby::print(match command {
                mod_bobby::WorldsCommand::Info(full) => worlds.info(full),
                mod_bobby::WorldsCommand::Merge(source, target) => worlds.user_merge(source, target),
                mod_bobby::WorldsCommand::Create => worlds.user_fork(),
            });
        }
        if let Some(lines) = worlds.take_info() {
            mod_bobby::print(lines);
        }
        if active.computing.len() < 10 {
            for job in worlds.legacy_jobs(10) {
                if active.computing.insert((job.world, job.chunk)) {
                    let _ = printer().send(PrintJob::Legacy(active.store.clone(), job));
                }
            }
        }
        worlds.update(epoch_millis())
    };
    drain(&mut worlds);
    drop(worlds);
    if merged {
        reload(game, active, now);
    }
}

/// `loadMissingChunksFromCache`
fn reload(game: &Game<'_>, active: &mut Active, now: u64) {
    update_tracker(game, active, 0, now);
    update_tracker(game, active, game.settings.render_distance, now);
}

/// RETURN of `effective_render_distance` and `streaming_render_distance`: `OptionsMixin`.
pub(crate) fn render_distance(game: &Game<'_>, capped: i32) -> i32 {
    if game.remote.is_some() && enabled(game) { game.settings.render_distance } else { capped }
}

/// `IntegratedServerMixin`: the singleplayer server's view distance.
pub(crate) fn server_distance(slot: &AtomicI32) {
    // the window's own distance, while it is overwritten
    static WINDOW: AtomicI32 = AtomicI32::new(0);
    let overwrite = config::get().view_distance_overwrite;
    if overwrite != 0 {
        let previous = slot.swap(overwrite, Ordering::Relaxed);
        if previous != overwrite {
            WINDOW.store(previous, Ordering::Relaxed);
        }
    } else {
        let window = WINDOW.swap(0, Ordering::Relaxed);
        if window != 0 {
            slot.store(window, Ordering::Relaxed);
        }
    }
}

/// `UpgradeCommand`: the outdated caches through the DataFixers, one world after another.
fn upgrade_later(store: &Arc<Store>, stores: Vec<(i32, PathBuf)>) -> Receiver<i32> {
    let (send, receive) = mpsc::channel();
    let store = store.clone();
    std::thread::Builder::new()
        .name("bobby-upgrade".into())
        .spawn(move || {
            let count = stores.len();
            for (index, (id, directory)) in stores.into_iter().enumerate() {
                upgrade_store(&store, &directory, index, count);
                let _ = send.send(id);
            }
            mod_bobby::upgraded();
        })
        .expect("bobby upgrade thread");
    receive
}

fn upgrade_store(store: &Store, directory: &Path, index: usize, count: usize) {
    let mut regions: Vec<(i32, i32)> = std::fs::read_dir(directory)
        .map(|it| it.flatten().filter_map(|e| e.file_name().to_str().and_then(storage::region_of)).collect())
        .unwrap_or_default();
    regions.sort_unstable();
    let mut chunks = Vec::new();
    for (x, z) in regions {
        let mut files = files();
        if let Some(region) = files.region(directory, (x << 5, z << 5), true, false) {
            chunks.extend(region.chunks().map(|(pos, _)| (pos.x, pos.z)));
        }
    }
    let mut total = chunks.len();
    let mut done = 0;
    mod_bobby::progress(done, total, index, count);
    let mut next = Instant::now() + Duration::from_secs(3);
    for pos in chunks {
        let at = horizon_core::position::ChunkPos::new(pos.0, pos.1);
        let read = files().region(directory, pos, true, false).and_then(|r| r.read(at).ok().flatten());
        let upgraded = read.and_then(|record| {
            let mut root = record.nbt(Limits::saved()).ok()?;
            if let Tag::Compound(entries) = &mut root.tag {
                entries.insert("isLightOn".into(), Tag::Byte(1));
            }
            horizon_world::datafix::update_chunk(&mut root.tag, &store.codec.dimension, Some("minecraft:flat"));
            ChunkRecord::from_nbt(&root, Compression::Zlib, record.timestamp, Limits::saved()).ok()
        });
        match upgraded {
            Some(record) => {
                if let Some(region) = files().region(directory, pos, true, false)
                    && region.write(at, &record).is_ok()
                {
                    done += 1;
                }
            }
            None => {
                log::warn!("[bobby] Error reading chunk {}/{}", pos.0, pos.1);
                total -= 1;
            }
        }
        if Instant::now() >= next || done == total {
            next = Instant::now() + Duration::from_secs(3);
            mod_bobby::progress(done, total, index, count);
        }
    }
    files().flush();
    mod_bobby::progress(done, total, index, count);
}
