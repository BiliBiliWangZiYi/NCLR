//! `impl/storage`: the loaded bank, the backends, connection settings and the global defaults.
use crate::config::{Backend, ct};
use crate::gps::Coordinate;
use crate::json::J;
use crate::memory::{Bank, Key, flatten_json, unflatten_json};
use crate::metadata::Metadata;
use crate::nbt;
use crate::time::Instant;
use crate::util::{magnitude_space, tr_with, lit};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use mod_api::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::JoinHandle;

/// `Constants.STORAGE_DIR`.
pub const DIR: &str = "chesttracker";

#[derive(Default)]
struct State {
    loaded: Option<Bank>,
    /// `Storage.backend`, set from the config at the start and by the config screen.
    backend: Option<Backend>,
    /// `GameMemoryBackend.storage`.
    memory: BTreeMap<String, Bank>,
    connections: Option<BTreeMap<String, Option<String>>>,
    defaults: Option<Metadata>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}
/// `pendingSaves`: the last save of each file.
static PENDING: Mutex<Vec<(String, JoinHandle<bool>)>> = Mutex::new(Vec::new());

/// `getLoadedInternal().map(f)`.
pub fn with_bank<R>(f: impl FnOnce(&mut Bank) -> R) -> Option<R> {
    // Taken out, so that `f` may look at the storage again.
    let mut bank = STATE.with_borrow_mut(|s| s.loaded.take())?;
    let r = f(&mut bank);
    STATE.with_borrow_mut(|s| _ = s.loaded.get_or_insert(bank));
    Some(r)
}
pub fn loaded_id() -> Option<String> {
    STATE.with_borrow(|s| s.loaded.as_ref().map(|b| b.id.clone()))
}

fn backend() -> Backend {
    STATE.with_borrow_mut(|s| *s.backend.get_or_insert_with(|| ct().storage.storage_backend))
}
/// `Backend.Type.load`.
pub fn set_backend(h: &dyn ClientHost, backend: Backend) {
    unload(h);
    STATE.with_borrow_mut(|s| s.backend = Some(backend));
}

fn extension() -> &'static str {
    if backend() == Backend::Json { ".json" } else { ".nbt" }
}
fn data_path(id: &str) -> PathBuf {
    Path::new(DIR).join(format!("{id}{}", extension()))
}
fn meta_path(id: &str) -> PathBuf {
    Path::new(DIR).join(format!("{id}{}.meta", extension()))
}

/// `FileUtil.tryMove` to the name with `.corrupt`.
fn corrupt(path: &Path) {
    if !path.is_file() {
        return;
    }
    let mut to = path.as_os_str().to_owned();
    to.push(".corrupt");
    if let Err(e) = std::fs::rename(path, &to) {
        log::error!("Error moving {}: {e}", path.display());
    }
}

/// `FileUtil.loadFromNbt`, up to the codec.
fn read_nbt(path: &Path) -> Option<Result<nbt::Compound, String>> {
    if !path.is_file() {
        return None;
    }
    let read = || {
        let mut bytes = Vec::new();
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        GzDecoder::new(file).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        nbt::read(&bytes).ok_or_else(|| "Invalid NBT".to_owned())
    };
    Some(read())
}
pub fn load_nbt<T>(path: &Path, decode: impl FnOnce(&nbt::Compound) -> Result<T, String>) -> Option<T> {
    match read_nbt(path)?.and_then(|c| decode(&c)) {
        Ok(v) => Some(v),
        Err(e) => {
            log::error!("Error loading object at {}: {e}", path.display());
            corrupt(path);
            None
        }
    }
}

fn gzip(c: &nbt::Compound) -> Vec<u8> {
    let mut out = GzEncoder::new(Vec::new(), Compression::default());
    _ = out.write_all(&nbt::write(c));
    out.finish().unwrap_or_default()
}
/// `FileUtil.saveToNbt`.
pub fn save_nbt(path: &Path, c: &nbt::Compound) -> bool {
    write_file(path, &gzip(c))
}
/// Writes to a new file first, so that a stopped game cannot leave half of one.
fn write_file(path: &Path, bytes: &[u8]) -> bool {
    let write = || {
        path.parent().map_or(Ok(()), std::fs::create_dir_all)?;
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, path)
    };
    write().inspect_err(|e| log::error!("Error saving {}: {e}", path.display())).is_ok()
}

/// `FileUtil.gson().toJson`.
fn gson(j: &J) -> String {
    if ct().storage.readable_json_memories { j.pretty() } else { j.compact() }
}

// ---- ConnectionSettings ----------------------------------------------------

fn connections<R>(f: impl FnOnce(&mut BTreeMap<String, Option<String>>) -> R) -> R {
    if STATE.with_borrow(|s| s.connections.is_none()) {
        let decode = |c: &nbt::Compound| {
            let one = |(id, c): &(String, nbt::Tag)| {
                let c = c.as_compound().ok_or("Not a map")?;
                Ok((id.clone(), c.get("memory_bank_id_override").and_then(nbt::Tag::as_str).map(str::to_owned)))
            };
            c.0.iter().map(one).collect::<Result<_, String>>()
        };
        let read = load_nbt(&Path::new(DIR).join("connection_settings.dat"), decode).unwrap_or_default();
        STATE.with_borrow_mut(|s| s.connections = Some(read));
    }
    STATE.with_borrow_mut(|s| f(s.connections.get_or_insert_default()))
}
fn save_connections() {
    let saved = connections(|all| {
        let one = |(id, over): (&String, &Option<String>)| {
            let mut c = nbt::Compound::new();
            if let Some(over) = over {
                c.put_str("memory_bank_id_override", over.as_str());
            }
            (id.clone(), nbt::Tag::Compound(c))
        };
        nbt::Compound(all.iter().map(one).collect())
    });
    write_file(&Path::new(DIR).join("connection_settings.dat"), &gzip(&saved));
}
/// `getOrCreate(id).memoryBankIdOverride()`.
pub fn connection_override(id: &str) -> Option<String> {
    if let Some(found) = connections(|all| all.get(id).cloned()) {
        return found;
    }
    connections(|all| all.insert(id.to_owned(), None));
    save_connections();
    None
}
/// `put(id, getOrCreate(id).setOverride(over))`.
/// The override as it stands; `None` for a coordinate without settings.
pub fn connection(id: &str) -> Option<Option<String>> {
    connections(|all| all.get(id).cloned())
}
pub fn set_connection_override(id: &str, over: Option<String>) {
    connections(|all| all.insert(id.to_owned(), over));
    save_connections();
}

// ---- GlobalMemoryBankDefaults ----------------------------------------------

fn defaults_path() -> PathBuf {
    Path::new(DIR).join("memory_bank_defaults.dat")
}
pub fn global_defaults(h: &dyn Host) -> Metadata {
    if let Some(d) = STATE.with_borrow(|s| s.defaults.clone()) {
        return d.copy_as_defaults();
    }
    let decode = |c: &nbt::Compound| Metadata::load_nbt(h, c).ok_or_else(|| "Invalid metadata".to_owned());
    let read = load_nbt(&defaults_path(), decode).unwrap_or_else(Metadata::blank);
    STATE.with_borrow_mut(|s| s.defaults = Some(read.clone()));
    read.copy_as_defaults()
}
pub fn set_global_defaults(h: &dyn Host, metadata: &Metadata) {
    let defaults = metadata.copy_as_defaults();
    write_file(&defaults_path(), &gzip(&defaults.save_nbt(h)));
    STATE.with_borrow_mut(|s| s.defaults = Some(defaults));
}

// ---- Storage and the backends ----------------------------------------------

/// `Storage.loadMetadata`.
pub fn load_metadata(h: &dyn Host, id: &str) -> Option<Metadata> {
    if loaded_id().as_deref() == Some(id) {
        return with_bank(|b| b.metadata.clone());
    }
    if backend() == Backend::Memory {
        return STATE.with_borrow(|s| s.memory.get(id).map(|b| b.metadata.clone()));
    }
    let path = meta_path(id);
    if !path.is_file() {
        return None;
    }
    match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| J::parse(&s)) {
        Ok(j) => {
            let read = Metadata::load(h, &j);
            if read.is_none() {
                log::error!("Invalid metadata JSON: {id}");
            }
            read
        }
        Err(e) => {
            log::error!("Error decoding metadata: {e}");
            corrupt(&path);
            None
        }
    }
}

fn write_metadata(h: &dyn Host, id: &str, metadata: &Metadata) -> bool {
    write_file(&meta_path(id), gson(&metadata.save(h)).as_bytes())
}

/// `Storage.saveMetadata`.
pub fn save_metadata(h: &dyn ClientHost, id: &str, mut metadata: Metadata) -> bool {
    if loaded_id().as_deref() == Some(id) {
        with_bank(|b| b.metadata = metadata);
        save(h);
        return true;
    }
    metadata.last_modified = Instant::now();
    if backend() == Backend::Memory {
        STATE.with_borrow_mut(|s| match s.memory.get_mut(id) {
            Some(b) => b.metadata = metadata,
            None => _ = s.memory.insert(id.to_owned(), Bank::new(id, metadata)),
        });
        return true;
    }
    write_metadata(h, id, &metadata)
}

/// `Backend.getAllIds`.
pub fn all_ids() -> Vec<String> {
    if backend() == Backend::Memory {
        return STATE.with_borrow(|s| s.memory.keys().cloned().collect());
    }
    fn walk(dir: &Path, prefix: &str, end: &str, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let name = format!("{prefix}{}", e.file_name().to_string_lossy());
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&e.path(), &format!("{name}/"), end, out);
            } else if let Some(id) = name.strip_suffix(end) {
                out.push(id.to_owned());
            }
        }
    }
    let mut out = Vec::new();
    walk(Path::new(DIR), "", &format!("{}.meta", extension()), &mut out);
    out
}
pub fn exists(id: &str) -> bool {
    all_ids().iter().any(|i| i == id)
}

/// `Backend.delete`.
pub fn delete(id: &str) {
    if backend() == Backend::Memory {
        STATE.with_borrow_mut(|s| s.memory.remove(id));
        return;
    }
    for path in [data_path(id), meta_path(id)] {
        if path.is_file() {
            match std::fs::remove_file(&path) {
                Ok(()) => log::info!("Deleted {}", path.display()),
                Err(e) => log::error!("{e}"),
            }
        }
    }
}

/// `getBackendLabel`.
pub fn backend_label(id: &str) -> Text {
    if backend() == Backend::Memory {
        return lit("");
    }
    let size = |p: PathBuf| std::fs::metadata(p).map_or(0, |m| if m.is_file() { m.len() } else { 0 });
    let size = size(data_path(id)) + size(meta_path(id));
    tr_with("chesttracker.storage.json.fileSize", [lit(format!("{}B", magnitude_space(size, 2)))])
}

/// Whether the game can read and write an item's JSON now; it cannot without a player.
pub fn items_readable(h: &dyn Host) -> bool {
    !matches!(h.item_from_json(r#"{"id":"minecraft:stone"}"#), Err(ItemJsonError::Unavailable))
}

/// `Storage.load`.
pub fn load(h: &dyn Host, id: &str) -> Option<Bank> {
    if backend() == Backend::Memory {
        return STATE.with_borrow(|s| s.memory.get(id).cloned());
    }
    let path = data_path(id);
    let Some(metadata) = load_metadata(h, id) else {
        // Java starts an empty bank here and writes it over this one; the files are kept instead.
        if path.is_file() {
            corrupt(&path);
            corrupt(&meta_path(id));
        }
        return None;
    };
    let mut bank = Bank::new(id, metadata);
    let keys = if backend() == Backend::Nbt {
        load_nbt(&path, |c| Bank::load_keys(h, c))
    } else if path.is_file() {
        let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| J::parse(&s));
        let read = read.and_then(|j| unflatten_json(h, &j).ok_or_else(|| "Invalid Memories JSON".to_owned()));
        read.inspect_err(|e| {
            log::error!("Error loading {}: {e}", path.display());
            corrupt(&path);
        })
        .ok()
    } else {
        None
    };
    bank.keys = keys.unwrap_or_default();
    Some(bank)
}

/// `MemoryBankAccessImpl.save` and `Backend.save`.
pub fn save(h: &dyn ClientHost) {
    with_bank(|b| save_bank(h, b));
}
pub fn save_bank(h: &dyn Host, bank: &mut Bank) {
    bank.metadata.last_modified = Instant::now();
    if backend() == Backend::Memory {
        STATE.with_borrow_mut(|s| s.memory.insert(bank.id.clone(), bank.clone()));
        return;
    }
    let json = backend() == Backend::Json;
    if json && !bank.keys.is_empty() && !items_readable(h) {
        log::error!("Not saving {}: its items cannot be written now", bank.id);
        return;
    }
    let meta = gson(&bank.metadata.save(h));
    let data = if json { Data::Json(gson(&flatten_json(h, &bank.keys))) } else { Data::Nbt(bank.save(h)) };
    let (meta_path, path) = (meta_path(&bank.id), data_path(&bank.id));
    if !ct().storage.async_saving {
        wait(Some(&bank.id));
        if write_file(&meta_path, meta.as_bytes()) {
            write_file(&path, &data.bytes());
        }
        return;
    }
    // `AsyncSaving`: a save of the same bank that is still running ends first.
    wait(Some(&bank.id));
    let run = move || write_file(&meta_path, meta.as_bytes()) && replace_keeping_old(&path, &data.bytes());
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    pending.push((bank.id.clone(), std::thread::spawn(run)));
}

enum Data {
    Json(String),
    Nbt(nbt::Compound),
}
impl Data {
    fn bytes(self) -> Vec<u8> {
        match self {
            Self::Json(s) => s.into_bytes(),
            Self::Nbt(c) => gzip(&c),
        }
    }
}

/// The atomic save of `AsyncSaving`: a temporary file, and the file before as `.old`.
fn replace_keeping_old(path: &Path, bytes: &[u8]) -> bool {
    let with = |end: &str| {
        let mut p = path.as_os_str().to_owned();
        p.push(end);
        PathBuf::from(p)
    };
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    let (tmp, old) = (with(&format!(".tmp.{millis}")), with(".old"));
    let run = || {
        path.parent().map_or(Ok(()), std::fs::create_dir_all)?;
        std::fs::write(&tmp, bytes)?;
        if path.exists() {
            std::fs::rename(path, &old)?;
        }
        std::fs::rename(&tmp, path).inspect_err(|_| _ = std::fs::rename(&old, path))
    };
    let done: std::io::Result<()> = run();
    if let Err(e) = &done {
        log::error!("IO Exception during atomic save for {}: {e}", path.display());
        _ = std::fs::remove_file(&tmp);
    }
    done.is_ok()
}

/// `waitForPendingSaves`, for one bank or all.
pub fn wait(id: Option<&str>) {
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    let (now, later) = std::mem::take(&mut *pending).into_iter().partition(|p| id.is_none_or(|id| p.0 == id));
    *pending = later;
    drop(pending);
    let now: Vec<(String, JoinHandle<bool>)> = now;
    for (id, save) in now {
        if !save.join().unwrap_or(false) {
            log::warn!("Save failed for {id}, data may be incomplete");
        }
    }
}

// ---- MemoryBankAccessImpl --------------------------------------------------

/// `loadOrCreate`.
pub fn load_or_create(h: &dyn ClientHost, id: &str, name: &str, defaults: Option<Metadata>) {
    unload(h);
    let host = h;
    let mut bank = load(host, id).unwrap_or_else(|| {
        let global = defaults.is_none();
        let defaults = defaults.unwrap_or_else(|| global_defaults(host));
        let uses = global || defaults.uses_global_defaults;
        Bank::new(id, Metadata::from_defaults(Some(name.to_owned()), &defaults, uses))
    });
    save_bank(host, &mut bank);
    STATE.with_borrow_mut(|s| s.loaded = Some(bank));
}
pub fn load_with_defaults(h: &dyn ClientHost, coordinate: &Coordinate) {
    let id = connection_override(coordinate.id()).unwrap_or_else(|| coordinate.id().to_owned());
    load_or_create(h, &id, coordinate.friendly_name(), None);
}
pub fn unload(h: &dyn ClientHost) -> bool {
    save(h);
    STATE.with_borrow_mut(|s| s.loaded.take()).is_some()
}

/// The keys of the loaded bank.
pub fn with_key<R>(key: &str, f: impl FnOnce(&Key) -> R) -> Option<R> {
    with_bank(|b| b.keys.get(key).map(f)).flatten()
}
