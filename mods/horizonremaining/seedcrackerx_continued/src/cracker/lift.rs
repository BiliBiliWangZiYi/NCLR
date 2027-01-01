//! From structures to structure seeds, with every kind of structure. The search of SeedCrackerX's TimeMachine starts from
//! temples and shipwrecks only; this one weighs all of them, picks the one that leaves the fewest seeds to go through, and
//! starts as soon as the finds say enough.
//!
//! A structure's place in its region is two draws of a generator seeded with the structure seed plus a constant. For a draw
//! below 24, 20 or 22 the remainder by 8, 4 or 2 depends on the lowest 20 bits of the seed only, so those are settled first.
//! The rest is found by going through the values the first draw of one structure (the base) can have had, not all seeds.
use super::scx_feature::{Detail, Feature, FeatureData, RegionShape, StructureClass};
use std::sync::Mutex;

const MULT: u64 = 0x5DEECE66D;
/// The inverse of `MULT` modulo 2^48.
const INV: u64 = 0xDFE05BCB1365;
const MASK: u64 = (1 << 48) - 1;
const LOW: u64 = (1 << 20) - 1;

/// More structure seeds than this are too many to go through with dungeons.
pub const MOST_SEEDS: f64 = 20_000.0;
/// The most values to go through in one search: a minute or two on two threads in the background.
pub const MOST_WORK: f64 = 6e10;

fn next(state: u64) -> u64 {
    state.wrapping_mul(MULT).wrapping_add(11) & MASK
}

#[derive(Clone, Copy, Debug)]
enum Rule {
    /// `nextInt(offset)` for x and for z.
    Uniform,
    /// The mean of two, for each.
    Triangular,
    /// One draw in a hundred.
    Treasure,
}

/// Where one structure is, as numbers.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    add: u64,
    offset: u64,
    x: u64,
    z: u64,
    rule: Rule,
}

impl Place {
    pub fn of(d: &FeatureData) -> Option<Place> {
        let (Feature::Structure(s), Detail::Region(r)) = (&*d.feature, &d.detail) else { return None };
        let rule = match s.class.shape() {
            _ if matches!(s.class, StructureClass::EndCity) => Rule::Triangular,
            RegionShape::Uniform => Rule::Uniform,
            RegionShape::Triangular => Rule::Triangular,
            RegionShape::Treasure => Rule::Treasure,
        };
        Some(Place { add: r.base_region_seed as u64, offset: s.get_offset().max(1) as u64, x: r.offset_x as u64, z: r.offset_z as u64, rule })
    }

    /// The part of all seeds that puts the structure there.
    fn chance(&self) -> f64 {
        let n = self.offset as f64;
        match self.rule {
            Rule::Uniform => 1.0 / (n * n),
            Rule::Treasure => 0.01,
            Rule::Triangular => {
                let ways = |v: u64| (0..self.offset).flat_map(|a| (0..self.offset).map(move |b| (a + b) / 2)).filter(|m| *m == v).count() as f64 / (n * n);
                (ways(self.x) * ways(self.z)).max(1e-6)
            }
        }
    }

    /// The power of two that the lowest bits settle the draws by: 8, 4, 2 or 1.
    fn even(&self) -> u64 {
        match self.rule {
            Rule::Uniform => (self.offset & self.offset.wrapping_neg()).min(8),
            _ => 1,
        }
    }

    /// The step between the values the first draw can have, once its lowest three bits are known.
    fn step(&self) -> u64 {
        self.offset * 8 / self.even()
    }

    fn start(&self, seed: u64) -> u64 {
        (seed.wrapping_add(self.add) ^ MULT) & MASK
    }

    /// Whether the lowest 20 bits can belong to a seed that puts it there.
    fn fits_low(&self, low: u64) -> bool {
        let even = self.even();
        if even == 1 {
            return true;
        }
        let a = next(self.start(low));
        (a >> 17) % even == self.x % even && (next(a) >> 17) % even == self.z % even
    }

    #[inline]
    pub fn fits(&self, seed: u64) -> bool {
        let a = next(self.start(seed));
        match self.rule {
            Rule::Uniform => (a >> 17) % self.offset == self.x && (next(a) >> 17) % self.offset == self.z,
            Rule::Treasure => (((a >> 24) as f32) * (1.0 / (1u32 << 24) as f32)) < 0.01,
            Rule::Triangular => {
                let b = next(a);
                if ((a >> 17) % self.offset + (b >> 17) % self.offset) / 2 != self.x {
                    return false;
                }
                let c = next(b);
                ((c >> 17) % self.offset + (next(c) >> 17) % self.offset) / 2 == self.z
            }
        }
    }
}

/// `v % n == r` for an `n` whose power of two was settled before: only its odd part is left, 3, 5 or 11, and for that one
/// multiplication does what a division would.
#[derive(Clone, Copy)]
struct Odd {
    inverse: u32,
    most: u32,
    shift: u32,
}

impl Odd {
    fn new(n: u64, r: u64) -> Odd {
        let d = (n >> n.trailing_zeros()) as u32;
        // Newton's steps: the inverse of an odd number modulo 2^32.
        let inverse = (0..5).fold(d, |i, _| i.wrapping_mul(2u32.wrapping_sub(d.wrapping_mul(i))));
        Odd { inverse, most: u32::MAX / d, shift: d - r as u32 % d }
    }

    /// For `v` below 2^31, so the sum does not overflow.
    #[inline(always)]
    fn fits(self, v: u32) -> bool {
        (v + self.shift).wrapping_mul(self.inverse) <= self.most
    }
}

/// A place made ready for the inner loop, where the lowest bits are known to fit.
struct Quick {
    place: Place,
    /// For `Uniform` below 32: the draws for x and z.
    odd: Option<(Odd, Odd)>,
}

impl Quick {
    fn new(place: Place) -> Quick {
        let odd = (matches!(place.rule, Rule::Uniform) && place.offset == (place.offset >> place.offset.trailing_zeros()) * place.even()).then(|| (Odd::new(place.offset, place.x), Odd::new(place.offset, place.z)));
        Quick { place, odd }
    }

    #[inline(always)]
    fn fits(&self, seed: u64) -> bool {
        let Some((x, z)) = self.odd else { return self.place.fits(seed) };
        let a = next(self.place.start(seed));
        x.fits((a >> 17) as u32) & z.fits((next(a) >> 17) as u32)
    }
}

/// What a search with these structures would be like, before doing it.
#[derive(Clone, Copy, Debug)]
pub struct Outlook {
    /// How many structure seeds are expected to be left.
    pub seeds: f64,
    /// How many values there are to go through.
    pub work: f64,
}

impl Outlook {
    pub fn of(places: &[Place]) -> Outlook {
        let seeds = places.iter().fold((1u64 << 48) as f64, |n, p| n * p.chance());
        let low = places.iter().fold((1u64 << 20) as f64, |n, p| n / (p.even() * p.even()) as f64).max(1.0);
        let work = base(places).map_or(f64::INFINITY, |b| low * (1u64 << 31) as f64 / places[b].step() as f64);
        Outlook { seeds, work }
    }

    pub fn is_ready(&self) -> bool {
        self.seeds <= MOST_SEEDS && self.work <= MOST_WORK
    }
}

fn base(places: &[Place]) -> Option<usize> {
    (0..places.len()).filter(|i| places[*i].even() > 1).max_by_key(|i| places[*i].step())
}

/// How many values the inner loop takes at a time. They fit in the fastest cache.
const BATCH: usize = 1024;

/// All structure seeds that put every structure where it is.
pub fn search(places: &[Place], threads: usize, stop: &(dyn Fn() -> bool + Sync)) -> Vec<u64> {
    let Some(b) = base(places) else { return Vec::new() };
    let first = places[b];
    let mut others: Vec<Place> = places.iter().enumerate().filter(|(i, _)| *i != b).map(|(_, p)| *p).collect();
    others.sort_by(|a, b| a.chance().total_cmp(&b.chance()));
    let lows: Vec<u64> = (0..=LOW).filter(|l| places.iter().all(|p| p.fits_low(*l))).collect();
    let others: Vec<Quick> = others.into_iter().map(Quick::new).collect();
    let first_z = Quick::new(first).odd.map(|o| o.1);
    let step = first.step();
    let found: Mutex<Vec<u64>> = Mutex::default();
    // The work is cut in pieces of one low part and a sixteenth of its values, so the threads end together.
    const PIECES: u64 = 16;
    let turn = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            let (found, others, lows, turn) = (&found, &others[..], &lows, &turn);
            scope.spawn(move || {
                super::scx_threads::lower_priority();
                loop {
                    let n = turn.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(low) = lows.get(n / PIECES as usize) else { return };
                    if stop() {
                        return;
                    }
                    // The state after the first draw: its lowest 20 bits follow from the seed's.
                    let known = next(first.start(*low)) & LOW;
                    let Some(at) = (0..step).find(|v| v % 8 == known >> 17 && v % first.offset == first.x) else { continue };
                    let (tail, count) = (known & 0x1_FFFF, ((1u64 << 31) - at).div_ceil(step));
                    let piece = n as u64 % PIECES;
                    let (from, to) = (count * piece / PIECES, count * (piece + 1) / PIECES);
                    // From one value to the next both draws move on by a fixed amount.
                    let (by, mut a) = (step << 17, (at + from * step) << 17 | tail);
                    let (next_by, mut b) = (by.wrapping_mul(MULT), next(a));
                    let mut left = to - from;
                    // In batches: every value is written down and only counted when it fits, so there is no branch to guess wrong.
                    let mut kept = [0u64; BATCH];
                    while left > 0 {
                        let now = left.min(BATCH as u64);
                        left -= now;
                        let mut n = 0;
                        for _ in 0..now {
                            let v = ((b & MASK) >> 17) as u32;
                            kept[n] = a;
                            n += usize::from(match first_z {
                                Some(z) => z.fits(v),
                                None => u64::from(v) % first.offset == first.z,
                            });
                            a += by;
                            b = b.wrapping_add(next_by);
                        }
                        for k in kept.iter_mut().take(n) {
                            *k = ((k.wrapping_sub(11).wrapping_mul(INV) & MASK) ^ MULT).wrapping_sub(first.add) & MASK;
                        }
                        for p in others {
                            let mut m = 0;
                            for i in 0..n {
                                let seed = kept[i];
                                kept[m] = seed;
                                m += usize::from(p.fits(seed));
                            }
                            n = m;
                        }
                        if n > 0 {
                            found.lock().unwrap_or_else(|e| e.into_inner()).extend(&kept[..n]);
                        }
                    }
                }
            });
        }
    });
    let mut out = found.into_inner().unwrap_or_else(|e| e.into_inner());
    out.sort_unstable();
    out
}
