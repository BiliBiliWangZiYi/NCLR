// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! How much room worlds take on the disk, counted one after another behind the menu.
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering},
    },
};

#[derive(Default)]
struct Sizes {
    /// By folder: when it was last played, and its size once that is known.
    known: HashMap<PathBuf, (i64, Option<i64>)>,
    waiting: VecDeque<(PathBuf, i64)>,
    counts: bool,
}

static SIZES: Mutex<Option<Sizes>> = Mutex::new(None);
static REVISION: AtomicU32 = AtomicU32::new(0);

fn lock() -> MutexGuard<'static, Option<Sizes>> {
    SIZES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Another number whenever all the sizes asked for came to be known.
pub fn revision() -> u32 {
    REVISION.load(Ordering::Relaxed)
}

/// The size of a world last played then, if it is known; else it is counted.
pub fn of(folder: &Path, played: i64) -> Option<i64> {
    let mut held = lock();
    let sizes = held.get_or_insert_default();
    if let Some((_, size)) = sizes.known.get(folder).filter(|known| known.0 == played) {
        return *size;
    }
    sizes.known.insert(folder.to_owned(), (played, None));
    sizes.waiting.push_back((folder.to_owned(), played));
    if !sizes.counts {
        sizes.counts = std::thread::Builder::new().name("dreamsmenu sizes".into()).spawn(count_all).is_ok();
    }
    None
}

fn count_all() {
    loop {
        let next = {
            let mut held = lock();
            let sizes = held.get_or_insert_default();
            let next = sizes.waiting.pop_front();
            sizes.counts = next.is_some();
            next
        };
        let Some((folder, played)) = next else { return };
        let size = count(&folder);
        let mut held = lock();
        let sizes = held.get_or_insert_default();
        if let Some(known) = sizes.known.get_mut(&folder).filter(|known| known.0 == played) {
            known.1 = Some(size);
        }
        // The planets change places once, not with each of the sizes.
        if sizes.waiting.is_empty() {
            REVISION.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Everything in the folder, but nothing a link leads to.
fn count(folder: &Path) -> i64 {
    let mut total = 0;
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        let Ok(inside) = std::fs::read_dir(&folder) else { continue };
        for entry in inside.flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(entry.path()),
                Ok(kind) if kind.is_file() => total += entry.metadata().map_or(0, |m| m.len() as i64),
                _ => {}
            }
        }
    }
    total
}

pub fn text(size: Option<i64>) -> String {
    let Some(bytes) = size else { return "...".into() };
    let mut value = bytes as f64;
    let mut units = ["B", "kB", "MB", "GB", "TB"].into_iter();
    let mut unit = units.next().unwrap_or_default();
    while value >= 1000.0
        && let Some(next) = units.next()
    {
        (value, unit) = (value / 1000.0, next);
    }
    let digits = if unit == "B" || value >= 100.0 { 0 } else if value >= 10.0 { 1 } else { 2 };
    format!("{value:.digits$} {unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_well() {
        assert_eq!([None, Some(999), Some(1500), Some(47_100_000), Some(320_000_000_000)].map(text), ["...", "999 B", "1.50 kB", "47.1 MB", "320 GB"]);
    }

    #[test]
    fn a_folder_is_counted_with_those_in_it() {
        let folder = std::env::temp_dir().join(format!("dreamsmenu-sizes-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("region")).unwrap();
        std::fs::write(folder.join("level.dat"), [0; 10]).unwrap();
        std::fs::write(folder.join("region/r.mca"), [0; 32]).unwrap();
        assert_eq!(of(&folder, 1), None);
        let found = (0..200).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            of(&folder, 1)
        });
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(found, Some(42));
    }
}
