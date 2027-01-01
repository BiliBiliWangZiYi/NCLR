//! Blurred solidity, and what changed ground is made of.
use crate::tools::brush::{Canvas, Cover, Here, Values, parallel};
use crate::tuning::terrain as t;
use crate::world::states::{States, is};
use crate::world::{AIR, P, S, block_at};
use std::collections::HashMap;
use std::sync::OnceLock;

pub fn plus(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] + b[i])
}
/// 0 below 0, 1 above 1, smooth between.
pub fn smooth_step(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

/// A field blurred by a Gaussian, worked out a section at a time and kept.
pub struct Blur {
    /// Half of the bell, the middle first; adds up to 1 with both sides.
    kernel: Vec<f32>,
    raw: HashMap<S, Box<Values>>,
    /// The raw sections that have one value only: most of them, all air or deep in the ground.
    even: HashMap<S, f32>,
    pub done: HashMap<S, Box<Values>>,
}
impl Blur {
    pub fn new(sigma: f32) -> Self {
        let sigma = sigma.max(0.0);
        let reach = ((sigma * 2.5).ceil() as usize).min(t::BLUR_REACH);
        let mut kernel: Vec<f32> = (0..=reach).map(|i| if i == 0 { 1.0 } else { (-((i * i) as f32) / (2.0 * sigma * sigma)).exp() }).collect();
        let sum = kernel[0] + 2.0 * kernel[1..].iter().sum::<f32>();
        kernel.iter_mut().for_each(|k| *k /= sum);
        Self { kernel, raw: HashMap::new(), even: HashMap::new(), done: HashMap::new() }
    }
    pub fn reach(&self) -> i32 {
        self.kernel.len() as i32 - 1
    }
    /// How many sections to each side it reads.
    pub fn near(&self) -> i32 {
        (self.reach() + 15) / 16
    }
    /// What each block costs, next to a common blur ([`Work::effort`](crate::tools::brush::Work::effort)).
    pub fn effort(sigma: f32) -> f64 {
        let reach = (f64::from(sigma) * 2.5).ceil();
        // Wider than it can be is never done.
        if reach <= 16.0 { 1.0 } else if reach <= t::BLUR_REACH as f64 { ((8.0 + reach) / 24.0).powi(3) } else { reach.powi(3) * 1e3 }
    }
    /// Makes sure of `sections`; `raw` fills the field before blurring for one section.
    pub fn need(&mut self, sections: impl Iterator<Item = S>, raw: impl Fn(S, &mut Values) + Sync) {
        let sections: Vec<S> = sections.filter(|s| !self.done.contains_key(s)).collect();
        let mut missing: Vec<S> = Vec::new();
        let near = self.near();
        for s in &sections {
            for y in -near..=near {
                for z in -near..=near {
                    missing.extend((-near..=near).map(|x| plus(*s, [x, y, z])).filter(|s| !self.raw.contains_key(s)));
                }
            }
        }
        missing.sort_unstable();
        missing.dedup();
        let made = parallel(&missing, |s| {
            let mut v = Box::new([0.0; 4096]);
            raw(*s, &mut v);
            v
        });
        for (s, v) in missing.into_iter().zip(made) {
            if v.iter().all(|x| *x == v[0]) {
                self.even.insert(s, v[0]);
            }
            self.raw.insert(s, v);
        }
        let made = parallel(&sections, |s| self.blurred(*s));
        self.done.extend(sections.into_iter().zip(made));
    }
    /// The raw field of these sections changed: they and all that see them are made again.
    pub fn forget(&mut self, sections: impl Iterator<Item = S>) {
        for s in sections {
            self.raw.remove(&s);
            self.even.remove(&s);
            around(s, self.near().max(1)).for_each(|s| _ = self.done.remove(&s));
        }
    }
    fn blurred(&self, s: S) -> Box<Values> {
        let k = self.kernel.len() - 1;
        if let Some(v) = self.even.get(&s)
            && around(s, self.near()).all(|s| self.even.get(&s) == Some(v))
        {
            return Box::new([*v; 4096]);
        }
        let size = 16 + 2 * k;
        // The section and its surroundings, in the order y, z, x.
        let mut all = vec![0.0f32; size * size * size];
        for y in 0..size {
            for z in 0..size {
                let (wy, wz) = (y as i32 - k as i32, z as i32 - k as i32);
                for sx in -self.near()..=self.near() {
                    let (from, to) = ((sx * 16).max(-(k as i32)), (sx * 16 + 16).min(16 + k as i32));
                    if from >= to {
                        continue;
                    }
                    let Some(v) = self.raw.get(&[s[0] + sx, s[1] + (wy >> 4), s[2] + (wz >> 4)]) else { continue };
                    let row = ((wy & 15) << 8 | (wz & 15) << 4) as usize;
                    let out = (y * size + z) * size;
                    let n = (to - from) as usize;
                    let (a, b) = ((from - sx * 16) as usize, (from + k as i32) as usize);
                    all[out + b..out + b + n].copy_from_slice(&v[row + a..row + a + n]);
                }
            }
        }
        // One axis after the other, each time only where the next needs it.
        let mut along_x = vec![0.0f32; size * size * 16];
        for (row, out) in all.chunks_exact(size).zip(along_x.chunks_exact_mut(16)) {
            for (i, w) in self.kernel.iter().enumerate() {
                let (left, right) = (&row[k - i..][..16], &row[k + i..][..16]);
                let w = if i == 0 { w * 0.5 } else { *w };
                for x in 0..16 {
                    out[x] += (left[x] + right[x]) * w;
                }
            }
        }
        let mut along_z = vec![0.0f32; size * 256];
        for y in 0..size {
            let plane = &along_x[y * size * 16..][..size * 16];
            for z in 0..16 {
                let out = &mut along_z[y * 256 + z * 16..][..16];
                for (i, w) in self.kernel.iter().enumerate() {
                    let (a, b) = (&plane[(z + k - i) * 16..][..16], &plane[(z + k + i) * 16..][..16]);
                    let w = if i == 0 { w * 0.5 } else { *w };
                    for x in 0..16 {
                        out[x] += (a[x] + b[x]) * w;
                    }
                }
            }
        }
        let mut out: Box<Values> = Box::new([0.0; 4096]);
        for y in 0..16 {
            let row = &mut out[y * 256..][..256];
            for (i, w) in self.kernel.iter().enumerate() {
                let (a, b) = (&along_z[(y + k - i) * 256..][..256], &along_z[(y + k + i) * 256..][..256]);
                let w = if i == 0 { w * 0.5 } else { *w };
                for x in 0..256 {
                    row[x] += (a[x] + b[x]) * w;
                }
            }
        }
        out
    }
}
/// The sections up to `n` away from `s`, itself too.
pub fn around(s: S, n: i32) -> impl Iterator<Item = S> {
    (-n..=n).flat_map(move |y| (-n..=n).flat_map(move |z| (-n..=n).map(move |x| plus(s, [x, y, z]))))
}
/// 1 for solid blocks, for [`Blur::need`]. The space under the world counts as solid.
pub fn solidity(c: &Canvas) -> impl Fn(S, &mut Values) + Sync + '_ {
    |s, out| {
        let mut states = Box::new([AIR; 4096]);
        if c.blocks.section(s, &mut states) {
            for (o, s) in out.iter_mut().zip(states.iter()) {
                *o = if c.states.is(*s, is::SOLID) { 1.0 } else { 0.0 };
            }
        } else if c.blocks.section([s[0], s[1] + 1, s[2]], &mut states) {
            *out = [1.0; 4096];
        }
    }
}

fn offsets() -> &'static [P] {
    static O: OnceLock<Vec<P>> = OnceLock::new();
    O.get_or_init(|| {
        let r = t::MATERIAL_REACH;
        let mut v: Vec<P> = (-r..=r).flat_map(|y| (-r..=r).flat_map(move |z| (-r..=r).map(move |x| [x, y, z]))).filter(|p| p.iter().map(|v| v * v).sum::<i32>() <= r * r).collect();
        v.sort_by_key(|p| p.iter().map(|v| v * v).sum::<i32>());
        v
    })
}
/// The nearest block that lies as `top` says: under open sky or air, or under other ground.
pub fn material(h: &mut Here<'_>, p: P, top: bool) -> Option<u32> {
    let mut any = None;
    for d in offsets() {
        let q = plus(p, *d);
        let s = h.get(q);
        if h.states.is(s, is::SOLID) && h.states.is(s, is::FULL) && !h.states.is(s, is::DATA) {
            if h.solid(plus(q, [0, 1, 0])) != top {
                return Some(s);
            }
            any = any.or(Some(s));
        }
    }
    any
}
/// The fluid that runs into `p` when its block goes, else air.
pub fn emptied(h: &mut Here<'_>, p: P) -> u32 {
    for d in [[0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]] {
        let s = h.get(plus(p, d));
        if h.states.is(s, is::FLUID) {
            return h.states.of(s).map_or(AIR, |b| b.default);
        }
    }
    AIR
}
/// Changes the blocks of `inside` to ground where `after` has them and to air elsewhere, in the
/// `sections`, which start anew. New ground is made of the blocks round it: at the surface of those
/// at the surface, below of those below.
pub fn reshape(c: &mut Canvas, sections: &[S], inside: &Cover, after: &Cover) {
    c.each(sections, |s| *s, false, |h, s, _| {
        let (Some(inside_here), empty) = (inside.0.get(&s), crate::world::mask::Mask::EMPTY) else { return };
        let after_here = after.0.get(&s).map_or(&empty, |m| m);
        for i in inside_here.iter() {
            let p = block_at(s, i);
            let old = h.get(p);
            let was = h.states.is(old, is::SOLID);
            let up = plus(p, [0, 1, 0]);
            if after_here.get(i) {
                let covered = if inside.has(up) { after.has(up) } else { h.solid(up) };
                if (!was || h.solid(up) != covered)
                    && let Some(m) = material(h, p, !covered)
                    && (!was || h.states.is(old, is::FULL) && !h.states.is(old, is::DATA))
                {
                    h.set(p, m);
                }
            } else if was {
                let to = emptied(h, p);
                h.set(p, to);
            } else if old != AIR && !h.states.is(old, is::FLUID) {
                // A plant whose ground went.
                let down = plus(p, [0, -1, 0]);
                if inside.has(down) && !after.has(down) && h.solid(down) {
                    h.set(p, AIR);
                }
            }
        }
    });
}
/// Logs and leaves: things that stand on the ground and are not ground.
pub fn trees(states: &States) -> std::collections::HashSet<u32> {
    ["minecraft:logs", "minecraft:leaves", "minecraft:wart_blocks"]
        .iter()
        .filter_map(|t| states.tags.get(*t))
        .flatten()
        .filter_map(|b| states.blocks.get(*b as usize))
        .flat_map(|b| b.states.iter().copied())
        .collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::tools::brush::{Touch, Work};
    use crate::world::blocks::Blocks;
    use std::sync::Arc;
    /// Hills of stone (1) with one layer of "grass" (state 3) on top.
    pub struct Hills(pub fn(i32, i32) -> i32);
    impl Blocks for Hills {
        fn get(&self, p: P) -> u32 {
            let top = (self.0)(p[0], p[2]);
            if p[1] < top { 1 } else if p[1] == top { 2 } else { AIR }
        }
        fn section(&self, s: S, out: &mut [u32; 4096]) -> bool {
            for z in 0..16 {
                for x in 0..16 {
                    let top = (self.0)(s[0] * 16 + x, s[2] * 16 + z);
                    for y in 0..16 {
                        let w = s[1] * 16 + y;
                        out[(y << 8 | z << 4 | x) as usize] = if w < top { 1 } else if w == top { 2 } else { AIR };
                    }
                }
            }
            (-4..20).contains(&s[1])
        }
    }
    pub fn canvas(hills: fn(i32, i32) -> i32) -> Canvas {
        use crate::world::states::{Block, State};
        let state = |block, is| State { block, properties: vec![], is };
        let ground = is::SOLID | is::FULL | is::OPAQUE;
        let block = |id: &str, default| Block { id: format!("minecraft:{id}"), name: id.into(), default, states: vec![], item: true };
        let states = States::new(vec![state(0, is::AIR), state(1, ground), state(2, ground), state(3, ground)], vec![block("air", 0), block("stone", 1), block("grass_block", 2), block("dirt", 3)]);
        Canvas { blocks: Arc::new(Hills(hills)), states: Arc::new(states), mask: None, selection: None, parts: HashMap::new(), biomes: HashMap::new(), full: false }
    }
    /// Runs a stroke; the block at a place afterwards, and how long each step took in ms.
    pub fn draw(work: &mut dyn Work, c: &mut Canvas, path: &[P], at_once: usize) -> f64 {
        let mut worst = 0.0f64;
        for part in path.chunks(at_once) {
            let touches: Vec<Touch> = part.iter().map(|&at| Touch { at, face: [0, 1, 0], seconds: 0.016 }).collect();
            let began = std::time::Instant::now();
            work.step(c, &touches);
            worst = worst.max(began.elapsed().as_secs_f64() * 1e3);
        }
        work.end(c);
        worst
    }
    pub fn now(c: &Canvas, p: P) -> u32 {
        let i = crate::world::index_in(p);
        c.parts.get(&crate::world::section_of(p)).filter(|s| s.mask.get(i)).map_or_else(|| c.blocks.get(p), |s| s.states[i])
    }
    pub fn top(c: &Canvas, x: i32, z: i32) -> i32 {
        (-60..200).rev().find(|&y| now(c, [x, y, z]) != AIR).unwrap_or(-99)
    }
    #[test]
    fn blurring_keeps_a_flat_field_and_the_sum() {
        for sigma in [0.0, 0.7, 2.0, 5.0] {
            let mut b = Blur::new(sigma);
            b.need([[0, 0, 0], [1, 0, 0]].into_iter(), |_, v| *v = [1.0; 4096]);
            assert!(b.done[&[0, 0, 0]].iter().all(|v| (v - 1.0).abs() < 1e-4), "{sigma}");
            let mut b = Blur::new(sigma);
            // One block in a corner spreads over eight sections.
            b.need((0..27).map(|i| [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1]), |s, v| if s == [0; 3] { v[0] = 1.0 });
            let sum: f32 = b.done.values().flat_map(|v| v.iter()).sum();
            assert!((sum - 1.0).abs() < 1e-3, "{sigma} {sum}");
            assert_eq!(b.done[&[0; 3]][0x001], b.done[&[-1, 0, 0]][0x00F]);
        }
    }
}
