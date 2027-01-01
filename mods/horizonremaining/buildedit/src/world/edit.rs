//! What an operation writes: blocks per section, block entity data and biomes. Applying an
//! [`Edit`] gives the edit that puts the old blocks back, so undo and redo are the same call.
use super::mask::{Mask, Selection};
use super::{P, S, block_at, index_in, section_of};
use std::collections::HashMap;
use std::io::{Read, Write};

/// The states of a section's blocks; only the masked ones mean something.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Cells {
    One(u32),
    /// Palette indices of `bits` (1, 2, 4, 8, 16) each, in section order.
    Packed { palette: Vec<u32>, bits: u8, words: Vec<u64> },
}
impl Cells {
    pub fn pack(states: &[u32; 4096], mask: &Mask) -> Self {
        let mut palette: Vec<u32> = Vec::new();
        let mut at = Box::new([0u16; 4096]);
        let mut last = (u32::MAX, 0u16);
        for i in mask.iter() {
            let s = states[i];
            if last.0 != s || palette.is_empty() {
                let n = palette.iter().position(|&p| p == s).unwrap_or_else(|| {
                    palette.push(s);
                    palette.len() - 1
                });
                last = (s, n as u16);
            }
            at[i] = last.1;
        }
        if palette.len() < 2 {
            return Cells::One(palette.first().copied().unwrap_or(0));
        }
        let bits = [1u8, 2, 4, 8, 16].into_iter().find(|b| palette.len() <= 1 << b).unwrap_or(16);
        let per = 64 / usize::from(bits);
        let words = at.chunks(per).map(|c| c.iter().enumerate().fold(0u64, |w, (i, &v)| w | u64::from(v) << (i * usize::from(bits)))).collect();
        Cells::Packed { palette, bits, words }
    }
    pub fn get(&self, i: usize) -> u32 {
        match self {
            Cells::One(s) => *s,
            Cells::Packed { palette, bits, words } => {
                let per = 64 / usize::from(*bits);
                palette[(words[i / per] >> (i % per * usize::from(*bits)) & ((1u64 << bits) - 1)) as usize]
            }
        }
    }
    /// Every state that may be in it.
    pub fn palette(&self) -> &[u32] {
        match self {
            Cells::One(s) => std::slice::from_ref(s),
            Cells::Packed { palette, .. } => palette,
        }
    }
    pub fn heap_bytes(&self) -> usize {
        match self {
            Cells::One(_) => 0,
            Cells::Packed { palette, words, .. } => palette.len() * 4 + words.len() * 8,
        }
    }
}

#[derive(Clone)]
pub struct SectionEdit {
    pub at: S,
    pub mask: Mask,
    pub states: Cells,
}

/// Biomes of a section's 4x4x4 cells (`y << 4 | z << 2 | x`), by the world's own numbers
/// ([`crate::api::Client::biomes`] has their names). [`Edit::set_biomes`] makes them from a selection.
#[derive(Clone, PartialEq, Debug)]
pub struct BiomeEdit {
    pub at: S,
    pub mask: u64,
    pub ids: Box<[u16; 64]>,
    /// What an undo brings back where a cell held more than one biome: one for each block, in the
    /// order of the section's blocks. Since 26.4 the game keeps them so. Counts for the cells of `mask`.
    pub fine: Option<Box<[u16; 4096]>>,
}
impl BiomeEdit {
    /// The cell a block of a section is in.
    pub fn cell(i: usize) -> usize {
        (i >> 10) << 4 | (i >> 6 & 3) << 2 | (i >> 2 & 3)
    }
}

/// A block entity's whole data as binary NBT, for the block an edit leaves at `pos`.
#[derive(Clone, PartialEq, Eq)]
pub struct Tile {
    pub pos: P,
    pub nbt: Vec<u8>,
}

/// An entity that comes or goes with an edit. The inverse of one is the other.
#[derive(Clone, PartialEq, Debug)]
pub enum EntityEdit {
    /// `nbt`: its whole data as binary NBT (network form) with `id`; without a `UUID` it gets a new one.
    Add { at: [f64; 3], nbt: Vec<u8> },
    Remove { at: [f64; 3], uuid: u128 },
}

#[derive(Clone, Default)]
pub struct Edit {
    pub name: String,
    pub sections: Vec<SectionEdit>,
    pub tiles: Vec<Tile>,
    pub biomes: Vec<BiomeEdit>,
    pub entities: Vec<EntityEdit>,
}
impl Edit {
    pub fn fill(name: &str, at: &Selection, state: u32) -> Self {
        let mut sections: Vec<SectionEdit> = at.sections().map(|(s, m)| SectionEdit { at: s, mask: (**m).clone(), states: Cells::One(state) }).collect();
        // Whole columns together: a chunk is copied and marked once.
        sections.sort_unstable_by_key(|s| (s.at[0], s.at[2], s.at[1]));
        Self { name: name.into(), sections, ..Default::default() }
    }
    /// The same edit `by` blocks further.
    pub fn moved(&self, by: P) -> Self {
        let mut out = Builder::default();
        if by.iter().all(|v| v & 15 == 0) {
            let s = section_of(by);
            let mut same = self.clone();
            same.sections.iter_mut().for_each(|e| e.at = std::array::from_fn(|i| e.at[i] + s[i]));
            same.biomes.iter_mut().for_each(|e| e.at = std::array::from_fn(|i| e.at[i] + s[i]));
            same.entities.iter_mut().for_each(|e| e.shift(by));
            same.tiles.iter_mut().for_each(|t| t.pos = std::array::from_fn(|i| t.pos[i] + by[i]));
            return same;
        }
        for s in &self.sections {
            for i in s.mask.iter() {
                let p = block_at(s.at, i);
                out.set(std::array::from_fn(|k| p[k] + by[k]), s.states.get(i));
            }
        }
        let mut out = out.finish(&self.name);
        out.tiles = self.tiles.iter().map(|t| Tile { pos: std::array::from_fn(|i| t.pos[i] + by[i]), nbt: t.nbt.clone() }).collect();
        out.entities = self.entities.clone();
        out.entities.iter_mut().for_each(|e| e.shift(by));
        out
    }
    /// One biome for every cell with a block of `at` in it.
    pub fn set_biomes(name: &str, at: &Selection, biome: u16) -> Self {
        let mut biomes: Vec<BiomeEdit> = at
            .sections()
            .map(|(s, m)| {
                let mask = if m.is_full() { !0 } else { m.iter().fold(0u64, |all, i| all | 1 << BiomeEdit::cell(i)) };
                BiomeEdit { at: s, mask, ids: Box::new([biome; 64]), fine: None }
            })
            .collect();
        biomes.sort_unstable_by_key(|b| (b.at[0], b.at[2], b.at[1]));
        Self { name: name.into(), biomes, ..Default::default() }
    }
    /// The part of this edit whose blocks or data are not as in `now`, which has the same blocks.
    pub fn differing(&self, now: &Edit) -> Edit {
        let data = |e: &Edit| e.tiles.iter().map(|t| (t.pos, t.nbt.clone())).collect::<HashMap<P, Vec<u8>>>();
        let (old, new) = (data(self), data(now));
        let mut out = Builder::default();
        for (a, b) in self.sections.iter().filter_map(|a| Some((a, now.sections.iter().find(|b| b.at == a.at)?))) {
            for i in a.mask.iter() {
                let p = block_at(a.at, i);
                if a.states.get(i) != b.states.get(i) || old.get(&p) != new.get(&p) {
                    out.set(p, a.states.get(i));
                }
            }
        }
        let tiles = old.into_iter().filter(|(p, _)| out.get(*p).is_some()).map(|(pos, nbt)| Tile { pos, nbt }).collect();
        Edit { tiles, ..out.finish(&self.name) }
    }
    pub fn blocks(&self) -> u64 {
        self.sections.iter().map(|s| u64::from(s.mask.count())).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty() && self.tiles.is_empty() && self.biomes.is_empty() && self.entities.is_empty()
    }
    /// The middle of all it touches; to the block for edits of a few sections.
    pub fn middle(&self) -> Option<[f64; 3]> {
        if self.biomes.is_empty() && self.entities.is_empty() && (1..=64).contains(&self.sections.len()) {
            let (mut min, mut max) = ([i32::MAX; 3], [i32::MIN; 3]);
            let blocks = self.sections.iter().flat_map(|s| s.mask.iter().map(|i| super::block_at(s.at, i)));
            for p in blocks.chain(self.tiles.iter().map(|t| t.pos)) {
                (min, max) = (std::array::from_fn(|i| min[i].min(p[i])), std::array::from_fn(|i| max[i].max(p[i])));
            }
            if min[0] <= max[0] {
                return Some(std::array::from_fn(|i| f64::from(min[i] + max[i] + 1) / 2.0));
            }
        }
        let sections = self.sections.iter().map(|s| s.at).chain(self.biomes.iter().map(|b| b.at));
        let blocks = self.tiles.iter().map(|t| section_of(t.pos)).chain(self.entities.iter().map(|e| e.at().map(|v| v.floor() as i32 >> 4)));
        let all = sections.chain(blocks).fold(None, |all: Option<super::Bounds>, s| Some(all.map_or(super::Bounds::of(s, s), |a| a.union(&super::Bounds::of(s, s)))))?;
        Some(std::array::from_fn(|i| f64::from(all.min[i] + all.max[i] + 1) * 8.0))
    }
    pub fn heap_bytes(&self) -> usize {
        self.sections.iter().map(|s| std::mem::size_of::<SectionEdit>() + s.states.heap_bytes()).sum::<usize>()
            + self.tiles.iter().map(|t| t.nbt.len() + 40).sum::<usize>()
            + self.biomes.iter().map(|b| 160 + if b.fine.is_some() { 8192 } else { 0 }).sum::<usize>()
            + self.entities.iter().map(|e| 64 + if let EntityEdit::Add { nbt, .. } = e { nbt.len() } else { 0 }).sum::<usize>()
    }
    /// For the history on disk: read back by [`Edit::read`] of the same version only.
    pub fn write(&self, out: &mut impl Write) -> std::io::Result<()> {
        fn ints(out: &mut impl Write, v: &[i32]) -> std::io::Result<()> {
            v.iter().try_for_each(|v| out.write_all(&v.to_le_bytes()))
        }
        fn bytes(out: &mut impl Write, v: &[u8]) -> std::io::Result<()> {
            out.write_all(&(v.len() as u32).to_le_bytes())?;
            out.write_all(v)
        }
        bytes(out, self.name.as_bytes())?;
        ints(out, &[self.sections.len() as i32, self.tiles.len() as i32, self.biomes.len() as i32, self.entities.len() as i32])?;
        for s in &self.sections {
            ints(out, &s.at)?;
            s.mask.0.iter().try_for_each(|w| out.write_all(&w.to_le_bytes()))?;
            match &s.states {
                Cells::One(v) => ints(out, &[0, *v as i32])?,
                Cells::Packed { palette, bits, words } => {
                    ints(out, &[i32::from(*bits), palette.len() as i32])?;
                    palette.iter().try_for_each(|v| out.write_all(&v.to_le_bytes()))?;
                    words.iter().try_for_each(|v| out.write_all(&v.to_le_bytes()))?;
                }
            }
        }
        for t in &self.tiles {
            ints(out, &t.pos)?;
            bytes(out, &t.nbt)?;
        }
        for b in &self.biomes {
            ints(out, &b.at)?;
            out.write_all(&b.mask.to_le_bytes())?;
            b.ids.iter().try_for_each(|v| out.write_all(&v.to_le_bytes()))?;
            ints(out, &[i32::from(b.fine.is_some())])?;
            b.fine.iter().flat_map(|f| f.iter()).try_for_each(|v| out.write_all(&v.to_le_bytes()))?;
        }
        for e in &self.entities {
            let (at, uuid, nbt): (_, _, &[u8]) = match e {
                EntityEdit::Add { at, nbt } => (at, 0, nbt),
                EntityEdit::Remove { at, uuid } => (at, *uuid, &[]),
            };
            at.iter().try_for_each(|v| out.write_all(&v.to_le_bytes()))?;
            out.write_all(&uuid.to_le_bytes())?;
            bytes(out, nbt)?;
        }
        Ok(())
    }
    pub fn read(from: &mut impl Read) -> std::io::Result<Self> {
        fn n<const N: usize>(from: &mut impl Read) -> std::io::Result<[u8; N]> {
            let mut b = [0; N];
            from.read_exact(&mut b)?;
            Ok(b)
        }
        fn int(from: &mut impl Read) -> std::io::Result<i32> {
            Ok(i32::from_le_bytes(n(from)?))
        }
        fn at(from: &mut impl Read) -> std::io::Result<[i32; 3]> {
            Ok([int(from)?, int(from)?, int(from)?])
        }
        fn bytes(from: &mut impl Read) -> std::io::Result<Vec<u8>> {
            let mut b = vec![0; int(from)? as u32 as usize];
            from.read_exact(&mut b)?;
            Ok(b)
        }
        let mut out = Self { name: String::from_utf8_lossy(&bytes(from)?).into_owned(), ..Default::default() };
        let [sections, tiles, biomes, entities] = [int(from)?, int(from)?, int(from)?, int(from)?];
        for _ in 0..sections {
            let at = at(from)?;
            let mut mask = Mask::EMPTY;
            for w in &mut mask.0 {
                *w = u64::from_le_bytes(n(from)?);
            }
            let (bits, count) = (int(from)? as u8, int(from)? as u32);
            let states = if bits == 0 {
                Cells::One(count)
            } else {
                let palette = (0..count).map(|_| Ok(u32::from_le_bytes(n(from)?))).collect::<std::io::Result<_>>()?;
                let words = (0..64 * usize::from(bits)).map(|_| Ok(u64::from_le_bytes(n(from)?))).collect::<std::io::Result<_>>()?;
                Cells::Packed { palette, bits, words }
            };
            out.sections.push(SectionEdit { at, mask, states });
        }
        for _ in 0..tiles {
            out.tiles.push(Tile { pos: at(from)?, nbt: bytes(from)? });
        }
        for _ in 0..biomes {
            let (at, mask) = (at(from)?, u64::from_le_bytes(n(from)?));
            let mut ids = Box::new([0; 64]);
            for v in ids.iter_mut() {
                *v = u16::from_le_bytes(n(from)?);
            }
            let mut fine = (int(from)? != 0).then(|| Box::new([0; 4096]));
            for v in fine.iter_mut().flat_map(|f| f.iter_mut()) {
                *v = u16::from_le_bytes(n(from)?);
            }
            out.biomes.push(BiomeEdit { at, mask, ids, fine });
        }
        for _ in 0..entities {
            let at = [f64::from_le_bytes(n(from)?), f64::from_le_bytes(n(from)?), f64::from_le_bytes(n(from)?)];
            let (uuid, nbt) = (u128::from_le_bytes(n(from)?), bytes(from)?);
            out.entities.push(if nbt.is_empty() { EntityEdit::Remove { at, uuid } } else { EntityEdit::Add { at, nbt } });
        }
        Ok(out)
    }
}
impl EntityEdit {
    pub fn at(&self) -> [f64; 3] {
        match self {
            EntityEdit::Add { at, .. } | EntityEdit::Remove { at, .. } => *at,
        }
    }
    fn shift(&mut self, by: P) {
        let (EntityEdit::Add { at, .. } | EntityEdit::Remove { at, .. }) = self;
        (0..3).for_each(|i| at[i] += f64::from(by[i]));
    }
}

/// Collects single blocks into an edit; the last state set for a block counts.
#[derive(Default)]
pub struct Builder {
    sections: HashMap<S, Box<(Mask, [u32; 4096])>>,
}
impl Builder {
    pub fn set(&mut self, p: P, state: u32) {
        let s = self.sections.entry(section_of(p)).or_insert_with(|| Box::new((Mask::EMPTY, [0; 4096])));
        let i = index_in(p);
        s.0.set(i, true);
        s.1[i] = state;
    }
    pub fn get(&self, p: P) -> Option<u32> {
        let s = self.sections.get(&section_of(p))?;
        s.0.get(index_in(p)).then(|| s.1[index_in(p)])
    }
    pub fn finish(self, name: &str) -> Edit {
        let mut sections: Vec<SectionEdit> = self.sections.into_iter().map(|(at, s)| SectionEdit { at, states: Cells::pack(&s.1, &s.0), mask: s.0 }).collect();
        sections.sort_unstable_by_key(|s| (s.at[0], s.at[2], s.at[1]));
        Edit { name: name.into(), sections, ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn moving_keeps_blocks_and_their_states() {
        let mut b = Builder::default();
        (0..40).for_each(|i| b.set([i - 20, i, 3 * i], i as u32 + 1));
        for by in [[16, -32, 48], [5, -7, 100]] {
            let e = b_clone(&b).finish("a").moved(by);
            assert_eq!(e.blocks(), 40);
            for s in &e.sections {
                for i in s.mask.iter() {
                    let p = block_at(s.at, i);
                    assert_eq!(s.states.get(i) as i32, p[1] - by[1] + 1);
                }
            }
        }
    }
    #[test]
    fn an_edit_comes_back_from_disk_the_same() {
        let mut b = Builder::default();
        (0..3000).for_each(|i| b.set([i % 40, i / 40, i % 7], (i * 31 % 90) as u32));
        b.set([100, 5, 5], 7);
        let mut e = b.finish("Name");
        e.tiles.push(Tile { pos: [1, 2, -3], nbt: vec![1, 2, 3] });
        e.biomes = Edit::set_biomes("", &Selection::of_box(super::super::Bounds::of([-9, 0, 3], [30, 20, 9])), 5).biomes;
        e.biomes[1].fine = Some(Box::new(std::array::from_fn(|i| i as u16)));
        e.entities = vec![EntityEdit::Add { at: [0.5, 1.0, -2.5], nbt: vec![9; 40] }, EntityEdit::Remove { at: [1.0; 3], uuid: 1 << 100 }];
        let mut bytes = Vec::new();
        e.write(&mut bytes).unwrap();
        let r = Edit::read(&mut &bytes[..]).unwrap();
        assert_eq!((&r.name, &r.biomes, &r.entities), (&e.name, &e.biomes, &e.entities));
        assert!(r.tiles == e.tiles && r.sections.iter().zip(&e.sections).all(|(a, b)| a.at == b.at && a.mask == b.mask && a.states == b.states));
        assert_eq!(r.sections.len(), e.sections.len());
    }
    fn b_clone(b: &Builder) -> Builder {
        Builder { sections: b.sections.iter().map(|(k, v)| (*k, v.clone())).collect() }
    }
    use super::*;
    #[test]
    fn packing_keeps_every_masked_state() {
        for kinds in [1u32, 2, 3, 17, 300, 4096] {
            let states: Box<[u32; 4096]> = Box::new(std::array::from_fn(|i| (i as u32 * 7919) % kinds + 5));
            let c = Cells::pack(&states, &Mask::FULL);
            assert!((0..4096).all(|i| c.get(i) == states[i]), "{kinds}");
        }
    }
}
