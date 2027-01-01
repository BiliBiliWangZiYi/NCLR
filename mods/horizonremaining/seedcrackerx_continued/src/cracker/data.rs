// kaptainwutax.seedcrackerX.cracker: PillarData and the storage's ScheduledSet, and what the cracker asks of the game.
use super::scx_feature::FeatureData;
use super::scx_seeds::pillar_seed;
use super::scx_version::MCVersion;
use std::cmp::Ordering;
use std::sync::Arc;

/// What the cracker reaches for outside itself, so it runs, and is tested, without a game.
pub trait Host: Send + Sync {
    /// A line for the player.
    fn tell(&self, message: &str);
    /// A line for the player who switched debug on.
    fn debug(&self, message: &str);
    /// A line with a seed, to be copied with a click, in place of `${SEED}`.
    fn print_seed(&self, message: &str, seed: i64);
    /// The version whose world generation is assumed.
    fn version(&self) -> MCVersion;
    /// The world seed was found and is certain.
    fn world_seed_found(&self, seed: i64);
}

/// `PillarData`: the heights of the end pillars, in the order they were found.
#[derive(Clone, Debug)]
pub struct PillarData {
    heights: Vec<i32>,
}

impl PillarData {
    pub fn new(heights: Vec<i32>) -> PillarData {
        PillarData { heights }
    }

    pub fn test(&self, seed: i64) -> bool {
        // `(int) seed`, then java.util.Random(pillarSeed): the 16 bits the loop counts through.
        pillar_seed::get_pillar_heights(seed as i32 as i64)[..] == self.heights[..]
    }

    pub fn get_pillar_heights(&self, pillar_seed: i32) -> Vec<i32> {
        pillar_seed::get_pillar_heights(pillar_seed as i64).to_vec()
    }
}

/// `DataAddedEvent`: what runs, off the game's thread, once data has been stored.
pub type DataAddedEvent = Arc<dyn Fn(&super::scx_cracker_storage::DataStorage) + Send + Sync>;

/// `ScheduledSet`: a set that is added to in a queue and takes the queue in on `dump`, so a reader never sees it change
/// halfway. With a comparator it keeps its order, as the Java's TreeSet does: an element is put after the ones it ties with.
pub struct ScheduledSet<T> {
    base: Vec<T>,
    scheduled: Vec<T>,
    comparator: Option<fn(&T, &T) -> Ordering>,
    same: fn(&T, &T) -> bool,
}

impl<T: Clone> ScheduledSet<T> {
    pub fn new(comparator: Option<fn(&T, &T) -> Ordering>, same: fn(&T, &T) -> bool) -> ScheduledSet<T> {
        ScheduledSet { base: Vec::new(), scheduled: Vec::new(), comparator, same }
    }

    pub fn schedule_add(&mut self, e: T) {
        if !self.scheduled.iter().any(|s| (self.same)(s, &e)) {
            self.scheduled.push(e);
        }
    }

    pub fn dump(&mut self) {
        for e in std::mem::take(&mut self.scheduled) {
            if self.base.iter().any(|b| (self.same)(b, &e)) {
                continue;
            }
            match self.comparator {
                None => self.base.push(e),
                Some(cmp) => {
                    // A TreeSet with this comparator: it goes in front of the first element that sorts after it.
                    let at = self.base.iter().position(|b| cmp(&e, b) == Ordering::Less).unwrap_or(self.base.len());
                    self.base.insert(at, e);
                }
            }
        }
    }

    pub fn contains(&self, e: &T) -> bool {
        self.base.iter().any(|b| (self.same)(b, e)) || self.scheduled.iter().any(|s| (self.same)(s, e))
    }

    pub fn get_base_set(&mut self) -> &mut Vec<T> {
        &mut self.base
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.base.iter()
    }

    pub fn size(&self) -> usize {
        self.base.len()
    }
}

/// `DataStorage.Entry<Feature.Data<?>>`: the data and the event that runs when it was stored.
#[derive(Clone)]
pub struct FeatureEntry {
    pub data: FeatureData,
    pub event: DataAddedEvent,
}


/// `ProgressListener`: the percent of the search that is done, printed every fourth step.
pub struct ProgressListener {
    progress: f32,
    count: i32,
}

/// Java's `Float.toString`: a whole number keeps its `.0`.
pub fn java_float(f: f32) -> String {
    let s = format!("{f}");
    if s.contains('.') || s.contains('e') { s } else { format!("{s}.0") }
}

impl ProgressListener {
    pub fn new() -> ProgressListener {
        ProgressListener::with_progress(0.0)
    }

    pub fn with_progress(progress: f32) -> ProgressListener {
        ProgressListener { progress, count: 0 }
    }

    pub fn add_percent(&mut self, percent: f32, debug: bool, host: &dyn Host) {
        if (self.count & 3) == 0 && debug {
            host.debug(&format!("Progress: {}%", java_float(self.progress)));
        }
        self.count += 1;
        self.progress += percent;
    }
}

impl Default for ProgressListener {
    fn default() -> Self {
        Self::new()
    }
}
