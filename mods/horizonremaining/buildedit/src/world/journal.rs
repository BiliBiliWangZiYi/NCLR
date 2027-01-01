//! A large edit takes many ticks, and the game saves chunks whenever it likes: if the game ends in
//! between, half of the edit is on disk. So the whole edit is written down first (`N.edit`), then
//! what stood there, piece by piece as it is replaced (`N.back`), in the folder `buildedit` of the
//! world. Both go once the level is saved. What is found there when the world opens again was
//! interrupted, and can be finished or taken back.
use super::blocks::Blocks;
use super::edit::Edit;
use super::history::{Fate, own_world};
use crate::api::{Cx, Panel};
use crate::editor::form;
use crate::editor::form::Hint;
use crate::tuning::JOURNAL_COLUMNS;
use std::fs::File;
use std::io::{BufReader, BufWriter, Error, Read, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard};

const MAGIC: &[u8; 8] = b"BLDEDIT2";
/// Block states are numbers here, and a mod more or less gives them others: this tells.
static STATES: AtomicU64 = AtomicU64::new(0);
/// The world's folder, while its server runs.
static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Interrupted ones, oldest first.
static FOUND: Mutex<Vec<Found>> = Mutex::new(Vec::new());
/// Settled as the world closed: they go after its last save.
static SETTLED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub dimension: String,
    pub middle: [f64; 3],
    states: u64,
    /// The `.edit` file.
    pub path: PathBuf,
}
impl Found {
    fn write(&self, out: &mut impl Write) -> Result<()> {
        out.write_all(MAGIC)?;
        out.write_all(&self.states.to_le_bytes())?;
        for t in [&self.name, &self.dimension] {
            out.write_all(&(t.len() as u16).to_le_bytes())?;
            out.write_all(&t.as_bytes()[..t.len() as u16 as usize])?;
        }
        self.middle.iter().try_for_each(|v| out.write_all(&v.to_le_bytes()))
    }
    fn read(path: &Path, from: &mut impl Read) -> Result<Self> {
        let mut n = [0; 8];
        from.read_exact(&mut n)?;
        if &n != MAGIC {
            return Err(Error::other("not a file of BuildEdit"));
        }
        from.read_exact(&mut n)?;
        let states = u64::from_le_bytes(n);
        let mut text = || {
            let mut n = [0; 2];
            from.read_exact(&mut n)?;
            let mut t = vec![0; u16::from_le_bytes(n).into()];
            from.read_exact(&mut t)?;
            Result::Ok(String::from_utf8_lossy(&t).into_owned())
        };
        let (name, dimension) = (text()?, text()?);
        let mut middle = [0.0; 3];
        for v in &mut middle {
            from.read_exact(&mut n)?;
            *v = f64::from_le_bytes(n);
        }
        Ok(Self { name, dimension, middle, states, path: path.to_owned() })
    }
    /// The edit itself, or the one that puts back what stood there.
    fn load(&self, finish: bool) -> Result<Edit> {
        if !finish {
            return taken_back(&self.path.with_extension("back"));
        }
        let mut f = BufReader::new(File::open(&self.path)?);
        Self::read(&self.path, &mut f)?;
        Edit::read(&mut BufReader::new(flate2::read::ZlibDecoder::new(f)))
    }
    fn fits(&self) -> bool {
        self.states == STATES.load(Relaxed)
    }
}
/// The pieces, up to the one the game ended in: that was not in the world's files yet.
fn taken_back(path: &Path) -> Result<Edit> {
    let mut f = BufReader::new(File::open(path)?);
    let mut all = Edit::default();
    let mut n = [0; 8];
    while f.read_exact(&mut n).is_ok() {
        let mut piece = Vec::new();
        (&mut f).take(u64::from_le_bytes(n)).read_to_end(&mut piece)?;
        if piece.len() as u64 != u64::from_le_bytes(n) {
            break;
        }
        let e = Edit::read(&mut &piece[..])?;
        all.sections.extend(e.sections);
        all.tiles.extend(e.tiles);
        all.biomes.extend(e.biomes);
        all.entities.splice(..0, e.entities);
    }
    Ok(all)
}

/// The journal of the edit being written.
pub struct Journal {
    pub path: PathBuf,
    back: File,
    /// Sections, block entities, biomes and entities of the inverse that are written down.
    had: [usize; 4],
}
impl Journal {
    /// Notes what the inverse has more than at the last call. Before the game saves anything of it:
    /// in the same tick.
    pub fn note(&mut self, inverse: &Edit) -> Result<()> {
        let now = [inverse.sections.len(), inverse.tiles.len(), inverse.biomes.len(), inverse.entities.len()];
        if now == self.had {
            return Ok(());
        }
        let [s, t, b, e] = self.had;
        let piece = Edit { name: String::new(), sections: inverse.sections[s..].to_vec(), tiles: inverse.tiles[t..].to_vec(), biomes: inverse.biomes[b..].to_vec(), entities: inverse.entities[e..].to_vec() };
        let mut out = vec![0; 8];
        piece.write(&mut out)?;
        let len = (out.len() - 8) as u64;
        out[..8].copy_from_slice(&len.to_le_bytes());
        self.back.write_all(&out)?;
        self.had = now;
        Ok(())
    }
}
/// Does the edit take so long that it needs one?
pub fn large(edit: &Edit) -> bool {
    let mut seen = std::collections::HashSet::new();
    edit.sections.iter().map(|s| s.at).chain(edit.biomes.iter().map(|b| b.at)).any(|s| seen.insert((s[0], s[2])) && seen.len() >= JOURNAL_COLUMNS)
}
pub type Ready = Receiver<(Edit, Option<Journal>)>;
/// Writes the edit down on a thread of its own and gives it back; nothing may be changed before.
/// Without a journal if that is not possible (a full disk): then it is done as it always was.
pub fn begin(edit: Edit, dimension: &str) -> std::result::Result<Ready, Edit> {
    let Some(dir) = lock(&DIR).clone().filter(|_| large(&edit)) else { return Err(edit) };
    let (send, receive) = channel();
    let dimension = dimension.to_owned();
    std::thread::spawn(move || {
        let journal = start(&dir, &edit, dimension).inspect_err(|e| log::warn!("no journal of this edit: {e}")).ok();
        if let Err(e) = send.send((edit, journal))
            && let Some(j) = e.0.1
        {
            // The world was left meanwhile, and nothing was written into it.
            forget(&j.path);
        }
    });
    Ok(receive)
}
fn start(dir: &Path, edit: &Edit, dimension: String) -> Result<Journal> {
    std::fs::create_dir_all(dir)?;
    let next = 1 + numbered(dir).last().map_or(0, |f| f.0);
    let path = dir.join(format!("{next}.edit"));
    let write = || {
        let new = path.with_extension("new");
        let mut f = BufWriter::new(File::create(&new)?);
        Found { name: edit.name.clone(), dimension, middle: edit.middle().unwrap_or_default(), states: STATES.load(Relaxed), path: PathBuf::new() }.write(&mut f)?;
        let mut z = flate2::write::ZlibEncoder::new(f, flate2::Compression::fast());
        edit.write(&mut z)?;
        z.finish()?.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        let back = File::create(path.with_extension("back"))?;
        std::fs::rename(&new, &path)?;
        Result::Ok(Journal { path: path.clone(), back, had: [0; 4] })
    };
    write().inspect_err(|_| forget(&path))
}
pub fn forget(path: &Path) {
    ["edit", "back", "new"].iter().for_each(|e| _ = std::fs::remove_file(path.with_extension(e)));
    // Only if nothing else is in it.
    let _ = path.parent().map(std::fs::remove_dir);
}
/// The journals of a folder with their numbers, oldest first.
fn numbered(dir: &Path) -> Vec<(u32, PathBuf)> {
    let own = |p: PathBuf| Some((p.file_stem()?.to_str()?.parse().ok()?, p)).filter(|f| f.1.extension().is_some_and(|e| e == "edit"));
    let mut all: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| own(e.path())).collect();
    all.sort_unstable();
    all
}
fn find(dir: &Path) -> Vec<Found> {
    let read = |p: PathBuf| File::open(&p).and_then(|f| Found::read(&p, &mut BufReader::new(f))).inspect_err(|e| log::warn!("{}: {e}", p.display())).ok();
    numbered(dir).into_iter().filter_map(|f| read(f.1)).collect()
}

/// Every tick of the server.
pub fn server_tick(host: &dyn mod_api::ServerHost) {
    let mut dir = lock(&DIR);
    if dir.is_none() && let Some(world) = host.world_dir() {
        let own = world.join("buildedit");
        *lock(&FOUND) = find(&own);
        *dir = Some(own);
    }
}
/// The edit was brought to an end while the world closed.
pub fn settled(path: PathBuf) {
    lock(&SETTLED).push(path);
}
/// The server has saved for the last time and is gone.
pub fn server_stopped() {
    lock(&SETTLED).drain(..).for_each(|p| forget(&p));
    *lock(&DIR) = None;
    lock(&FOUND).clear();
}

/// The answer to an interrupted edit on its way.
struct Going {
    run: u64,
    found: Found,
    /// Its file could be read.
    read: Arc<AtomicBool>,
}
static GOING: Mutex<Option<Going>> = Mutex::new(None);
fn choose(cx: &mut Cx<'_>, found: &Found, finish: bool) {
    let read = Arc::new(AtomicBool::new(false));
    let (f, done) = (found.clone(), read.clone());
    let blocks: Arc<dyn Blocks> = cx.game.snapshot(super::Bounds { min: [0; 3], max: [0; 3] });
    let before = cx.history.runs;
    cx.history.attempt(blocks, &found.dimension, move |_| {
        let mut e = f.load(finish).map_err(|e| format!("the interrupted edit could not be read: {e}"))?;
        done.store(true, Relaxed);
        e.name = format!("{}{}", if finish { FINISH } else { BACK }, f.name);
        Ok(e)
    });
    if cx.history.runs != before {
        *lock(&GOING) = Some(Going { run: cx.history.runs, found: found.clone(), read });
    }
}
const FINISH: &str = "Finish: ";
const BACK: &str = "Take back: ";
/// It is dealt with, and so is an attempt to do that which was interrupted itself.
fn drop_found(found: &Found) {
    lock(&FOUND).retain(|f| {
        let gone = f == found || f.name == format!("{FINISH}{}", found.name) || f.name == format!("{BACK}{}", found.name);
        if gone {
            forget(&f.path);
        }
        !gone
    });
}
/// Once a frame, whether the editor is open or not.
pub fn frame(cx: &mut Cx<'_>) {
    static OF: AtomicU64 = AtomicU64::new(0);
    // Once a set of blocks.
    let set = Arc::as_ptr(cx.states) as u64;
    if OF.swap(set, Relaxed) != set {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        (0..cx.states.states.len() as u32).for_each(|s| cx.states.text(s).hash(&mut h));
        STATES.store(h.finish(), Relaxed);
    }
    let mut going = lock(&GOING);
    if let Some(g) = going.take_if(|g| cx.history.fate(g.run) != Fate::Going)
        && g.read.load(Relaxed)
    {
        drop_found(&g.found);
    }
    drop(going);
    static TOLD: Mutex<Option<PathBuf>> = Mutex::new(None);
    let (first, mut told) = (lock(&FOUND).first().map(|f| (f.path.clone(), f.name.clone())), lock(&TOLD));
    if let Some((path, name)) = &first
        && told.as_ref() != Some(path)
    {
        crate::editor::tell(cx.game, format!("[BuildEdit] The game ended in the middle of \"{name}\". Open the editor to finish it or to take it back."));
    }
    *told = first.map(|f| f.0);
}
pub fn left_world() {
    *lock(&GOING) = None;
}

/// "Interrupted edit": over the world until it is answered.
pub struct Interrupted;
impl Panel for Interrupted {
    fn id(&self) -> &'static str {
        "interrupted"
    }
    fn title(&self) -> &'static str {
        "Interrupted edit"
    }
    fn floats(&self) -> bool {
        true
    }
    fn wanted(&self, _: &Cx<'_>) -> Option<[f64; 3]> {
        lock(&FOUND).first().filter(|_| own_world()).map(|f| f.middle)
    }
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        let Some(f) = lock(&FOUND).first().cloned() else { return };
        form::note(ui, format!("The game ended in the middle of \"{}\". Part of it may be missing.", f.name));
        let fits = f.fits();
        if !fits {
            form::note(ui, "The game has other blocks now than then (a mod more or less), so it can't be done any more.");
        }
        ui.add_enabled_ui(!cx.history.busy, |ui| {
            ui.horizontal(|ui| {
                for (finish, name, what) in [(true, "Finish", "Writes the whole edit again."), (false, "Take back", "Puts back what stood there before the edit.")] {
                    if ui.add_enabled_ui(fits, |ui| ui.button(name).hint(what).clicked()).inner {
                        choose(cx, &f, finish);
                    }
                }
                if ui.button("Leave as it is").hint("Changes nothing and doesn't ask again.").clicked() {
                    drop_found(&f);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::mask::Selection;
    use super::super::{Bounds, edit::Tile};
    use super::*;
    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("buildedit-test-journal-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    fn fill(to: i32, state: u32) -> Edit {
        let mut e = Edit::fill("Fill", &Selection::of_box(Bounds::of([0; 3], [to, 20, to])), state);
        e.tiles.push(Tile { pos: [1, 2, 3], nbt: vec![10, 0] });
        e
    }
    #[test]
    fn only_large_edits_have_one() {
        let side = (JOURNAL_COLUMNS as f64).sqrt().ceil() as i32 * 16;
        assert!(large(&fill(side, 1)) && !large(&fill(15, 1)));
    }
    #[test]
    fn an_interrupted_edit_is_found_and_goes_both_ways() {
        let d = folder("both");
        let (edit, old) = (fill(60, 5), fill(60, 7));
        let mut j = start(&d, &edit, "minecraft:the_nether".into()).unwrap();
        let mut so_far = Edit::default();
        // Two pieces, nothing new in between.
        so_far.sections.extend_from_slice(&old.sections[..3]);
        j.note(&so_far).unwrap();
        j.note(&so_far).unwrap();
        so_far.sections.extend_from_slice(&old.sections[3..]);
        so_far.tiles = old.tiles.clone();
        j.note(&so_far).unwrap();
        let found = find(&d);
        assert_eq!((found.len(), found[0].name.as_str(), found[0].dimension.as_str()), (1, "Fill", "minecraft:the_nether"));
        let bytes = |mut e: Edit| {
            let mut out = Vec::new();
            e.name.clear();
            e.write(&mut out).unwrap();
            out
        };
        assert!(bytes(found[0].load(true).unwrap()) == bytes(edit.clone()) && bytes(found[0].load(false).unwrap()) == bytes(old.clone()));
        // The game ended while the second piece was written: the first still counts.
        let back = found[0].path.with_extension("back");
        let all = std::fs::read(&back).unwrap();
        std::fs::write(&back, &all[..all.len() - 5]).unwrap();
        assert!(bytes(found[0].load(false).unwrap()) == bytes(Edit { sections: old.sections[..3].to_vec(), ..Default::default() }));
        // The next one gets a number of its own, and the folder goes with the last.
        let next = start(&d, &edit, String::new()).unwrap();
        assert_ne!(next.path, j.path);
        forget(&j.path);
        assert!(d.exists());
        forget(&next.path);
        assert!(!d.exists());
    }
    #[test]
    fn other_files_are_no_journals() {
        let d = folder("other");
        std::fs::create_dir_all(&d).unwrap();
        for (name, bytes) in [("1.edit", &b"hello"[..]), ("2.edit", MAGIC), ("notes.edit", b""), ("3.new", b"")] {
            std::fs::write(d.join(name), bytes).unwrap();
        }
        assert_eq!(find(&d), []);
        let _ = std::fs::remove_dir_all(d);
    }
}
