//! Copied blocks: the clipboard, blueprints, stamps and moved selections.
use super::edit::{Builder, Edit, SectionEdit, Tile};
use super::nbt::{Compound, Tag};
use super::states::{States, is};
use super::turn::{Turn, Turner};
use super::{Bounds, P, S, block_at, index_in, section_of};
use glam::{DMat3, DVec3};
use std::collections::HashMap;

/// How a turned or scaled clip takes its blocks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Resample {
    #[default]
    Nearest,
    /// The clip eight times larger with its slopes smoothed (Scale2x thrice), then the nearest.
    RotSprite,
    Scale2x,
    Scale3x,
}
impl Resample {
    fn sample(self, get: &impl Fn(P) -> Option<u32>, p: [f64; 3]) -> Option<u32> {
        match self {
            Resample::Nearest => get(p.map(|v| (v + 1e-7).floor() as i32)),
            Resample::Scale2x => finer(get, p, 1),
            Resample::RotSprite => finer(get, p, 3),
            Resample::Scale3x => {
                let b = p.map(|v| (v + 1e-7).floor() as i32);
                corner(get, b, std::array::from_fn(|i| ((p[i] + 1e-7 - f64::from(b[i])) * 3.0).floor() as i32 - 1))
            }
        }
    }
}
/// The block of a cell doubled `n` times at the point `p`, in blocks of the clip.
fn finer(get: &impl Fn(P) -> Option<u32>, p: [f64; 3], n: u32) -> Option<u32> {
    fn at(get: &dyn Fn(P) -> Option<u32>, cell: P, n: u32) -> Option<u32> {
        if n == 0 {
            return get(cell);
        }
        let side = cell.map(|v| (v & 1) * 2 - 1);
        corner(&|p| at(get, p, n - 1), cell.map(|v| v >> 1), side)
    }
    at(get, p.map(|v| ((v + 1e-7) * f64::from(1 << n)).floor() as i32), n)
}
/// Scale2x's rule in three dimensions: a corner of a block takes the block that both its
/// neighbours there are, if the slope between them is a real one.
fn corner(get: &impl Fn(P) -> Option<u32>, b: P, side: P) -> Option<u32> {
    let own = get(b);
    let by = |axis: usize, d: i32| get(std::array::from_fn(|i| b[i] + if i == axis { d } else { 0 }));
    for (u, v) in [(0, 2), (0, 1), (2, 1)] {
        if side[u] == 0 || side[v] == 0 {
            continue;
        }
        let (a, c) = (by(u, side[u]), by(v, side[v]));
        if a == c && a != own && a != by(v, -side[v]) && c != by(u, -side[u]) {
            return a;
        }
    }
    own
}
impl Entity {
    fn turned(&self, turn: Turn, at: [f64; 3]) -> Self {
        let Some(mut nbt) = Compound::from_network(&self.nbt) else { return Self { at, nbt: self.nbt.clone() } };
        if let Some(b) = nbt.numbers("block_pos").filter(|b| b.len() == 3) {
            // From the entity to the middle of its block, turned.
            let d = turn.vector(std::array::from_fn(|i| self.at[i].floor() + b[i] + 0.5 - self.at[i]));
            nbt.put("block_pos", Tag::Ints((0..3).map(|i| ((at[i] + d[i]).floor() - at[i].floor()) as i32).collect()));
        }
        turn.entity(&mut nbt);
        Self { at, nbt: nbt.network() }
    }
}

/// An entity's data as binary NBT (network form, with `id`), `at` from the clip's origin.
/// `block_pos` of what hangs on a block counts from the block `at` is in.
#[derive(Clone, PartialEq)]
pub struct Entity {
    pub at: [f64; 3],
    pub nbt: Vec<u8>,
}
/// Blocks counted from [0, 0, 0]: an [`Edit`] that writes them there. Blocks not copied are in
/// no mask; copied air is air.
#[derive(Clone, Default)]
pub struct Clip {
    pub edit: Edit,
    pub size: [i32; 3],
    pub entities: Vec<Entity>,
    /// Only where the player asked for them ("Copy biomes").
    pub biomes: Option<super::biomes::Biomes>,
}
impl Clip {
    pub fn bounds(&self, at: P) -> Bounds {
        Bounds { min: at, max: std::array::from_fn(|i| at[i] + self.size[i] - 1) }
    }
    /// The clip after quarter turns and mirrors, counted from 0 again.
    pub fn turned(&self, turn: Turn, states: &States) -> Self {
        if turn == Turn::NONE {
            return self.clone();
        }
        let (mut out, mut turner) = (Builder::default(), Turner::new(turn, states));
        for s in &self.edit.sections {
            s.mask.iter().for_each(|i| out.set(turn.block(block_at(s.at, i), self.size), turner.state(s.states.get(i))));
        }
        let mut edit = out.finish(&self.edit.name);
        edit.tiles = self.edit.tiles.iter().map(|t| Tile { pos: turn.block(t.pos, self.size), nbt: t.nbt.clone() }).collect();
        Self { edit, size: turn.size(self.size), entities: self.entities.iter().map(|e| e.turned(turn, turn.point(e.at, self.size))).collect(), biomes: self.biomes.as_ref().map(|b| b.turned(turn, self.size)) }
    }
    /// The clip turned and scaled by any matrix about its middle: each block of the result takes
    /// the block its middle came from.
    pub fn formed(&self, m: DMat3, how: Resample, states: &States) -> Self {
        let turn = Turn::nearest(m);
        let half = DVec3::from_array(self.size.map(|v| f64::from(v) / 2.0));
        let size: [i32; 3] = std::array::from_fn(|i| ((0..3).map(|k| (m.col(k)[i] * f64::from(self.size[k])).abs()).sum::<f64>() - 1e-6).ceil().max(1.0) as i32);
        let middle = DVec3::from_array(size.map(|v| f64::from(v) / 2.0));
        let back = m.inverse();
        let at: HashMap<S, &SectionEdit> = self.edit.sections.iter().map(|s| (s.at, s)).collect();
        let get = |p: P| at.get(&section_of(p)).filter(|s| s.mask.get(index_in(p))).map(|s| s.states.get(index_in(p)));
        let levels = size[1] / std::thread::available_parallelism().map_or(4, |n| n.get().min(8)) as i32 + 1;
        let slab = |from: i32| {
            let mut out: Vec<(P, u32, P)> = Vec::new();
            for y in from..(from + levels).min(size[1]) {
                for z in 0..size[2] {
                    for x in 0..size[0] {
                        let p = back * (DVec3::new(f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5) - middle) + half;
                        let p = p.to_array();
                        let block = p.map(|v| (v + 1e-7).floor() as i32);
                        if (0..3).any(|i| block[i] < 0 || block[i] >= self.size[i]) {
                            continue;
                        }
                        if let Some(state) = how.sample(&get, p) {
                            out.push(([x, y, z], state, block));
                        }
                    }
                }
            }
            out
        };
        let parts: Vec<_> = std::thread::scope(|scope| {
            let all: Vec<_> = (0..size[1]).step_by(levels as usize).map(|y| scope.spawn(move || slab(y))).collect();
            all.into_iter().flat_map(|p| p.join().unwrap_or_default()).collect()
        });
        let (mut out, mut turner) = (Builder::default(), Turner::new(turn, states));
        // Data goes to the first block that came from its own: a chest is not doubled.
        let mut tiles: HashMap<P, &Tile> = self.edit.tiles.iter().map(|t| (t.pos, t)).collect();
        let mut new = Vec::new();
        // Posts, rails and single blocks can lie between the places looked at. Those are put where
        // their middle goes, unless something is there. (A smaller clip has no room for all.)
        let there = |p: P| get(p).is_some_and(|s| !states.is(s, is::AIR));
        let mut thin: HashMap<P, u32> = HashMap::new();
        if how == Resample::Nearest && (0..3).all(|k| m.col(k).length() > 0.999) {
            for s in &self.edit.sections {
                for i in s.mask.iter() {
                    let (p, state) = (block_at(s.at, i), s.states.get(i));
                    let beside = |axis: usize| [-1, 1].iter().any(|d| there(std::array::from_fn(|k| p[k] + if k == axis { *d } else { 0 })));
                    if !states.is(state, is::AIR) && (0..3).filter(|a| beside(*a)).count() < 2 {
                        thin.insert(p, state);
                    }
                }
            }
        }
        for (to, state, from) in parts {
            if !thin.is_empty() {
                thin.remove(&from);
            }
            out.set(to, turner.state(state));
            if !tiles.is_empty() && get(from) == Some(state) && let Some(t) = tiles.remove(&from) {
                new.push(Tile { pos: to, nbt: t.nbt.clone() });
            }
        }
        let mut lost: Vec<(P, u32)> = thin.into_iter().collect();
        lost.sort_unstable_by_key(|l| l.0);
        for (from, state) in lost {
            let to = (m * (DVec3::from_array(from.map(|v| f64::from(v) + 0.5)) - half) + middle).to_array().map(|v| (v + 1e-7).floor() as i32);
            let source = (back * (DVec3::from_array(to.map(|v| f64::from(v) + 0.5)) - middle) + half).to_array().map(|v| (v + 1e-7).floor() as i32);
            if (0..3).all(|i| to[i] >= 0 && to[i] < size[i]) && !there(source) {
                out.set(to, turner.state(state));
                if let Some(t) = tiles.remove(&from) {
                    new.push(Tile { pos: to, nbt: t.nbt.clone() });
                }
            }
        }
        let entities = self.entities.iter().map(|e| e.turned(turn, (m * (DVec3::from_array(e.at) - half) + middle).to_array())).collect();
        Self { edit: Edit { tiles: new, ..out.finish(&self.edit.name) }, size, entities, biomes: self.biomes.as_ref().and_then(|b| b.formed(back, self.size, size)) }
    }
    /// The edit that writes the clip with its origin at `at`.
    pub fn at(&self, at: P) -> Edit {
        self.edit.moved(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::states::sample;
    fn clip() -> Clip {
        let mut b = Builder::default();
        (0..5).for_each(|x| (0..3).for_each(|z| b.set([x, 0, z], 1 + u32::from(x == 0 && z == 0))));
        Clip { edit: Edit { tiles: vec![Tile { pos: [4, 0, 2], nbt: vec![1] }], ..b.finish("") }, size: [5, 1, 3], entities: vec![], biomes: None }
    }
    fn at(c: &Clip, p: P) -> Option<u32> {
        c.edit.sections.iter().find(|s| s.at == section_of(p) && s.mask.get(index_in(p))).map(|s| s.states.get(index_in(p)))
    }
    #[test]
    fn no_post_is_lost_at_any_angle() {
        // Posts at the corners and one inside, on a floor.
        let mut b = Builder::default();
        (0..7).for_each(|x| (0..5).for_each(|z| b.set([x, 0, z], 1)));
        let posts = [[0, 0], [6, 0], [0, 4], [6, 4], [3, 2]];
        posts.iter().for_each(|p| (1..4).for_each(|y| b.set([p[0], y, p[1]], 2)));
        let (c, s) = (Clip { edit: b.finish(""), size: [7, 4, 5], entities: vec![], biomes: None }, sample());
        for degrees in 0..360 {
            let t = c.formed(DMat3::from_rotation_y(f64::from(degrees).to_radians()), Resample::Nearest, &s);
            for y in 1..4 {
                let n = (0..t.size[0]).flat_map(|x| (0..t.size[2]).map(move |z| [x, y, z])).filter(|p| at(&t, *p).is_some_and(|s| s != 0)).count();
                assert!(n >= 5, "{n} posts at {degrees} degrees");
            }
        }
    }
    #[test]
    fn quarter_turns_and_matrices_agree() {
        let (c, s) = (clip(), sample());
        let a = c.turned(Turn::quarter(1), &s);
        let b = c.formed(DMat3::from_rotation_y(-std::f64::consts::FRAC_PI_2), Resample::Nearest, &s);
        assert_eq!((a.size, b.size, a.edit.blocks(), b.edit.blocks()), ([3, 1, 5], [3, 1, 5], 15, 15));
        for p in [[2, 0, 0], [0, 0, 0], [2, 0, 4]] {
            assert_eq!(at(&a, p), at(&b, p));
        }
        assert_eq!((a.edit.tiles[0].pos, b.edit.tiles[0].pos), ([0, 0, 4], [0, 0, 4]));
        // North is the corner's side: it goes to the east.
        assert_eq!(at(&a, [2, 0, 0]), Some(2));
        for how in [Resample::Nearest, Resample::Scale2x, Resample::Scale3x, Resample::RotSprite] {
            let big = c.formed(DMat3::from_diagonal(DVec3::splat(2.0)), how, &s);
            // The smoothing ones round the outer corners off.
            let least = if how == Resample::Nearest { 120 } else { 100 };
            assert_eq!((big.size, (least..=120).contains(&big.edit.blocks())), ([10, 2, 6], true), "{how:?}");
        }
        assert!(c.formed(DMat3::from_rotation_y(0.7), Resample::RotSprite, &s).edit.blocks().abs_diff(15) < 6);
    }
}
