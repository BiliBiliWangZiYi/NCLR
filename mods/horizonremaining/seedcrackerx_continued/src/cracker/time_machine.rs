// kaptainwutax.seedcrackerX.cracker.storage.TimeMachine: the search itself. From the pillars of the End, or from
// structures with enough bits, to structure seeds; from those, by dungeons, to the world seed. The structure searches are the
// Java's; how it goes on from there is this mod's own (see `poke`), because 26.4 servers send no hash of the seed.
use super::scx_cracker_data::ProgressListener;
use super::scx_cracker_dungeons::{Dungeons, LANES};
use super::scx_cracker_lift::{self as lift, Outlook, Place};
use super::scx_cracker_storage::DataStorage;
use super::scx_feature::{DecoratorDetail, Detail, Feature, FeatureData, StructureClass};
use super::scx_lcg::LCG;
use super::scx_rand::ChunkRand;
use super::scx_seeds::structure_seed;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, MutexGuard};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Biomes,
    StructureReduce,
    Structures,
    Lifting,
    Pillars,
}

#[derive(Default)]
struct State {
    pillar_seeds: Option<Vec<i32>>,
    structure_seeds: HashSet<i64>,
    world_seeds: HashSet<i64>,
    /// The one world seed is certain.
    confirmed: bool,
    /// How much there was to go on the last time: structures, dungeons, pillars.
    last_work: Option<(usize, usize, bool)>,
    told_likely: Option<i64>,
    /// How many structures the last search from structures had.
    last_lift: usize,
    /// The number of structures for which it was said that nothing fits.
    told_none: usize,
    /// And for which it was tried to leave each one out.
    left_out: usize,
}

pub struct TimeMachine {
    is_running: AtomicBool,
    should_terminate: AtomicBool,
    state: Mutex<State>,
    /// How many threads the brute force may use.
    threads: AtomicI32,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl TimeMachine {
    pub fn new() -> TimeMachine {
        TimeMachine { is_running: AtomicBool::new(false), should_terminate: AtomicBool::new(false), state: Mutex::new(State::default()), threads: AtomicI32::new(super::scx_threads::search_threads(false)) }
    }

    pub fn is_running(&self) -> bool {
        self.is_running.load(Ordering::SeqCst)
    }

    pub fn set_running(&self, running: bool) {
        self.is_running.store(running, Ordering::SeqCst);
    }

    pub fn should_terminate(&self) -> bool {
        self.should_terminate.load(Ordering::Relaxed)
    }

    pub fn terminate(&self) {
        self.should_terminate.store(true, Ordering::SeqCst);
    }

    /// How many threads the next search uses.
    pub fn set_threads(&self, threads: i32) {
        self.threads.store(threads.max(1), Ordering::Relaxed);
    }

    fn threads(&self) -> usize {
        self.threads.load(Ordering::Relaxed).max(1) as usize
    }

    pub fn pillar_seeds(&self) -> Option<Vec<i32>> {
        lock(&self.state).pillar_seeds.clone()
    }

    pub fn structure_seeds(&self) -> HashSet<i64> {
        lock(&self.state).structure_seeds.clone()
    }

    pub fn set_structure_seeds(&self, seeds: HashSet<i64>) {
        lock(&self.state).structure_seeds = seeds;
    }

    /// `structureSeeds.add(seed)`: whether it was new.
    pub fn add_structure_seed(&self, seed: i64) -> bool {
        lock(&self.state).structure_seeds.insert(seed)
    }

    pub fn world_seeds(&self) -> HashSet<i64> {
        lock(&self.state).world_seeds.clone()
    }

    /// How many structures the last search had.
    pub fn searched_with(&self) -> usize {
        lock(&self.state).last_lift
    }

    /// The seed is known from an earlier visit: nothing is searched.
    pub fn set_known(&self, seed: i64) {
        let mut s = lock(&self.state);
        s.world_seeds = HashSet::from([seed]);
        s.structure_seeds = HashSet::from([seed & ((1 << 48) - 1)]);
        s.confirmed = true;
    }

    pub fn is_confirmed(&self) -> bool {
        lock(&self.state).confirmed
    }

    /// `timeMachine(partialWorldSeed, pillarSeed)`: the structure seed with those 16 bits from the pillar and the rest chosen.
    pub fn time_machine(inverse_lcg: &LCG, partial_world_seed: i64, pillar_seed: i32) -> i64 {
        let mut current: i64 = 0;
        current |= (partial_world_seed & 0xFFFF_0000) << 16;
        current |= (pillar_seed as i64) << 16;
        current |= partial_world_seed & 0xFFFF;
        current = inverse_lcg.next_seed(current);
        current ^ LCG::JAVA.multiplier
    }

    /// Something was found: take the search as far as the data allow. The Java walks through its phases here; this is wait
    /// mode, for servers that no longer send the hash of the seed (26.4 and newer):
    ///
    /// 1. structures give the lower 48 bits, the structure seed: a search once there is enough to start one, then every
    ///    further structure strikes out the seeds it does not fit;
    /// 2. dungeons, which are placed by all 64 bits, give the rest: every full seed of every structure seed left is tried
    ///    against all of them, once there are enough dungeons for chance not to pass.
    ///
    /// A seed is only called found when it is the only one that fits and chance is ruled out.
    pub fn poke(&self, data: &DataStorage, _phase: Option<Phase>) {
        if self.should_terminate() || lock(&self.state).confirmed {
            return;
        }
        let structures = Self::search_cache(data);
        let dungeons = Self::dungeons(data);
        let pillars = lock(&data.pillar_data).is_some();
        let work = (structures.len(), dungeons.len(), pillars);
        {
            let mut s = lock(&self.state);
            if s.last_work == Some(work) {
                return;
            }
            s.last_work = Some(work);
        }
        self.set_running(true);
        if self.structure_seeds().is_empty() {
            if !self.poke_lifting(data) {
                self.poke_pillars(data);
                self.poke_structures(data);
            }
        } else {
            self.reduce(&structures);
        }
        if !self.should_terminate() {
            self.search_world_seeds(data, &dungeons);
        }
    }

    /// The dungeons of 1.18 and newer.
    fn dungeons(data: &DataStorage) -> Vec<FeatureData> {
        data.base_data().into_iter().filter(|e| matches!(&*e.feature, Feature::Decorator(d) if d.is_dungeon())).collect()
    }

    /// How many wrong seeds would be expected to fit these dungeons by chance, with `structure_seeds` still possible.
    pub fn expected_wrong(structure_seeds: usize, dungeons: &[FeatureData]) -> f64 {
        dungeons.iter().fold(structure_seeds as f64 * 65536.0, |n, d| n * d.dungeon_chance())
    }

    /// The same, with any `misses` of the dungeons left out.
    fn expected_wrong_but(structure_seeds: usize, dungeons: &[FeatureData], misses: usize) -> f64 {
        let mut chances: Vec<f64> = dungeons.iter().map(FeatureData::dungeon_chance).collect();
        chances.sort_unstable_by(f64::total_cmp);
        let ways = (0..misses).fold(1.0, |n, i| n * (dungeons.len() - i) as f64 / (i + 1) as f64);
        chances[misses..].iter().fold(structure_seeds as f64 * 65536.0 * ways, |n, c| n * c)
    }

    /// Strikes out the structure seeds a structure found since does not fit.
    fn reduce(&self, structures: &[FeatureData]) {
        let seeds = self.structure_seeds();
        if seeds.len() < 2 {
            return;
        }
        // The ones with the fewest structures that do not fit: all of them fit the right seed, but for one that was changed.
        let mut rand = ChunkRand::new();
        let misses: Vec<(usize, i64)> = seeds.iter().map(|s| (structures.iter().filter(|d| !d.test_start(*s, &mut rand)).count(), *s)).collect();
        let fewest = misses.iter().map(|m| m.0).min().unwrap_or(0);
        let left: HashSet<i64> = misses.into_iter().filter(|m| m.0 == fewest).map(|m| m.1).collect();
        if left.len() < seeds.len() {
            lock(&self.state).structure_seeds = left;
        }
    }

    /// Above this many structure seeds the full search would take too long: more structures are needed first.
    pub const MOST_STRUCTURE_SEEDS: usize = 40_000;
    /// The search starts when fewer wrong seeds than this are expected to pass.
    pub const START_BELOW: f64 = 0.01;
    /// How many dungeons are looked at when some of them may be wrong.
    pub const ENOUGH_DUNGEONS: usize = 24;
    /// And a seed is certain below this.
    pub const CERTAIN_BELOW: f64 = 0.0001;

    fn search_world_seeds(&self, data: &DataStorage, dungeons: &[FeatureData]) {
        let host = &data.host;
        let mut seeds: Vec<i64> = self.structure_seeds().into_iter().collect();
        seeds.sort_unstable();
        if seeds.is_empty() {
            // Nothing fits all the structures: with one left out, the dungeons can tell which of the seeds is right.
            if let Some(seed) = self.leave_one_out(data, dungeons) {
                self.found(data, seed);
            }
            return;
        }
        if seeds.len() > Self::MOST_STRUCTURE_SEEDS {
            return;
        }
        let wrong = Self::expected_wrong(seeds.len(), dungeons);
        if wrong > Self::START_BELOW {
            if seeds.len() == 1 {
                self.tell_likely(data, seeds[0]);
            }
            return;
        }
        let mut fits = self.fitting(&seeds, dungeons, 0);
        // Some dungeons can be wrong (a spawner somebody moved, a room another one was built into). Each one left out makes
        // chance likelier, and as many may be as still rule it out, but never more than a quarter.
        let mut certain = wrong <= Self::CERTAIN_BELOW;
        let few = Self::enough(dungeons);
        let mut misses = 0;
        while fits.is_empty() && !self.should_terminate() {
            misses += 1;
            if misses > few.len() / 4 || Self::expected_wrong_but(seeds.len(), &few, misses) > Self::CERTAIN_BELOW {
                break;
            }
            fits = self.fitting(&seeds, &few, misses);
            certain = true;
        }
        if self.should_terminate() {
            return;
        }
        match fits.as_slice() {
            [] => {
                // A structure somebody built can leave only wrong seeds, so what the structures said is taken back first.
                if let Some(seed) = self.leave_one_out(data, dungeons) {
                    self.found(data, seed);
                    return;
                }
                if self.should_terminate() {
                    return;
                }
                // Once for each number of structures: every new dungeon starts this search again.
                let structures = Self::places(&data.base_data()).len();
                if std::mem::replace(&mut lock(&self.state).told_none, structures) != structures {
                    host.tell(if few.len() < Self::ENOUGH_DUNGEONS {
                        "No seed fits these dungeons and structures. One of them may have been changed by a player; keep exploring, or use /seedcracker data clear."
                    } else {
                        "None of the seeds left fits the dungeons. One of the structures may be wrong, or this server changes its seeds so they can't be worked out."
                    });
                }
            }
            [seed] => {
                let new = {
                    let mut s = lock(&self.state);
                    let new = !s.world_seeds.contains(seed) || certain;
                    s.world_seeds = HashSet::from([*seed]);
                    s.structure_seeds = HashSet::from([*seed & ((1 << 48) - 1)]);
                    s.confirmed = certain;
                    new
                };
                if certain {
                    self.found(data, *seed);
                } else if new {
                    host.print_seed("Probably the world seed: ${SEED} (one more dungeon will confirm it)", *seed);
                }
            }
            many => {
                lock(&self.state).world_seeds = many.iter().copied().collect();
                host.tell(&format!("{} seeds are still possible. One more dungeon should settle it.", many.len()));
            }
        }
    }

    /// The one seed is certain.
    fn found(&self, data: &DataStorage, seed: i64) {
        self.set_known(seed);
        data.host.print_seed("Found the world seed: ${SEED}", seed);
        data.host.world_seed_found(seed);
    }

    /// With this many structure seeds or fewer, a dungeon may be wrong as well as a structure: past it that takes too long.
    const FEW_STRUCTURE_SEEDS: usize = 1000;

    /// One of the structures may not be the world's own. Leaves out each in turn and asks the dungeons about every seed the
    /// others allow: a seed only comes out when it is the only one and chance is ruled out. Done once for each number of
    /// structures, as soon as there are dungeons enough to decide.
    fn leave_one_out(&self, data: &DataStorage, dungeons: &[FeatureData]) -> Option<i64> {
        let places = Self::places(&data.base_data());
        if lock(&self.state).left_out == places.len() {
            return None;
        }
        // The quickest first, as many as one search may take and the dungeons can go through.
        let mut rests: Vec<(Outlook, Vec<Place>)> = (0..places.len())
            .map(|i| {
                let rest: Vec<Place> = places.iter().enumerate().filter(|(n, _)| *n != i).map(|(_, p)| *p).collect();
                (Outlook::of(&rest), rest)
            })
            .filter(|(o, _)| o.is_ready())
            .collect();
        rests.sort_by(|a, b| a.0.work.total_cmp(&b.0.work));
        let (mut work, mut expected) = (0.0, 0.0);
        rests.retain(|(o, _)| {
            let take = work + o.work <= lift::MOST_WORK && expected + o.seeds <= lift::MOST_SEEDS;
            if take {
                work += o.work;
                expected += o.seeds;
            }
            take
        });
        if rests.is_empty() || Self::expected_wrong(expected.ceil().max(1.0) as usize, dungeons) > Self::CERTAIN_BELOW {
            return None;
        }
        data.host.tell("The structures and dungeons don't agree. Trying without each structure in turn.");
        let stop = || self.should_terminate();
        let mut seeds: Vec<i64> = rests.iter().flat_map(|(_, rest)| lift::search(rest, self.threads(), &stop)).map(|s| s as i64).collect();
        seeds.sort_unstable();
        seeds.dedup();
        if self.should_terminate() || Self::expected_wrong(seeds.len(), dungeons) > Self::CERTAIN_BELOW {
            return None;
        }
        lock(&self.state).left_out = places.len();
        let mut fits = self.fitting(&seeds, dungeons, 0);
        if seeds.len() <= Self::FEW_STRUCTURE_SEEDS {
            let few = Self::enough(dungeons);
            for misses in 1..=few.len() / 4 {
                if !fits.is_empty() || self.should_terminate() || Self::expected_wrong_but(seeds.len(), &few, misses) > Self::CERTAIN_BELOW {
                    break;
                }
                fits = self.fitting(&seeds, &few, misses);
            }
        }
        match fits.as_slice() {
            [seed] if !self.should_terminate() => {
                data.host.tell("One of the structures doesn't fit the others, so it was left out.");
                Some(*seed)
            }
            _ => None,
        }
    }

    /// Two dozen dungeons are enough to tell. With all of them a busy server could have more wrong ones than is worth trying.
    fn enough(dungeons: &[FeatureData]) -> Vec<FeatureData> {
        let mut few = dungeons.to_vec();
        few.sort_by_key(|d| !matches!(d.detail, Detail::Decorator(DecoratorDetail::DeepDungeon { .. })));
        few.truncate(Self::ENOUGH_DUNGEONS);
        few
    }

    /// The full seeds that fit all the dungeons but `misses` of them.
    pub fn fitting(&self, structure_seeds: &[i64], dungeons: &[FeatureData], misses: usize) -> Vec<i64> {
        let found: Mutex<Vec<i64>> = Mutex::default();
        let dungeons = &Dungeons::new(dungeons);
        let threads = self.threads().min(structure_seeds.len()).max(1);
        std::thread::scope(|scope| {
            for t in 0..threads {
                let found = &found;
                scope.spawn(move || {
                    super::scx_threads::lower_priority();
                    for seed in structure_seeds.iter().skip(t).step_by(threads) {
                        if self.should_terminate() {
                            return;
                        }
                        for first in (0..1i64 << 16).step_by(LANES) {
                            let worlds: [i64; LANES] = std::array::from_fn(|i| (first + i as i64) << 48 | seed);
                            // With some left out, no single dungeon can rule a seed out.
                            let mut left = if misses == 0 { dungeons.might_fit(&worlds) } else { (1 << LANES) - 1 };
                            while left != 0 {
                                let world = worlds[left.trailing_zeros() as usize];
                                left &= left - 1;
                                if dungeons.fit(world, misses) {
                                    lock(found).push(world);
                                }
                            }
                        }
                    }
                });
            }
        });
        let mut found = found.into_inner().unwrap_or_else(|e| e.into_inner());
        found.sort_unstable();
        found
    }

    /// The full seeds a structure seed most likely belongs to, for a world nobody typed a number for: the ones the game can
    /// draw at random, and the one a text gives (a 32-bit number, so its upper bits are all alike).
    pub fn likely_world_seeds(structure_seed: i64) -> Vec<i64> {
        let mut out = structure_seed::to_random_world_seeds(structure_seed);
        let extended = structure_seed << 16 >> 16;
        if i32::try_from(extended).is_ok() {
            out.push(extended);
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    fn tell_likely(&self, data: &DataStorage, structure_seed: i64) {
        {
            let mut s = lock(&self.state);
            if s.told_likely == Some(structure_seed) {
                return;
            }
            s.told_likely = Some(structure_seed);
        }
        data.host.tell("The structures agree on one candidate. A few dungeons will give the full seed.");
        for seed in Self::likely_world_seeds(structure_seed) {
            data.host.print_seed("Possible seed, not confirmed: ${SEED}", seed);
        }
    }

    fn poke_pillars(&self, data: &DataStorage) -> bool {
        let host = &data.host;
        let pillar = match lock(&data.pillar_data).clone() {
            Some(p) if lock(&self.state).pillar_seeds.is_none() => p,
            _ => return false,
        };
        lock(&self.state).pillar_seeds = Some(Vec::new());
        host.debug("Reading the End pillars...");
        let mut found = Vec::new();
        let mut pillar_seed = 0i32;
        while pillar_seed < 1 << 16 && !self.should_terminate() {
            if pillar.test(pillar_seed as i64) {
                host.debug(&format!("Pillar seed {pillar_seed}"));
                found.push(pillar_seed);
                lock(&self.state).pillar_seeds = Some(found.clone());
            }
            pillar_seed += 1;
        }
        if !found.is_empty() {
            host.tell("Read the End pillars: they give 16 of the 48 structure bits.");
        } else {
            host.tell("Nothing fits what was found, so something was read wrong. Use /seedcracker data clear and start again.");
        }
        true
    }

    /// The structures the search tests: all but the outpost, whose village check the library has wrong.
    fn search_cache(data: &DataStorage) -> Vec<FeatureData> {
        data.base_data().into_iter().filter(|e| matches!(&*e.feature, Feature::Structure(s) if s.class != StructureClass::PillagerOutpost)).collect()
    }

    /// The places the search from structures goes by. An outpost's place is as sure as any other's; only what the library
    /// says of the villages near it is not.
    pub fn places(data: &[FeatureData]) -> Vec<Place> {
        data.iter().filter_map(Place::of).collect()
    }

    /// What the structures left, said so that it does not sound like the answer.
    fn narrowed(n: usize) -> String {
        match n {
            1 => "Narrowed it down to 1 candidate. The dungeons will confirm it.".to_owned(),
            n => format!("Narrowed it down to {n} candidates. The dungeons will show which one is right."),
        }
    }

    fn poke_lifting(&self, data: &DataStorage) -> bool {
        let host = &data.host;
        let places = Self::places(&data.base_data());
        {
            let mut s = lock(&self.state);
            if !s.structure_seeds.is_empty() || s.last_lift == places.len() || !Outlook::of(&places).is_ready() {
                return false;
            }
            s.last_lift = places.len();
        }
        host.tell(&format!("Searching for the seed with {} structures. This can take a minute or two.", places.len()));
        let stop = || self.should_terminate();
        let mut seeds = lift::search(&places, self.threads(), &stop);
        if seeds.is_empty() {
            // One of them may be wrong (built by a player, or made by another version): try without each.
            let mut work = 0.0;
            for i in 0..places.len() {
                let mut rest = places.clone();
                rest.remove(i);
                let outlook = Outlook::of(&rest);
                work += outlook.work;
                // Few enough must be left for a fit to mean something.
                if outlook.seeds > 0.01 || work > lift::MOST_WORK || self.should_terminate() {
                    continue;
                }
                seeds.extend(lift::search(&rest, self.threads(), &stop));
            }
            if !seeds.is_empty() {
                host.tell("One of the structures doesn't fit the others, so it was left out.");
            }
        }
        if self.should_terminate() {
            return false;
        }
        let seeds: HashSet<i64> = seeds.into_iter().map(|s| s as i64).collect();
        let n = seeds.len();
        lock(&self.state).structure_seeds = seeds;
        if n > 0 {
            host.tell(&Self::narrowed(n));
        } else {
            host.tell("No seed fits these structures yet, so one of them was probably changed or made by another version. Keep exploring.");
        }
        n > 0
    }

    fn poke_structures(&self, data: &DataStorage) -> bool {
        let host = &data.host;
        let pillar_seeds = {
            let s = lock(&self.state);
            match &s.pillar_seeds {
                Some(p) if s.structure_seeds.is_empty() => p.clone(),
                _ => return false,
            }
        };
        if data.get_base_bits() < data.get_wanted_bits() {
            return false;
        }
        let cache = Self::search_cache(data);
        let inverse_lcg = LCG::JAVA.combine_steps(-2);
        let threads = self.threads();

        for pillar_seed in pillar_seeds {
            host.tell("Searching for the seed with the End pillars...");

            let progress = Mutex::new(ProgressListener::new());
            let total = 1i64 << 32;
            let step = (total + threads as i64 - 1) / threads as i64;
            std::thread::scope(|scope| {
                for t in 0..threads as i64 {
                    let (lower, upper) = (t * step, ((t + 1) * step).min(total));
                    let (cache, progress, inverse_lcg) = (&cache, &progress, &inverse_lcg);
                    scope.spawn(move || {
                        super::scx_threads::lower_priority();
                        let mut rand = ChunkRand::new();
                        // The percent of the whole one block of 2^27 is, at the 4 threads of the Java.
                        let percent = 100.0f32 / (total as f32 / (1u64 << 27) as f32);
                        let mut partial = lower;
                        while partial < upper && !self.should_terminate() {
                            if (partial & ((1 << 27) - 1)) == 0 {
                                lock(progress).add_percent(percent, true, host.as_ref());
                            }
                            let seed = Self::time_machine(inverse_lcg, partial, pillar_seed);
                            if cache.iter().all(|d| d.test_start(seed, &mut rand)) {
                                self.add_structure_seed(seed);
                            }
                            partial += 1;
                        }
                    });
                }
            });
            if self.should_terminate() {
                return false;
            }
            lock(&progress).add_percent(0.0, true, host.as_ref());
        }

        if !lock(&self.state).structure_seeds.is_empty() {
            host.tell(&Self::narrowed(self.structure_seeds().len()));
        } else {
            host.tell("Nothing fits what was found, so something was read wrong. Use /seedcracker data clear and start again.");
        }
        true
    }
}

impl Default for TimeMachine {
    fn default() -> Self {
        Self::new()
    }
}
