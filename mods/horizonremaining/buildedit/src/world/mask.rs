//! Sets of blocks: 4096 bits per 16x16x16 section, sections shared until changed.
use super::{Bounds, P, S, block_at, index_in, section_of};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// The blocks of one section, bit `y << 8 | z << 4 | x`.
#[derive(Clone, PartialEq, Eq)]
pub struct Mask(pub [u64; 64]);

impl Mask {
    pub const EMPTY: Mask = Mask([0; 64]);
    pub const FULL: Mask = Mask([!0; 64]);
    pub fn get(&self, i: usize) -> bool {
        self.0[i >> 6] >> (i & 63) & 1 != 0
    }
    pub fn set(&mut self, i: usize, on: bool) {
        let bit = 1 << (i & 63);
        if on { self.0[i >> 6] |= bit } else { self.0[i >> 6] &= !bit }
    }
    pub fn count(&self) -> u32 {
        self.0.iter().map(|w| w.count_ones()).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|&w| w == 0)
    }
    pub fn is_full(&self) -> bool {
        self.0.iter().all(|&w| w == !0)
    }
    /// The 16 blocks of a row along x, bit 0 at x 0.
    pub fn row(&self, y: usize, z: usize) -> u16 {
        (self.0[y << 2 | z >> 2] >> ((z & 3) << 4)) as u16
    }
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().enumerate().flat_map(|(n, &w)| {
            std::iter::successors((w != 0).then_some(w), |w| Some(w & (w - 1)).filter(|&w| w != 0)).map(move |w| n << 6 | w.trailing_zeros() as usize)
        })
    }
    /// The part of `b` in section `s`.
    pub fn of_box(s: S, b: &Bounds) -> Self {
        let lo: [i32; 3] = std::array::from_fn(|i| (b.min[i] - s[i] * 16).max(0));
        let hi: [i32; 3] = std::array::from_fn(|i| (b.max[i] - s[i] * 16).min(15));
        let mut m = Self::EMPTY;
        if (0..3).any(|i| lo[i] > hi[i]) {
            return m;
        }
        let row = ((1u32 << (hi[0] + 1)) - (1u32 << lo[0])) as u64;
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                m.0[(y << 2 | z >> 2) as usize] |= row << ((z & 3) << 4);
            }
        }
        m
    }
}

/// How a new part joins a selection.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Join {
    Replace,
    #[default]
    Add,
    Subtract,
    Intersect,
}

/// Any set of blocks. Cloning copies only the table: sections are shared.
#[derive(Clone, Default)]
pub struct Selection {
    sections: HashMap<S, Arc<Mask>>,
    /// Goes up with every change; what is built from a selection compares it.
    pub revision: u64,
    /// Count and bounds, once asked for: windows show both every frame.
    known: OnceLock<(u64, Option<Bounds>)>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }
    fn changed(&mut self) {
        self.revision += 1;
        self.known = OnceLock::new();
    }
    pub fn count(&self) -> u64 {
        self.known().0
    }
    fn known(&self) -> &(u64, Option<Bounds>) {
        self.known.get_or_init(|| (self.sections.values().map(|m| u64::from(m.count())).sum(), self.measure()))
    }
    pub fn contains(&self, p: P) -> bool {
        self.sections.get(&section_of(p)).is_some_and(|m| m.get(index_in(p)))
    }
    pub fn section(&self, s: S) -> Option<&Arc<Mask>> {
        self.sections.get(&s)
    }
    pub fn sections(&self) -> impl Iterator<Item = (S, &Arc<Mask>)> {
        self.sections.iter().map(|(s, m)| (*s, m))
    }
    pub fn clear(&mut self) {
        self.sections.clear();
        self.changed();
    }
    /// Sets one section's blocks; an empty one goes.
    pub fn put(&mut self, s: S, m: Mask) {
        if m.is_empty() {
            self.sections.remove(&s);
        } else {
            self.sections.insert(s, Arc::new(m));
        }
        self.changed();
    }
    pub fn insert(&mut self, p: P) {
        Arc::make_mut(self.sections.entry(section_of(p)).or_insert_with(|| Arc::new(Mask::EMPTY))).set(index_in(p), true);
        self.changed();
    }
    pub fn of_box(b: Bounds) -> Self {
        let (lo, hi) = (section_of(b.min), section_of(b.max));
        let full = Arc::new(Mask::FULL);
        let mut out = Self::default();
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                for x in lo[0]..=hi[0] {
                    let m = Mask::of_box([x, y, z], &b);
                    out.sections.insert([x, y, z], if m.is_full() { full.clone() } else { Arc::new(m) });
                }
            }
        }
        out.revision = 1;
        out
    }
    pub fn join(&mut self, other: Selection, how: Join) {
        match how {
            Join::Replace => self.sections = other.sections,
            Join::Add => {
                for (s, m) in other.sections {
                    match self.sections.entry(s) {
                        std::collections::hash_map::Entry::Vacant(e) => {
                            e.insert(m);
                        }
                        std::collections::hash_map::Entry::Occupied(mut e) => {
                            let mine = Arc::make_mut(e.get_mut());
                            mine.0.iter_mut().zip(&m.0).for_each(|(a, b)| *a |= b);
                        }
                    }
                }
            }
            Join::Subtract => {
                for (s, m) in other.sections {
                    if let Some(mine) = self.sections.get_mut(&s) {
                        let mine = Arc::make_mut(mine);
                        mine.0.iter_mut().zip(&m.0).for_each(|(a, b)| *a &= !b);
                    }
                }
                self.sections.retain(|_, m| !m.is_empty());
            }
            Join::Intersect => {
                self.sections.retain(|s, mine| {
                    let Some(m) = other.sections.get(s) else { return false };
                    let mine = Arc::make_mut(mine);
                    mine.0.iter_mut().zip(&m.0).for_each(|(a, b)| *a &= b);
                    !mine.is_empty()
                });
            }
        }
        self.changed();
    }
    /// The smallest box round the blocks.
    pub fn bounds(&self) -> Option<Bounds> {
        self.known().1
    }
    fn measure(&self) -> Option<Bounds> {
        self.sections.iter().fold(None, |all: Option<Bounds>, (s, m)| {
            let part = if m.is_full() {
                Bounds { min: block_at(*s, 0), max: block_at(*s, 4095) }
            } else {
                m.iter().map(|i| block_at(*s, i)).fold(None, |b: Option<Bounds>, p| Some(b.map_or(Bounds::of(p, p), |b| b.union(&Bounds::of(p, p)))))?
            };
            Some(all.map_or(part, |a| a.union(&part)))
        })
    }
    pub fn heap_bytes(&self) -> usize {
        self.sections.len() * (std::mem::size_of::<Mask>() + 40)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn size_and_bounds_follow_every_change() {
        let b = Bounds::of([-3, 60, 2], [40, 70, 30]);
        let mut s = Selection::of_box(b);
        assert_eq!((s.count(), s.bounds()), (b.volume(), Some(b)));
        s.insert([90, 65, 5]);
        assert_eq!((s.count(), s.bounds().unwrap().max), (b.volume() + 1, [90, 70, 30]));
        s.join(Selection::of_box(Bounds::of([41, 0, 0], [99, 99, 99])), Join::Subtract);
        assert_eq!((s.count(), s.bounds()), (b.volume(), Some(b)));
        let copy = s.clone();
        s.put([0, 4, 0], Mask::EMPTY);
        assert!(s.count() < copy.count() && copy.bounds() == Some(b));
        s.clear();
        assert_eq!((s.count(), s.bounds()), (0, None));
    }
    #[test]
    fn boxes_have_a_largest_size() {
        let large = |a, b| Bounds::of(a, b).too_large();
        assert!(!large([-500, -64, -500], [500, 319, 500]) && !large([0; 3], [0; 3]));
        assert!(large([0, 0, 0], [30_000_000, 300, 30_000_000]) && large([i32::MIN; 3], [i32::MAX; 3]));
    }
    #[test]
    fn a_box_holds_exactly_its_blocks() {
        let b = Bounds::of([-20, 3, 7], [5, 40, 18]);
        let s = Selection::of_box(b);
        assert_eq!(s.count(), b.volume());
        assert_eq!(s.bounds(), Some(b));
        assert!(s.contains([-20, 3, 7]) && !s.contains([-21, 3, 7]) && !s.contains([6, 40, 18]));
    }
    #[test]
    fn joins_are_set_operations() {
        let (a, b) = (Bounds::of([0, 0, 0], [19, 19, 19]), Bounds::of([10, 10, 10], [29, 29, 29]));
        let joined = |how| {
            let mut s = Selection::of_box(a);
            s.join(Selection::of_box(b), how);
            s.count()
        };
        assert_eq!([Join::Replace, Join::Add, Join::Subtract, Join::Intersect].map(joined), [8000, 15000, 7000, 1000]);
    }
}
