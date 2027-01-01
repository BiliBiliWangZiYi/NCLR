//! The biomes of copied blocks, in the cells of 4x4x4 blocks they were read from.
use super::clip::Clip;
use super::edit::{BiomeEdit, Edit};
use super::nbt::{Compound, Tag};
use super::turn::Turn;
use super::{P, S, block_at};
use glam::{DMat3, DVec3};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Nothing was read of this cell.
const NONE: u16 = u16::MAX;
/// More cells are not kept: two far apart parts of a selection.
const MOST: i64 = 1 << 26;

#[derive(Clone, PartialEq, Debug)]
pub struct Biomes {
    /// The block `p` of the clip lies in the cell `(p + phase) >> 2`.
    phase: P,
    cells: P,
    /// Numbers in `names`, x first, then z, then y.
    ids: Vec<u16>,
    pub names: Arc<[String]>,
}
impl Biomes {
    /// Empty ones for a clip of this size taken from `origin`.
    pub fn new(origin: P, size: P) -> Option<Self> {
        let phase = origin.map(|v| v & 3);
        let cells: P = std::array::from_fn(|i| (size[i] + phase[i] + 3) >> 2);
        let all = cells.iter().map(|v| i64::from(*v)).product::<i64>();
        (all > 0 && all <= MOST).then(|| Self { phase, cells, ids: vec![NONE; all as usize], names: Arc::default() })
    }
    fn index(&self, cell: P) -> Option<usize> {
        (0..3).all(|i| (0..self.cells[i]).contains(&cell[i])).then(|| ((cell[1] * self.cells[2] + cell[2]) * self.cells[0] + cell[0]) as usize)
    }
    fn cell(&self, p: P) -> P {
        std::array::from_fn(|i| (p[i] + self.phase[i]) >> 2)
    }
    /// The biome of the clip's block `p`.
    pub fn set(&mut self, p: P, id: u16) {
        if let Some(i) = self.index(self.cell(p)) {
            self.ids[i] = id;
        }
    }
    /// The biome of the world's cell `i` of the section `s`, for a clip taken from `origin`.
    pub fn set_cell(&mut self, s: S, i: usize, origin: P, id: u16) {
        let at = [s[0] * 16 + (i as i32 & 3) * 4, s[1] * 16 + (i as i32 >> 4) * 4, s[2] * 16 + (i as i32 >> 2 & 3) * 4];
        self.set(std::array::from_fn(|k| at[k] - origin[k]), id);
    }
    pub fn get(&self, p: P) -> Option<u16> {
        self.index(self.cell(p)).map(|i| self.ids[i]).filter(|v| *v != NONE)
    }
    /// The same after the clip's corner moved `by` blocks out of it.
    pub fn shifted(mut self, by: P) -> Self {
        self.phase = std::array::from_fn(|i| self.phase[i] - by[i]);
        self
    }
    fn each(&self) -> impl Iterator<Item = P> + '_ {
        let [w, h, l] = self.cells;
        (0..h).flat_map(move |y| (0..l).flat_map(move |z| (0..w).map(move |x| [x, y, z])))
    }
    pub fn turned(&self, turn: Turn, size: P) -> Self {
        let low = |c: P| -> P {
            let first: P = std::array::from_fn(|i| c[i] * 4 - self.phase[i]);
            let [a, b] = [turn.block(first, size), turn.block(first.map(|v| v + 3), size)];
            std::array::from_fn(|i| a[i].min(b[i]))
        };
        let ends = [low([0; 3]), low(self.cells.map(|v| v - 1))];
        let first: P = std::array::from_fn(|i| ends[0][i].min(ends[1][i]));
        let last: P = std::array::from_fn(|i| ends[0][i].max(ends[1][i]));
        let mut out = Self { phase: first.map(|v| -v), cells: std::array::from_fn(|i| (last[i] - first[i]) / 4 + 1), ids: vec![NONE; self.ids.len()], names: self.names.clone() };
        for (c, id) in self.each().zip(&self.ids) {
            out.set(low(c), *id);
        }
        out
    }
    /// For [`Clip::formed`]: `back` leads from the new clip's middle to the old one's.
    pub fn formed(&self, back: DMat3, old: P, size: P) -> Option<Self> {
        let half = |s: P| DVec3::from_array(s.map(|v| f64::from(v) / 2.0));
        let mut out = Self::new([0; 3], size)?;
        out.names = self.names.clone();
        for c in out.each().collect::<Vec<_>>() {
            let to: P = std::array::from_fn(|i| (c[i] * 4 + 2).min(size[i] - 1));
            let p = (back * (DVec3::from_array(to.map(|v| f64::from(v) + 0.5)) - half(size)) + half(old)).to_array();
            let from: P = std::array::from_fn(|i| (p[i].floor() as i32).clamp(0, (old[i] - 1).max(0)));
            if let Some(id) = self.get(from) {
                out.set(to, id);
            }
        }
        Some(out)
    }
    /// Gives each cell of the world with a block of `edit` in it the biome of that block, for a clip
    /// placed at `at`. `known`: the names of the world's biomes.
    pub fn lay(&self, edit: &Edit, at: P, known: &[String], out: &mut BTreeMap<(i32, i32, i32), BiomeEdit>) {
        let numbers: Vec<Option<u16>> = self.names.iter().map(|n| known.iter().position(|k| same(k, n)).map(|i| i as u16)).collect();
        for s in &edit.sections {
            let mut done = 0u64;
            for i in s.mask.iter() {
                let cell = (i >> 10) << 4 | (i >> 6 & 3) << 2 | (i >> 2 & 3);
                if done & 1 << cell != 0 {
                    continue;
                }
                let p = block_at(s.at, i);
                let Some(id) = self.get(std::array::from_fn(|k| p[k] - at[k])).and_then(|n| *numbers.get(usize::from(n))?) else { continue };
                done |= 1 << cell;
                let [x, y, z]: S = s.at;
                let e = out.entry((x, z, y)).or_insert_with(|| BiomeEdit { at: s.at, mask: 0, ids: Box::new([0; 64]), fine: None });
                e.mask |= 1 << cell;
                e.ids[cell] = id;
            }
        }
    }
    /// As our blueprints keep them. Other programs do not know this entry and pass over it.
    pub fn save(&self) -> Compound {
        let (list, ids) = self.used();
        let mut data = Vec::new();
        ids.into_iter().for_each(|v| crate::files::varint(v, &mut data));
        crate::files::compound([
            ("Phase", Tag::Ints(self.phase.to_vec())),
            ("Cells", Tag::Ints(self.cells.to_vec())),
            ("Palette", Tag::List(list.into_iter().map(crate::files::text).collect())),
            ("Data", Tag::Bytes(data)),
        ])
    }
    /// The names in use, and each cell's number in them, 0 for a cell nothing is known of.
    fn used(&self) -> (Vec<String>, Vec<u32>) {
        let (mut list, mut at) = (vec![String::new()], vec![0u32; self.names.len()]);
        let ids = self.ids.iter().map(|id| {
            let Some(name) = self.names.get(usize::from(*id)) else { return 0 };
            let n = &mut at[usize::from(*id)];
            if *n == 0 {
                list.push(name.clone());
                *n = list.len() as u32 - 1;
            }
            *n
        }).collect();
        (list, ids)
    }
    /// Filled from a file's list, x first, then z, then y if it goes on `up`.
    pub fn with(mut self, names: Vec<String>, ids: impl Iterator<Item = u32>, [w, h, l]: P, up: bool) -> Self {
        for (i, id) in ids.enumerate().filter(|(_, id)| (*id as usize) < names.len()) {
            let i = i as i32;
            let (x, y, z) = (i % w, i / (w * l), i / w % l);
            // The block in the middle of a cell speaks for it.
            if [x, z].iter().zip([w, l]).all(|(v, n)| *v == (v & !3 | 2).min(n - 1)) {
                (if up { y..y + 1 } else { 0..h }).filter(|y| *y == (y & !3 | 2).min(h - 1)).for_each(|y| self.set([x, y, z], id as u16));
            }
        }
        self.names = names.into();
        self
    }
    /// Names, and the number of each block's in them.
    pub fn each_block(&self, [w, h, l]: P) -> (Vec<String>, Vec<u32>) {
        let (mut names, ids) = self.used();
        // What nothing is known of.
        names[0] = "minecraft:the_void".into();
        let at = |p: P| self.index(self.cell(p)).map_or(0, |i| ids[i]);
        (names, (0..h).flat_map(|y| (0..l).flat_map(move |z| (0..w).map(move |x| [x, y, z]))).map(at).collect())
    }
    pub fn load(nbt: &Compound) -> Option<Self> {
        let three = |k: &str| nbt.numbers(k).filter(|v| v.len() == 3).map(|v| -> P { std::array::from_fn(|i| v[i] as i32) });
        let (phase, cells) = (three("Phase")?, three("Cells")?);
        let all = cells.iter().map(|v| i64::from(*v)).product::<i64>();
        if cells.iter().any(|v| *v < 1 || *v > 1 << 20) || !(1..=MOST).contains(&all) || phase.iter().any(|v| v.abs() > 1 << 24) {
            return None;
        }
        let names: Arc<[String]> = nbt.list("Palette")?.iter().map(|t| if let Tag::Text(t) = t { t.clone() } else { String::new() }).collect();
        let Some(Tag::Bytes(data)) = nbt.get("Data") else { return None };
        let ids: Vec<u16> = crate::files::varints(data).take(all as usize).map(|v| if v == 0 { NONE } else { v as u16 }).collect();
        (ids.len() as i64 == all).then_some(Self { phase, cells, ids, names })
    }
}
fn same(a: &str, b: &str) -> bool {
    let bare = |t: &str| t.strip_prefix("minecraft:").unwrap_or(t).to_owned();
    bare(a) == bare(b)
}
/// Biomes for an edit that places `copies` of clips; `edit` holds the blocks that really go down.
pub fn laid(edit: &Edit, copies: &[(Arc<Clip>, P)], known: &[String]) -> Vec<BiomeEdit> {
    let mut out = BTreeMap::new();
    copies.iter().filter_map(|(c, at)| Some((c.biomes.as_ref()?, at))).for_each(|(b, at)| b.lay(edit, *at, known, &mut out));
    out.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Bounds, mask::Selection};
    /// Biome 1 west of the world's x 8, else 2.
    fn some(origin: P, size: P) -> Biomes {
        let mut b = Biomes::new(origin, size).unwrap();
        b.names = ["a", "minecraft:desert", "minecraft:plains"].map(str::to_owned).into();
        for x in 0..size[0] {
            for z in 0..size[2] {
                b.set([x, 0, z], if origin[0] + x < 8 { 1 } else { 2 });
            }
        }
        b
    }
    #[test]
    fn cells_stay_where_they_were() {
        let (origin, size) = ([3, 0, 1], [10, 1, 6]);
        let b = some(origin, size);
        let edit = Edit::fill("", &Selection::of_box(Bounds::of(origin, [12, 0, 6])), 1);
        let mut out = BTreeMap::new();
        b.lay(&edit, origin, &["desert".into(), "plains".into()], &mut out);
        let e = out.values().next().unwrap();
        // Cells 0 and 1 along x are desert, 2 and 3 plains, in the first two rows.
        assert_eq!((e.mask, &e.ids[..8]), (0xff, &[0, 0, 1, 1, 0, 0, 1, 1][..]));
    }
    #[test]
    fn a_turn_takes_the_cells_along() {
        let (b, size) = (some([3, 0, 1], [10, 1, 6]), [10, 1, 6]);
        for turn in [Turn::quarter(1), Turn::flip(0), Turn::quarters(1, 3)] {
            let new = b.turned(turn, size);
            for x in 0..10 {
                for z in 0..6 {
                    assert_eq!(new.get(turn.block([x, 0, z], size)), b.get([x, 0, z]), "{x} {z}");
                }
            }
        }
    }
    #[test]
    fn a_schematic_brings_them_back() {
        use crate::files::Format;
        let states = crate::world::states::sample();
        let size = [12, 5, 6];
        let mut b = Biomes::new([0; 3], size).unwrap();
        b.names = ["minecraft:desert", "minecraft:plains"].map(str::to_owned).into();
        (0..12).for_each(|x| (0..5).for_each(|y| (0..6).for_each(|z| b.set([x, y, z], u16::from(x > 3 && y < 4)))));
        let clip = Clip { edit: Edit::fill("", &Selection::of_box(Bounds::of([0; 3], [11, 4, 5])), 1), size, biomes: Some(b.clone()), ..Default::default() };
        for (format, name) in [(&crate::files::sponge::Sponge as &dyn Format, "schem"), (&crate::files::structure::Structure, "nbt")] {
            let bytes = format.write(&clip, &states).unwrap().unwrap();
            let read = format.read(&bytes, &crate::files::With { states: &states, upgrade: &crate::files::Same }).unwrap().clip.biomes;
            let Some(read) = read else { assert_eq!(name, "nbt"); continue };
            for p in [[0, 0, 0], [3, 2, 5], [4, 3, 0], [11, 4, 5], [11, 0, 0]] {
                assert_eq!(read.names[usize::from(read.get(p).unwrap())], b.names[usize::from(b.get(p).unwrap())], "{p:?}");
            }
        }
    }
    #[test]
    fn a_file_brings_them_back() {
        let b = some([3, 0, 1], [10, 1, 6]);
        let new = Biomes::load(&b.save()).unwrap();
        for x in 0..10 {
            assert_eq!(new.get([x, 0, 2]).map(|i| &new.names[usize::from(i)]), b.get([x, 0, 2]).map(|i| &b.names[usize::from(i)]));
        }
        let mut bad = b.save();
        bad.put("Cells", Tag::Ints(vec![1 << 19, 1 << 19, 2]));
        assert!(Biomes::load(&bad).is_none());
    }
}
