//! Ground as heights: what elevation and slope work on. A column's surface moves with its plants
//! and its top layers.
use super::field::trees;
use crate::tools::brush::{Canvas, Here, parallel};
use crate::tuning::terrain as t;
use crate::world::states::is;
use crate::world::{AIR, P, S};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Column {
    /// The y of the ground's top block; [`NONE`] where there is no ground in reach.
    pub base: i32,
    /// Where it is to go, from there.
    pub by: f32,
    /// How near the stroke came: 1 in its middle, 0 outside.
    pub weight: f32,
}
pub const NONE: i32 = i32::MIN;
const NEW: Column = Column { base: NONE, by: 0.0, weight: 0.0 };
impl Column {
    pub fn height(&self) -> f32 {
        self.base as f32 + self.by
    }
    /// The same in whole blocks, and no further than a world goes.
    fn way(&self) -> i32 {
        (self.by.round() as i32).clamp((-t::ENDS).saturating_sub(self.base), t::ENDS.saturating_sub(self.base))
    }
}
/// The columns of a chunk, `z << 4 | x`.
type Chunk = Box<[Column; 256]>;

#[derive(Default)]
pub struct Columns {
    pub chunks: HashMap<(i32, i32), Chunk>,
    seen: HashMap<(i32, i32), Box<[bool; 256]>>,
    /// Logs and leaves: not ground.
    not_ground: Arc<HashSet<u32>>,
}
impl Columns {
    pub fn get(&self, x: i32, z: i32) -> Option<&Column> {
        self.chunks.get(&(x >> 4, z >> 4)).map(|c| &c[((z & 15) << 4 | x & 15) as usize]).filter(|c| c.base != NONE)
    }
    /// Visits the columns within `r` blocks of `at` whose surface is at most `limit` above or below
    /// it; `f` gets the way from the middle and the column, and says whether it changed. Gives the
    /// changed chunks.
    pub fn visit(&mut self, c: &Canvas, at: P, r: i32, limit: i32, f: impl Fn(i32, i32, &mut Column) -> bool + Sync) -> Vec<(i32, i32)> {
        let limit = limit.clamp(0, crate::tuning::terrain::GROUND_REACH);
        if self.chunks.is_empty() {
            self.not_ground = Arc::new(trees(&c.states));
        }
        let chunks: Vec<(i32, i32)> = ((at[2] - r) >> 4..=(at[2] + r) >> 4).flat_map(|z| ((at[0] - r) >> 4..=(at[0] + r) >> 4).map(move |x| (x, z))).collect();
        let this = &*self;
        let done = parallel(&chunks, |&(cx, cz)| {
            let mut all = this.chunks.get(&(cx, cz)).cloned().unwrap_or_else(|| Box::new([NEW; 256]));
            let mut seen = this.seen.get(&(cx, cz)).cloned().unwrap_or_else(|| Box::new([false; 256]));
            let mut h = c.here();
            let mut changed = false;
            for i in 0..256 {
                let (x, z) = (cx * 16 + (i & 15) as i32, cz * 16 + (i >> 4) as i32);
                let (dx, dz) = (x - at[0], z - at[2]);
                if ((dx * dx + dz * dz) as f32).sqrt() >= r as f32 + 0.5 {
                    continue;
                }
                if !seen[i] || all[i].base == NONE {
                    seen[i] = true;
                    all[i].base = this.surface(&mut h, x, z, at[1], limit);
                }
                if all[i].base != NONE {
                    changed |= f(dx, dz, &mut all[i]);
                }
            }
            (changed, all, seen)
        });
        let mut out = Vec::new();
        for (k, (changed, all, seen)) in chunks.into_iter().zip(done) {
            self.chunks.insert(k, all);
            self.seen.insert(k, seen);
            if changed {
                out.push(k);
            }
        }
        out
    }
    /// The highest ground with something open above it.
    fn surface(&self, h: &mut Here<'_>, x: i32, z: i32, y: i32, limit: i32) -> i32 {
        let mut open = !self.ground(h, [x, y + limit + 1, z]);
        for y in (y - limit..=y + limit).rev() {
            let ground = self.ground(h, [x, y, z]);
            if ground && open {
                return y;
            }
            open = !ground;
        }
        NONE
    }
    fn ground(&self, h: &mut Here<'_>, p: P) -> bool {
        let s = h.get(p);
        h.states.is(s, is::SOLID) && !self.not_ground.contains(&s)
    }
    /// Evens out the heights of `chunks` by `part` (0 to 1) towards their neighbours.
    pub fn soften(&mut self, chunks: &[(i32, i32)], part: f32) {
        let this = &*self;
        let done = parallel(chunks, |&(cx, cz)| {
            let mut all = this.chunks[&(cx, cz)].clone();
            for (i, c) in all.iter_mut().enumerate().filter(|c| c.1.base != NONE && c.1.weight > 0.0) {
                let (x, z) = (cx * 16 + (i & 15) as i32, cz * 16 + (i >> 4) as i32);
                let (mut sum, mut n) = (0.0, 0.0);
                for (dx, dz) in (-1..=1).flat_map(|z| (-1..=1).map(move |x| (x, z))) {
                    if let Some(o) = this.get(x + dx, z + dz) {
                        sum += o.height();
                        n += 1.0;
                    }
                }
                c.by += (sum / n - c.height()) * part * c.weight.min(1.0);
            }
            all
        });
        self.chunks.extend(chunks.iter().copied().zip(done));
    }
    /// Writes the blocks of `chunks` as the heights say.
    pub fn write(&self, c: &mut Canvas, chunks: &[(i32, i32)]) {
        let mut sections: Vec<S> = Vec::new();
        for k in chunks {
            let moved = self.chunks[k].iter().filter(|c| c.base != NONE);
            let ends = moved.fold(None, |e: Option<(i32, i32)>, c| {
                let (a, b) = (c.base.min(c.base + c.way()) - t::SKIN, c.base.max(c.base + c.way()) + t::PLANTS);
                Some(e.map_or((a, b), |e| (e.0.min(a), e.1.max(b))))
            });
            // Sections written before and no longer needed start anew too.
            let old = c.parts.keys().filter(|s| (s[0], s[2]) == *k).map(|s| s[1]);
            let (a, b) = old.fold(ends.map_or((0, -1), |(a, b)| (a >> 4, b >> 4)), |e, y| if e.0 > e.1 { (y, y) } else { (e.0.min(y), e.1.max(y)) });
            sections.extend((a..=b).map(|y| [k.0, y, k.1]));
        }
        c.each(&sections, |s| *s, false, |h, s, _| {
            let Some(chunk) = self.chunks.get(&(s[0], s[2])) else { return };
            for (i, c) in chunk.iter().enumerate() {
                if c.base == NONE || c.way() == 0 {
                    continue;
                }
                let by = c.way();
                let (x, z) = (s[0] * 16 + (i & 15) as i32, s[2] * 16 + (i >> 4) as i32);
                let from = (c.base.min(c.base + by) - t::SKIN).max(s[1] * 16);
                let to = (c.base.max(c.base + by) + t::PLANTS).min(s[1] * 16 + 15);
                for y in from..=to {
                    let state = self.moved(h, x, z, c.base, by, y);
                    h.set([x, y, z], state);
                }
            }
        });
    }
    /// What is at `y` once the ground of a column has moved.
    fn moved(&self, h: &mut Here<'_>, x: i32, z: i32, base: i32, by: i32, y: i32) -> u32 {
        let top = base + by;
        // What stands on the ground: plants, two high at most.
        let plant = |h: &mut Here<'_>, n: i32| {
            let s = h.get([x, base + n, z]);
            let yes = n > 0 && n <= t::PLANTS && s != AIR && !h.states.is(s, is::FLUID | is::SOLID);
            yes.then_some(s)
        };
        if y > top {
            if let Some(s) = plant(h, y - top) {
                return s;
            }
            let over = h.get([x, base + 1, z]);
            if y > base {
                let s = h.get([x, y, z]);
                return if plant(h, y - base).is_none() { s } else if h.states.is(over, is::FLUID) { over } else { AIR };
            }
            // Where the ground sinks, water follows and trunks reach down.
            return if h.states.is(over, is::FLUID) || self.not_ground.contains(&over) { over } else { AIR };
        }
        if y > top - t::SKIN {
            return h.get([x, base + y - top, z]);
        }
        h.get([x, y.min(base - t::SKIN), z])
    }
}
