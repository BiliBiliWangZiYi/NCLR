//! The seed of a world, kept from one visit to the next. A saved seed is not searched for again; instead everything found is held
//! against it, so a server that was reset is noticed.
use super::scx_cracker_lift::Place;
use super::scx_cracker_storage::DataStorage;
use super::scx_cracker_time_machine::Phase;
use super::scx_feature::FeatureData;
use super::scx_features::Features;
use super::scx_save as save;
use super::scx_worldgen_random::WorldgenRandom;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::Arc;

/// Whether a world of this seed has it there.
pub fn fits(d: &FeatureData, seed: i64) -> bool {
    match Place::of(d) {
        Some(place) => place.fits(seed as u64 & ((1 << 48) - 1)),
        None => d.test_start_world(seed, &mut WorldgenRandom::new(0)),
    }
}

/// The seed's line in the file of a world. It has two parts, so versions before 0.4.0 pass over it.
pub fn line(seed: i64) -> String {
    format!("seed;{seed}")
}

pub fn read(line: &str) -> Option<i64> {
    line.strip_prefix("seed;")?.parse().ok()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// Too little was found to say.
    Unsure,
    Same,
    Changed,
}

/// The last finds are what counts: a server can send the player to another world without a new connection.
const RECENT: usize = 8;

pub struct Known {
    pub seed: i64,
    /// What was held against the seed already, as its line in the file.
    seen: HashSet<String>,
    recent: VecDeque<bool>,
    /// The player was told that it no longer fits.
    told: bool,
}

impl Known {
    pub fn new(seed: i64) -> Known {
        Known { seed, seen: HashSet::new(), recent: VecDeque::new(), told: false }
    }

    /// Holds what is new among these against the seed.
    pub fn check<'a>(&mut self, finds: impl IntoIterator<Item = (String, &'a FeatureData)>) {
        for (line, d) in finds {
            if self.seen.insert(line) {
                self.recent.push_back(fits(d, self.seed));
                if self.recent.len() > RECENT {
                    self.recent.pop_front();
                }
            }
        }
    }

    /// How many of the last finds fit, and how many there are.
    pub fn count(&self) -> (usize, usize) {
        (self.recent.iter().filter(|f| **f).count(), self.recent.len())
    }

    /// By chance next to nothing fits, so two that do are enough. One or two that do not can be a chest or spawner somebody moved.
    pub fn verdict(&self) -> Verdict {
        let (fit, all) = self.count();
        let not = all - fit;
        if not >= 3 && not > fit {
            Verdict::Changed
        } else if fit >= 2 && fit >= not {
            Verdict::Same
        } else {
            Verdict::Unsure
        }
    }
}

/// Whether what earlier visits found is of the world being played, when no seed is known to hold it against. A server keeps its
/// address when it is reset, and one address can have several worlds. Each saved dungeon has a spawner, so a chunk that should have
/// one and has none speaks against it.
#[derive(Default)]
pub struct Earlier {
    /// The chunks with a saved dungeon, and for those that were read whether a spawner is there and on which tick it was read.
    chunks: HashMap<(i32, i32), Option<(bool, u64)>>,
    told: bool,
}

impl Earlier {
    /// A server can send a chunk first and its spawner a little later, so one without counts after this many ticks.
    const SURE: u64 = 100;

    fn new<'a>(lines: impl IntoIterator<Item = &'a String>) -> Earlier {
        let chunk = |l: &String| match l.split(';').collect::<Vec<_>>().as_slice() {
            ["dungeon", x, _, z] => Some((x.parse::<i32>().ok()? >> 4, z.parse::<i32>().ok()? >> 4)),
            _ => None,
        };
        Earlier { chunks: lines.into_iter().filter_map(chunk).map(|c| (c, None)).collect(), told: false }
    }

    /// A chunk of the overworld came or changed.
    pub fn read(&mut self, chunk: (i32, i32), spawner: bool, tick: u64) {
        if let Some(c) = self.chunks.get_mut(&chunk) {
            // Once seen it counts, also when somebody breaks it now.
            if !matches!(c, Some((true, _))) {
                *c = Some((spawner, tick));
            }
        }
    }

    /// How many saved dungeons are still there, and how many are not.
    pub fn count(&self, tick: u64) -> (usize, usize) {
        let there = self.chunks.values().flatten().filter(|(s, _)| *s).count();
        let gone = self.chunks.values().flatten().filter(|(s, at)| !s && tick >= at + Self::SURE).count();
        (there, gone)
    }

    pub fn verdict(&self, tick: u64) -> Verdict {
        let (there, gone) = self.count(tick);
        // Players break spawners, so a few may be gone. In another world hardly any chunk has one.
        if gone >= 3 && gone > there * 2 {
            Verdict::Changed
        } else if there >= 2 && there > gone {
            Verdict::Same
        } else {
            Verdict::Unsure
        }
    }

    /// The verdict, once when there is one.
    pub fn news(&mut self, tick: u64) -> Option<Verdict> {
        let v = self.verdict(tick);
        (v != Verdict::Unsure && !std::mem::replace(&mut self.told, true)).then_some(v)
    }
}

/// What is remembered of one world or server: the lines of its file, and the seed.
pub struct Book {
    lines: BTreeSet<String>,
    /// How many finds were there from earlier visits, and not taken in yet.
    pub earlier: usize,
    /// Something is not in the file yet.
    unsaved: bool,
    known: Option<Known>,
    /// The lines that were in the file when it was opened, and what speaks for them.
    old: BTreeSet<String>,
    pub visit: Earlier,
}

impl Book {
    /// Opens the file of the world. With a seed in it nothing will be searched.
    pub fn open(text: &str, storage: &DataStorage) -> Book {
        let lines: BTreeSet<String> = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
        let known = lines.iter().find_map(|l| read(l)).map(Known::new);
        if let Some(k) = &known {
            storage.get_time_machine().set_known(k.seed);
        }
        let earlier = lines.iter().filter(|l| read(l).is_none()).count();
        let visit = if known.is_none() { Earlier::new(&lines) } else { Earlier::default() };
        Book { old: lines.clone(), lines, earlier, unsaved: false, known, visit }
    }

    /// The new text of the file, when it changed.
    pub fn save(&mut self, storage: &DataStorage) -> Option<String> {
        for line in storage.base_data().iter().filter_map(save::line) {
            self.unsaved |= self.lines.insert(line);
        }
        std::mem::take(&mut self.unsaved).then(|| self.lines.iter().map(|l| format!("{l}\n")).collect())
    }

    /// The finds of earlier visits.
    pub fn finds(&self, features: &Features) -> Vec<FeatureData> {
        self.lines.iter().filter_map(|l| save::read(l, features)).collect()
    }

    /// Takes in the seed once it is certain: `true` when it is new, and should be saved at once.
    pub fn learn(&mut self, storage: &DataStorage) -> bool {
        let new = self.known.is_none();
        if new {
            let tm = storage.get_time_machine();
            let Some(seed) = tm.is_confirmed().then(|| tm.world_seeds().into_iter().next()).flatten() else { return false };
            self.known = Some(Known::new(seed));
            self.lines.insert(line(seed));
            self.unsaved = true;
        }
        self.look(storage);
        new
    }

    fn look(&mut self, storage: &DataStorage) {
        if let Some(k) = &mut self.known {
            let finds = storage.base_data();
            k.check(finds.iter().filter_map(|d| Some((save::line(d)?, d))));
        }
    }

    /// `true` once, when the seed stopped fitting.
    pub fn stopped_fitting(&mut self) -> bool {
        self.known.as_mut().is_some_and(|k| k.verdict() == Verdict::Changed && !std::mem::replace(&mut k.told, true))
    }

    /// The seed, how many of the last finds fit it, and how many those are.
    pub fn known(&self) -> Option<(i64, usize, usize)> {
        self.known.as_ref().map(|k| (k.seed, k.count().0, k.count().1))
    }

    /// `seed check`: whether the seed still fits this world. If not, it is forgotten with all that was found in the old world, and
    /// the search starts again from what was found in the new one.
    pub fn check(&mut self, storage: &DataStorage) -> Option<Verdict> {
        self.look(storage);
        let k = self.known.as_ref()?;
        let (seed, verdict) = (k.seed, k.verdict());
        if verdict == Verdict::Changed {
            let new: Vec<FeatureData> = storage.base_data().into_iter().filter(|d| !fits(d, seed)).collect();
            storage.clear();
            self.start_over(storage, new);
        }
        Some(verdict)
    }

    /// Goes on with these finds alone.
    fn start_over(&mut self, storage: &DataStorage, finds: Vec<FeatureData>) {
        *self = Book { lines: finds.iter().filter_map(save::line).collect(), unsaved: true, ..Book::empty() };
        for d in finds {
            storage.add_base_data(d, Arc::new(|s: &DataStorage| s.get_time_machine().poke(s, Some(Phase::Lifting))));
        }
    }

    /// Drops what earlier visits found and keeps what this one did. Returns how many finds stay.
    pub fn fresh(&mut self, storage: &DataStorage) -> usize {
        let new: Vec<FeatureData> = storage.base_data().into_iter().filter(|d| save::line(d).is_none_or(|l| !self.old.contains(&l))).collect();
        let n = new.len();
        storage.clear();
        self.start_over(storage, new);
        n
    }

    fn empty() -> Book {
        Book { lines: BTreeSet::new(), earlier: 0, unsaved: false, known: None, old: BTreeSet::new(), visit: Earlier::default() }
    }

    /// Forgets everything.
    pub fn clear(&mut self) {
        *self = Book::empty();
    }
}
