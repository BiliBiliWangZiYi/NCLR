//! Custom tools: Lua files in `config/buildedit/tools/` become tools of the Tools window or entries
//! of the Operations menu. This file watches the folder; `tool.rs` runs them, `window.rs` lists
//! and edits them. For their writers: `docs/CUSTOM-TOOLS.md`.
mod runs;
mod tool;
pub mod blocks;
pub mod window;

use crate::api::{Cx, Operation, Tool};
use crate::editor::config;
use crate::script::Trouble;
use crate::script::declare::{Kind, Spec};
use crate::script::engine::Source;
use crate::tuning::script as t;
use crate::world::states::States;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Instant, SystemTime};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
/// Tools have names that last (`Tool::id`); there are few, and each is kept once.
pub fn lasting(s: &str) -> &'static str {
    static ALL: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut all = lock(&ALL);
    let all = all.get_or_insert_default();
    if let Some(s) = all.get(s) {
        return s;
    }
    let s: &'static str = Box::leak(s.into());
    all.insert(s);
    s
}

/// A script that works, in the version last read.
pub struct Version {
    pub number: u64,
    pub source: Source,
    pub spec: Spec,
}
/// When a file was written and how long it is.
type Stamp = Option<(SystemTime, u64)>;
/// A file of the folder.
pub struct Entry {
    pub id: &'static str,
    /// The Lua file.
    pub path: PathBuf,
    now: Mutex<Now>,
}
#[derive(Default)]
struct Now {
    stamps: [Stamp; 2],
    /// The last one that could be read; None while there was none.
    version: Option<Arc<Version>>,
    /// What is wrong with the file as it is now, or what went wrong in the last run.
    trouble: Option<Trouble>,
    /// `trouble` is about the file.
    broken: bool,
}
impl Entry {
    pub fn version(&self) -> Option<Arc<Version>> {
        lock(&self.now).version.clone()
    }
    /// What to show as wrong, and whether the file cannot be read (an older version runs then).
    pub fn trouble(&self) -> Option<(Trouble, bool)> {
        let n = lock(&self.now);
        n.trouble.clone().map(|t| (t, n.broken))
    }
    pub fn title(&self) -> String {
        self.version().map_or_else(|| self.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), |v| v.spec.name.clone())
    }
    /// How a run ended.
    pub fn ran(&self, how: Result<(), &Trouble>) {
        if let Err(e) = how {
            note(&self.title(), &e.to_string());
            crate::editor::say(failed(&self.title(), e));
        }
        let mut n = lock(&self.now);
        if !n.broken {
            n.trouble = how.err().cloned();
        }
    }
}

/// For the status bar.
pub fn failed(name: &str, e: &Trouble) -> String {
    format!("{name}: the script failed, nothing is placed ({e})")
}

struct Library {
    entries: Vec<Arc<Entry>>,
    looked: Option<Instant>,
    coming: Option<Receiver<Vec<Found>>>,
    /// Newest last.
    log: VecDeque<String>,
    versions: u64,
}
static LIBRARY: Mutex<Library> = Mutex::new(Library { entries: Vec::new(), looked: None, coming: None, log: VecDeque::new(), versions: 0 });

/// A line for the log of the "Custom Tools" window.
pub fn note(who: &str, line: &str) {
    log::info!("custom tool {who}: {line}");
    let log = &mut lock(&LIBRARY).log;
    log.push_back(format!("{who}: {line}"));
    while log.len() > 300 {
        log.pop_front();
    }
}
pub fn entries() -> Vec<Arc<Entry>> {
    lock(&LIBRARY).entries.clone()
}
pub fn folder() -> PathBuf {
    config::dir().join("tools")
}
/// Looks at the folder at once: something was written there.
pub fn look_now() {
    lock(&LIBRARY).looked = None;
}

/// What a look at the folder found.
struct Found {
    id: &'static str,
    path: PathBuf,
    stamps: [Stamp; 2],
    /// None: the file is as it was.
    read: Option<Result<(Source, Spec), Trouble>>,
    /// None: as it was; `Some(None)`: there is none.
    icon: Option<Option<egui::ColorImage>>,
}
fn stamp(p: &Path) -> Stamp {
    let m = std::fs::metadata(p).ok().filter(|m| m.is_file())?;
    Some((m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
}
/// The scripts of a folder: its `.lua` files and the folders with a `tool.lua`, by id. Names
/// that begin with `.` or `_` are left out.
fn scripts(folder: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, name) = (f.path(), f.file_name().to_string_lossy().into_owned());
        let (stem, path) = if path.is_dir() { (name.as_str(), path.join("tool.lua")) } else { (name.strip_suffix(".lua").unwrap_or(""), path) };
        if !stem.is_empty() && !stem.starts_with(['.', '_']) && path.is_file() {
            let id: String = stem.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
            out.push((format!("custom_{id}"), path));
        }
    }
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    out.truncate(200);
    out
}
fn read(path: &Path, stamp: Stamp, states: &Arc<States>) -> Result<(Source, Spec), Trouble> {
    if stamp.is_some_and(|s| s.1 > t::FILE) {
        return Err(Trouble::new(None, "the file is too long"));
    }
    let text = std::fs::read(path).map_err(|e| Trouble::new(None, e.to_string()))?;
    runs::guarded(|| Source::new(&String::from_utf8_lossy(&text), states))
}
fn icon(path: &Path) -> Option<egui::ColorImage> {
    if std::fs::metadata(path).ok()?.len() > t::FILE {
        return None;
    }
    let mut d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = d.read_info().ok()?;
    let (w, h) = r.info().size();
    if w > t::ICON || h > t::ICON {
        return None;
    }
    let mut bytes = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut bytes).ok()?;
    let n = info.color_type.samples();
    let rgba: Vec<u8> = bytes[..info.buffer_size()].chunks_exact(n).flat_map(|p| match n {
        1 => [p[0], p[0], p[0], 255],
        2 => [p[0], p[0], p[0], p[1]],
        3 => [p[0], p[1], p[2], 255],
        _ => [p[0], p[1], p[2], p[3]],
    }).collect();
    Some(egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba))
}
/// Each frame of the editor. True when tools came or went.
pub fn frame(cx: &mut Cx<'_>) -> bool {
    runs::frame(cx);
    if cx.states.states.is_empty() {
        return false;
    }
    let mut l = lock(&LIBRARY);
    if l.coming.is_none() && l.looked.is_none_or(|t| t.elapsed().as_millis() > 1000) {
        let known: Vec<(&'static str, [Stamp; 2])> = l.entries.iter().map(|e| (e.id, lock(&e.now).stamps)).collect();
        let (to, from) = channel();
        let (folder, states) = (folder(), cx.states.clone());
        (l.looked, l.coming) = (Some(Instant::now()), Some(from));
        std::thread::spawn(move || {
            // A file written this moment may not be whole yet.
            let fresh = |p: &Path| stamp(p).is_some_and(|s| s.0.elapsed().is_ok_and(|t| t.as_millis() < 200));
            if scripts(&folder).iter().any(|s| fresh(&s.1)) {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            let found = scripts(&folder).into_iter().map(|(id, path)| {
                let id = lasting(&id);
                let picture = path.with_file_name(if path.ends_with("tool.lua") { "icon.png".into() } else { path.with_extension("png").file_name().unwrap_or_default().to_owned() });
                let stamps = [stamp(&path), stamp(&picture)];
                let old = known.iter().find(|k| k.0 == id).map(|k| k.1);
                let new = |i: usize| old.is_none_or(|o| o[i] != stamps[i]);
                Found { id, stamps, read: new(0).then(|| read(&path, stamps[0], &states)), icon: new(1).then(|| icon(&picture)), path }
            });
            let _ = to.send(found.collect());
        });
    }
    let Some(found) = l.coming.as_ref().and_then(|c| match c.try_recv() {
        Err(std::sync::mpsc::TryRecvError::Empty) => None,
        r => Some(r.unwrap_or_default()),
    }) else { return false };
    l.coming = None;
    let shape = |l: &Library| -> Vec<_> { l.entries.iter().filter_map(|e| e.version().map(|v| (e.id, v.spec.kind == Kind::Operation, v.spec.name.clone(), v.spec.group.clone(), v.spec.key.clone()))).collect() };
    let before = shape(&l);
    let old = std::mem::take(&mut l.entries);
    let mut news = Vec::new();
    for f in found {
        let e = old.iter().find(|e| e.id == f.id && e.path == f.path).cloned().unwrap_or_else(|| Arc::new(Entry { id: f.id, path: f.path, now: Mutex::default() }));
        if lock(&e.now).stamps[0].is_some() && matches!(f.read, Some(Ok(_))) {
            news.push((e.title(), "read again".to_owned()));
        }
        if let Some(Err(t)) = &f.read {
            news.push((e.title(), t.to_string()));
        }
        {
            let mut n = lock(&e.now);
            n.stamps = f.stamps;
            match f.read {
                Some(Ok((source, spec))) => {
                    if let Some(what) = spec.untold() {
                        news.push((n.version.as_ref().map_or_else(|| spec.name.clone(), |v| v.spec.name.clone()), format!("hint: {what} has no `about`, so nobody is told what it does")));
                    }
                    crate::editor::icons::lines(e.id, spec.icon.clone());
                    l.versions += 1;
                    n.version = Some(Arc::new(Version { number: l.versions, source, spec }));
                    (n.trouble, n.broken) = (None, false);
                }
                Some(Err(t)) => (n.trouble, n.broken) = (Some(t), true),
                None => {}
            }
        }
        if let Some(i) = f.icon {
            crate::editor::icons::own(e.id, i);
        }
        l.entries.push(e);
    }
    let changed = before != shape(&l);
    drop(l);
    news.iter().for_each(|(who, what)| note(who, what));
    changed
}
/// The tools and operations of the scripts that can be read. Those there already stay as they
/// are, with their options.
pub fn sync(tools: &mut Vec<Box<dyn Tool>>, ops: &mut Vec<Box<dyn Operation>>) {
    let all: Vec<_> = entries().into_iter().filter_map(|e| Some((e.version()?.spec.kind == Kind::Operation, e))).collect();
    let is = |id: &str, op: bool| all.iter().any(|(o, e)| e.id == id && *o == op);
    tools.retain(|t| !t.id().starts_with("custom_") || is(t.id(), false));
    ops.retain(|o| !o.id().starts_with("custom_") || is(o.id(), true));
    for (op, e) in &all {
        if *op && !ops.iter().any(|o| o.id() == e.id) {
            ops.extend(tool::CustomOp::new(e.clone()).map(|o| Box::new(o) as Box<dyn Operation>));
        } else if !*op && !tools.iter().any(|t| t.id() == e.id) {
            tools.extend(tool::Custom::new(e.clone()).map(|t| Box::new(t) as Box<dyn Tool>));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::declare::Chosen;
    use crate::script::engine::{Engine, Give};
    use crate::script::kit::Work;
    use crate::script::lua::tests::{Land, real};
    use crate::world::blocks::Reader;
    use crate::world::{Bounds, P};
    use std::collections::BTreeMap;

    #[test]
    fn a_folder_holds_scripts_and_folders() {
        let f = std::env::temp_dir().join(format!("buildedit-custom-{}", std::process::id()));
        for (name, text) in [("My Tool.lua", ""), ("_off.lua", ""), ("notes.txt", ""), ("Big/tool.lua", ""), ("Big/icon.png", ""), ("Empty/readme.md", "")] {
            config::write(&f.join(name), text.as_bytes()).unwrap();
        }
        assert_eq!(scripts(&f).into_iter().map(|s| s.0).collect::<Vec<_>>(), ["custom_big", "custom_my_tool"]);
        std::fs::remove_dir_all(&f).unwrap();
        assert!(scripts(&f).is_empty());
    }
    /// Every function has its line and its example, and the examples of the reference can be read.
    #[test]
    fn the_reference_is_whole() {
        let doc = include_str!("../../../docs/CUSTOM-TOOLS.md");
        assert!(doc.trim_end() == window::REFERENCE.trim_end(), "test/check.sh copies it");
        for name in crate::script::kit::KNOWN.iter().filter(|n| !["tool", "options"].contains(n)) {
            assert!(doc.lines().any(|l| l.starts_with(&format!("| `{name}(")) && l.matches('|').count() >= 4), "{name}");
        }
        let states = Arc::new(crate::world::states::sample());
        for code in doc.split("```lua\n").skip(1).filter_map(|c| c.split("```").next()).filter(|c| c.contains("kind =")) {
            if let Err(e) = Source::new(code, &states) {
                assert!(e.text.contains("there is no block"), "{e}\n{code}");
            }
        }
    }
    /// `RESOURCES=exported data test/check.sh --release examples_build -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn examples_build() {
        let states = Arc::new(real(&std::env::var("RESOURCES").unwrap()));
        let land = Land(["stone", "water", "oak_log", "oak_leaves", "short_grass", "grass_block", "sand", "dirt", "farmland"].map(|n| (n, states.block(n).unwrap().default)).into());
        for (name, text) in window::EXAMPLES.iter().copied().chain(window::TEMPLATES.iter().map(|t| (t.0, t.2))) {
            let (source, spec) = Source::new(text, &states).unwrap_or_else(|e| panic!("{name}: {e}"));
            let work = Work { seed: 5, active: 1, area: Some(Bounds::of([-200; 3], [200; 3])), ..Work::idle() };
            let began = Instant::now();
            let mut reader = Reader::new(&land);
            let mut kinds: BTreeMap<String, u32> = BTreeMap::new();
            let mut count = |s: u32| *kinds.entry(states.text(s).trim_start_matches("minecraft:").to_owned()).or_default() += 1;
            let b = Bounds::of([10, 60, 10], [21, 72, 17]);
            if spec.kind == Kind::Brush {
                let mut e = Engine::new(&source, &spec.values(&Chosen::new(), 1), work, false).unwrap();
                for y in 58..80 {
                    for z in 0..24 {
                        for x in 8..32 {
                            let r = e.call("paint", [x, y, z], &[Give::Whole(x), Give::Whole(y), Give::Whole(z), Give::Number(0.5)], &mut reader, t::ONE).unwrap_or_else(|e| panic!("{name}: {e}"));
                            e.taken().iter().for_each(|s| count(s.1));
                            if let crate::script::lua::Answered::State(s) = r {
                                count(s);
                            }
                        }
                    }
                }
            } else {
                let points: Vec<P> = vec![[10, 66, 10], [40, 68, 22]];
                let give = match spec.kind {
                    Kind::Points(n, _) => Give::Points(points[..n].to_vec()),
                    _ => Give::Box(b, [b.min, b.max]),
                };
                let mut e = Engine::new(&source, &spec.values(&Chosen::new(), 1), work, true).unwrap();
                e.call("run", [0; 3], &[give], &mut reader, t::RUN).unwrap_or_else(|e| panic!("{name}: {e}"));
                let edit = e.blocks().finish("");
                edit.sections.iter().for_each(|s| s.mask.iter().for_each(|i| count(s.states.get(i))));
            }
            println!("{name}: {} ms {:?}", began.elapsed().as_millis(), kinds.iter().map(|(k, v)| format!("{k} {v}")).take(7).collect::<Vec<_>>());
            assert!(!kinds.is_empty(), "{name} sets nothing");
        }
    }
}
