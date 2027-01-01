//! Lines through points as blocks: the curves, and a profile drawn along them.
use super::fine::Fine;
use crate::noise::white;
use crate::tools::keep::choices;
use crate::world::clip::Clip;
use crate::world::edit::Builder;
use crate::world::states::{States, is};
use crate::world::turn::{Turn, Turner};
use crate::world::{P, S, block_at, index_in, section_of};
use glam::{DQuat, DVec3};
use std::collections::HashMap;
use std::sync::Arc;

choices! {
    pub enum Curve {
        CatmullRom = "Catmull-Rom" => "Smooth",
        Bezier = "Bezier" => "Smooth, softer",
        Catenary = "Catenary" => "Hanging rope",
        Dda = "DDA" => "Straight",
        Bresenham = "Bresenham" => "Thin line",
    }
}
choices! {
    pub enum Profile {
        Sphere = "Sphere" => "Round",
        Flat = "Flat",
        Spike = "Spike" => "Pointed",
        Clipboard = "Clipboard",
    }
}
/// A place on the line; `t` counts points: 1.5 is halfway from the second to the third.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub at: DVec3,
    pub t: f64,
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
/// A hanging chain from `a` to `b`, longer than the way by `slack`.
fn chain(a: DVec3, b: DVec3, slack: f64, up: bool, t: f64) -> DVec3 {
    let straight = a.lerp(b, t);
    let (flat, h) = (DVec3::new(b.x - a.x, 0.0, b.z - a.z).length(), b.y - a.y);
    if flat < 0.5 || slack < 1e-3 {
        return straight;
    }
    let long = (b - a).length() * (1.0 + slack);
    // sinh(k) / k = want, for k = flat / 2a.
    let want = (long * long - h * h).sqrt() / flat;
    let (mut lo, mut hi) = (1e-6, 20.0);
    for _ in 0..60 {
        let k = (lo + hi) / 2.0f64;
        if k.sinh() / k < want { lo = k } else { hi = k }
    }
    let c = flat / 2.0 / lo;
    let low = flat / 2.0 - c * (h / long).atanh();
    let y = a.y + c * (((t * flat - low) / c).cosh() - (low / c).cosh());
    DVec3::new(straight.x, if up { 2.0 * straight.y - y } else { y }, straight.z)
}
/// Centripetal Catmull-Rom from `p[1]` to `p[2]`.
fn catmull(p: [DVec3; 4], t: f64) -> DVec3 {
    let step = |a: DVec3, b: DVec3| (b - a).length().sqrt().max(1e-3);
    let k0 = 0.0;
    let k1 = k0 + step(p[0], p[1]);
    let k2 = k1 + step(p[1], p[2]);
    let k3 = k2 + step(p[2], p[3]);
    let t = lerp(k1, k2, t);
    let mix = |a: DVec3, b: DVec3, from: f64, to: f64| a * ((to - t) / (to - from)) + b * ((t - from) / (to - from));
    let (a, b, c) = (mix(p[0], p[1], k0, k1), mix(p[1], p[2], k1, k2), mix(p[2], p[3], k2, k3));
    mix(mix(a, b, k0, k2), mix(b, c, k1, k3), k1, k2)
}
/// A point `t` (0 to 1) of the Bezier curve; with many points of a clamped cubic spline, which
/// also only goes through the ends.
pub fn bezier(p: &[DVec3], t: f64) -> DVec3 {
    if p.len() <= 24 {
        let mut p = p.to_vec();
        for n in (1..p.len()).rev() {
            (0..n).for_each(|i| p[i] = p[i].lerp(p[i + 1], t));
        }
        return p[0];
    }
    let spans = p.len() - 3;
    let at = (t * spans as f64).min(spans as f64 - 1e-9);
    let i = at as usize;
    let knot = |k: i64| k.clamp(0, spans as i64) as f64;
    let mut d = [p[i], p[i + 1], p[i + 2], p[i + 3]];
    for r in 1..4i64 {
        for j in (r..4).rev() {
            let (from, to) = (knot(i as i64 + j - 3), knot(i as i64 + j + 1 - r));
            d[j as usize] = d[j as usize - 1].lerp(d[j as usize], (at - from) / (to - from).max(1e-9));
        }
    }
    d[3]
}
/// Points along the curve, at most half a block apart.
pub fn line(curve: Curve, nodes: &[DVec3], looped: bool, slack: f64, inverted: bool) -> Vec<Sample> {
    let n = nodes.len();
    if n < 2 {
        return nodes.iter().map(|at| Sample { at: *at, t: 0.0 }).collect();
    }
    let node = |i: i64| -> DVec3 {
        if looped {
            nodes[i.rem_euclid(n as i64) as usize]
        } else if i < 0 {
            nodes[0] * 2.0 - nodes[1]
        } else if i >= n as i64 {
            nodes[n - 1] * 2.0 - nodes[n - 2]
        } else {
            nodes[i as usize]
        }
    };
    let parts = if looped { n } else { n - 1 };
    let mut out: Vec<Sample> = Vec::new();
    let mut add = |from: f64, by: f64, f: &dyn Fn(f64) -> DVec3| {
        let long: f64 = (0..32).map(|i| (f(f64::from(i + 1) / 32.0) - f(f64::from(i) / 32.0)).length()).sum();
        let steps = ((long * 2.0).ceil() as usize).clamp(1, 200_000);
        (usize::from(!out.is_empty())..=steps).for_each(|i| {
            let t = i as f64 / steps as f64;
            out.push(Sample { at: f(t), t: from + by * t });
        });
    };
    if curve == Curve::Bezier {
        let mut all = nodes.to_vec();
        if looped {
            all.push(nodes[0]);
        }
        add(0.0, parts as f64, &|t| bezier(&all, t));
        return out;
    }
    for i in 0..parts as i64 {
        let (a, b) = (node(i), node(i + 1));
        add(i as f64, 1.0, &|t| match curve {
            Curve::Catenary => chain(a, b, slack, inverted, t),
            Curve::CatmullRom => catmull([node(i - 1), a, b, node(i + 2)], t),
            _ => a.lerp(b, t),
        });
    }
    out
}
/// The thin line of blocks between two.
pub fn thin(a: P, b: P) -> impl Iterator<Item = P> {
    let n = (0..3).map(|i| (b[i] - a[i]).abs()).max().unwrap_or(0).max(1);
    (0..=n).map(move |k| std::array::from_fn(|i| a[i] + (f64::from(b[i] - a[i]) * f64::from(k) / f64::from(n)).round() as i32))
}
fn block(p: DVec3) -> P {
    [0, 1, 2].map(|i| p[i].floor() as i32)
}

/// What is asked at a point of the line.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Node {
    pub block: Option<u32>,
    pub radius: Option<f64>,
    /// Degrees.
    pub roll: f64,
}
#[derive(Clone)]
pub struct Way {
    pub curve: Curve,
    pub line: Vec<Sample>,
    pub nodes: Vec<Node>,
    pub profile: Profile,
    pub state: u32,
    pub radius: f64,
    pub depth: f64,
    pub looped: bool,
    /// Slabs and stairs round it off.
    pub fine: bool,
    pub clip: Option<Arc<Clip>>,
}
/// For each cell near the line how far it is, and where the line is closest (sample number and
/// part of the way to the next).
struct Near {
    index: HashMap<S, usize>,
    cells: Vec<(S, Box<[(f32, f32); 4096]>)>,
}
/// The pieces a line of so many samples is looked at in: where each begins, and its samples. A wide
/// one needs no short ones.
fn strides(samples: usize, reach: impl Fn(usize) -> f64) -> impl Iterator<Item = (usize, usize)> {
    let mut i = 0;
    std::iter::from_fn(move || {
        (i == 0 || i + 1 < samples).then(|| {
            let n = ((reach(i) / 8.0) as usize).clamp(1, 16).min(samples.saturating_sub(i + 1).max(1));
            i += n;
            (i - n, n)
        })
    })
}
fn near(line: &[Sample], reach: impl Fn(usize) -> f64, k: f64) -> Near {
    let mut out = Near { index: HashMap::new(), cells: vec![] };
    let mut last: (S, usize) = ([i32::MAX; 3], 0);
    for (i, n) in strides(line.len(), &reach) {
        let a = line[i].at * k;
        let b = line.get(i + n).map_or(a, |s| s.at * k);
        let (way, r) = (b - a, reach(i).max(reach((i + n).min(line.len() - 1))) * k);
        let long = way.length_squared().max(1e-12);
        let (min, max) = (block(a.min(b) - r), block(a.max(b) + r));
        for y in min[1]..=max[1] {
            for z in min[2]..=max[2] {
                for x in min[0]..=max[0] {
                    let c = DVec3::new(f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5);
                    let t = ((c - a).dot(way) / long).clamp(0.0, 1.0);
                    let d = ((c - a - way * t).length() / k) as f32;
                    if f64::from(d) * k > r {
                        continue;
                    }
                    let s = section_of([x, y, z]);
                    if last.0 != s {
                        last = (s, *out.index.entry(s).or_insert_with(|| {
                            out.cells.push((s, Box::new([(f32::MAX, 0.0); 4096])));
                            out.cells.len() - 1
                        }));
                    }
                    let cell = &mut out.cells[last.1].1[index_in([x, y, z])];
                    if d + 1e-5 < cell.0 {
                        *cell = (d, i as f32 + (t * n as f64) as f32);
                    }
                }
            }
        }
    }
    out
}
impl Way {
    fn node(&self, t: f64) -> (Node, Node, f64) {
        let n = self.nodes.len().max(1);
        let i = (t.floor() as usize).min(if self.looped { n - 1 } else { n.max(2) - 2 });
        let get = |i: usize| self.nodes.get(if self.looped { i % n } else { i.min(n - 1) }).copied().unwrap_or_default();
        (get(i), get(i + 1), (t - i as f64).clamp(0.0, 1.0))
    }
    fn radius(&self, t: f64) -> f64 {
        let (a, b, f) = self.node(t);
        let r = lerp(a.radius.unwrap_or(self.radius), b.radius.unwrap_or(self.radius), f);
        let all = self.nodes.len() as f64 - f64::from(u8::from(!self.looped));
        if self.profile == Profile::Spike { r * (1.0 - t / all.max(1.0)).max(0.0) } else { r }.max(0.0)
    }
    fn state(&self, t: f64, p: P) -> u32 {
        let (a, b, f) = self.node(t);
        let (a, b) = (a.block.unwrap_or(self.state), b.block.unwrap_or(self.state));
        if a == b || f64::from(white(p, 77)) >= f { a } else { b }
    }
    /// How far from the line it looks at sample `i`.
    fn reach(&self, i: usize) -> f64 {
        let r = self.radius(self.line[i].t);
        if self.profile == Profile::Flat { r.max(self.depth.abs()).hypot(self.depth.abs()) + 1.5 } else { r + 0.5 }
    }
    /// About how many cells must be looked at.
    pub fn work(&self) -> f64 {
        let l = &self.line;
        let long = || l.windows(2).map(|w| (w[1].at - w[0].at).abs().max_element()).sum::<f64>();
        match (self.curve, self.profile) {
            _ if l.is_empty() => 0.0,
            (Curve::Bresenham, _) => long(),
            (_, Profile::Clipboard) => (l.len() as f64 + long()) * self.clip.as_ref().map_or(1.0, |c| f64::from(c.size[0]) * f64::from(c.size[1])) * 4.0,
            _ => {
                let cells = |(i, n): (usize, usize)| ((l[(i + n).min(l.len() - 1)].at - l[i].at).abs() + self.reach(i) * 2.0 + 1.0).element_product();
                strides(l.len(), |i| self.reach(i)).map(cells).sum::<f64>() * if self.fine { 8.0 } else { 1.0 }
            }
        }
    }
    /// Why it is too much to be made.
    pub fn too_large(&self) -> Option<String> {
        let l = &self.line;
        let wide = (0..l.len()).step_by(16).map(|i| self.reach(i)).fold(0.0, f64::max) * 2.0;
        let long: f64 = l.windows(2).map(|w| (w[1].at - w[0].at).length()).sum();
        let blocks = if self.profile == Profile::Clipboard || self.curve == Curve::Bresenham { long } else { wide * wide * (long + wide) * if self.fine { 4.0 } else { 1.0 } };
        crate::editor::too_large(blocks, crate::tuning::build::PATH_BLOCKS).or_else(|| (self.work() > crate::tuning::build::PATH_WORK).then(|| crate::editor::TOO_LONG.into()))
    }
    /// Forward, sideways and up at a sample.
    fn frame(&self, i: usize) -> [DVec3; 3] {
        let l = &self.line;
        let at = |i: i64| if self.looped { l[i.rem_euclid(l.len() as i64) as usize].at } else { l[i.clamp(0, l.len() as i64 - 1) as usize].at };
        let ahead = (at(i as i64 + 1) - at(i as i64 - 1)).normalize_or(DVec3::Z);
        // A line straight up keeps the side it came with.
        let side = (0..i).rev().step_by(2).take(64).map(|k| (at(k as i64 + 1) - at(k as i64 - 1)).normalize_or(DVec3::Z)).fold(DVec3::Y.cross(ahead), |s, a| if s.length() < 0.05 { DVec3::Y.cross(a) } else { s }).normalize_or(DVec3::X);
        let (a, b, f) = self.node(l[i].t);
        let side = DQuat::from_axis_angle(ahead, lerp(a.roll, b.roll, f).to_radians()) * side;
        [ahead, side, ahead.cross(side).normalize_or(DVec3::Y)]
    }
    pub fn blocks(&self, states: &States) -> Builder {
        let mut out = Builder::default();
        let l = &self.line;
        if l.is_empty() {
            return out;
        }
        if self.curve == Curve::Bresenham {
            for i in 0..l.len().max(2) - 1 {
                let j = (i + 1).min(l.len() - 1);
                // Only the points themselves count.
                if l[i].t.fract() == 0.0 {
                    let end = (j..l.len()).find(|j| l[*j].t.fract() == 0.0).unwrap_or(j);
                    let all: Vec<P> = thin(block(l[i].at), block(l[end].at)).collect();
                    let n = all.len().max(2) - 1;
                    all.iter().enumerate().for_each(|(k, p)| out.set(*p, self.state(lerp(l[i].t, l[end].t, k as f64 / n as f64), *p)));
                }
            }
            return out;
        }
        if self.profile == Profile::Clipboard {
            self.sweep(states, &mut out);
            return out;
        }
        let k = if self.fine { 2 } else { 1 };
        // Cell middles, in blocks.
        let flat = self.profile == Profile::Flat;
        let cells = near(l, |i| self.reach(i), f64::from(k));
        let frames: Vec<[DVec3; 3]> = if flat { (0..l.len()).map(|i| self.frame(i)).collect() } else { vec![] };
        let mut small: HashMap<P, (u8, f32)> = HashMap::new();
        for (s, all) in &cells.cells {
            for (i, (d, at)) in all.iter().enumerate().filter(|c| c.1.0 < f32::MAX) {
                let n = (*at as usize).min(l.len() - 1);
                let f = f64::from(*at) - n as f64;
                let next = &l[(n + 1).min(l.len() - 1)];
                let t = lerp(l[n].t, next.t, f);
                let r = self.radius(t) + 0.5;
                let c = block_at(*s, i);
                if flat {
                    let [ahead, side, up] = frames[if f > 0.5 { (n + 1).min(l.len() - 1) } else { n }];
                    let v = DVec3::new(f64::from(c[0]) + 0.5, f64::from(c[1]) + 0.5, f64::from(c[2]) + 0.5) / f64::from(k) - l[n].at.lerp(next.at, f);
                    let (across, along, high) = (v.dot(side), v.dot(ahead), v.dot(up));
                    // At corners the outer side is round.
                    let end = !self.looped && (*at <= 0.0 || f64::from(*at) >= (l.len() - 1) as f64);
                    let m = if k == 1 { up.abs().max_element() } else { 1.0 };
                    let deep = self.depth.abs().max(1.0) - 1.0;
                    let (low, top) = if self.depth < 0.0 { (-m / 2.0, m / 2.0 + deep) } else { (-m / 2.0 - deep, m / 2.0) };
                    if if end { along.abs() > 0.5 || across.abs() > r } else { across.hypot(along) > r } || high > top + 1e-6 || high <= low + 1e-6 {
                        continue;
                    }
                } else if f64::from(*d) >= r {
                    continue;
                }
                if k == 1 {
                    out.set(c, self.state(t, c));
                } else {
                    let e = small.entry(c.map(|v| v >> 1)).or_insert((0, t as f32));
                    e.0 |= super::fine::bit(c[0] & 1, c[1] & 1, c[2] & 1);
                }
            }
        }
        if k == 2 {
            let mut known: HashMap<u32, Option<Fine>> = HashMap::new();
            for (p, (cubes, t)) in small {
                let state = self.state(f64::from(t), p);
                match known.entry(state).or_insert_with(|| Fine::of(states, state)) {
                    Some(f) => f.state(cubes).into_iter().for_each(|s| out.set(p, s)),
                    None if cubes.count_ones() >= 4 => out.set(p, state),
                    None => {}
                }
            }
        }
        if k == 1 {
            self.spine(&mut out);
        }
        out
    }
    /// The line itself, without gaps where the profile is too thin for the block's middles.
    fn spine(&self, out: &mut Builder) {
        let mut last: Option<P> = None;
        for w in self.line.windows(2).filter(|w| self.radius(w[0].t) < 1.0) {
            for i in 0..=8 {
                let f = f64::from(i) / 8.0;
                let p = block(w[0].at.lerp(w[1].at, f));
                let t = lerp(w[0].t, w[1].t, f);
                if let Some(mut q) = last.filter(|q| *q != p) {
                    // DDA goes from side to side only.
                    for a in 0..3 {
                        if self.curve == Curve::Dda && q[a] != p[a] {
                            q[a] = p[a];
                            out.set(q, self.state(t, q));
                        }
                    }
                }
                if last.replace(p) != Some(p) && out.get(p).is_none() {
                    out.set(p, self.state(t, p));
                }
            }
        }
    }
    /// The clipboard drawn along the line: its z goes ahead and repeats, its x across.
    fn sweep(&self, states: &States, out: &mut Builder) {
        let Some(clip) = &self.clip else { return };
        let l = &self.line;
        let [w, h, d] = clip.size.map(f64::from);
        let half = w / 2.0;
        // Close by the way over the ground, so that a high clip follows the line too.
        let cells = near(l, |_| half.hypot(h) + 1.0, 1.0);
        let mut way = vec![0.0];
        l.windows(2).for_each(|w| way.push(way[way.len() - 1] + (w[1].at - w[0].at).length()));
        let blocks: HashMap<S, _> = clip.edit.sections.iter().map(|s| (s.at, s)).collect();
        let mut turned: [Turner<'_>; 4] = std::array::from_fn(|i| Turner::new(Turn::quarters(1, i as i32), states));
        for (s, all) in &cells.cells {
            for (i, (_, at)) in all.iter().enumerate().filter(|c| c.1.0 < f32::MAX) {
                let n = (*at as usize).min(l.len() - 1);
                let (f, next) = (f64::from(*at) - n as f64, (n + 1).min(l.len() - 1));
                let [ahead, ..] = self.frame(n);
                let flat = DVec3::new(ahead.x, 0.0, ahead.z).normalize_or(DVec3::Z);
                let side = DVec3::Y.cross(flat);
                let c = block_at(*s, i);
                let v = DVec3::new(f64::from(c[0]) + 0.5, f64::from(c[1]) + 0.5, f64::from(c[2]) + 0.5) - l[n].at.lerp(l[next].at, f);
                if !self.looped && (*at <= 0.0 || f64::from(*at) >= (l.len() - 1) as f64) && v.dot(flat).abs() > 0.5 {
                    continue;
                }
                let from = [v.dot(side) + half, v.y + 0.5, lerp(way[n], way[next], f).rem_euclid(d)].map(|v| (v + 1e-6).floor() as i32);
                if (0..3).any(|i| from[i] < 0 || from[i] >= clip.size[i]) {
                    continue;
                }
                let Some(state) = blocks.get(&section_of(from)).filter(|s| s.mask.get(index_in(from))).map(|s| s.states.get(index_in(from))) else { continue };
                if states.is(state, is::AIR) {
                    continue;
                }
                let quarter = if flat.z.abs() >= flat.x.abs() { if flat.z > 0.0 { 0 } else { 2 } } else if flat.x < 0.0 { 1 } else { 3 };
                out.set(c, turned[quarter].state(state));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::states::sample;
    fn at(x: i32, y: i32, z: i32) -> DVec3 {
        DVec3::new(f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5)
    }
    fn way(curve: Curve, nodes: &[DVec3], radius: f64, profile: Profile) -> Way {
        Way { curve, line: line(curve, nodes, false, 0.2, false), nodes: vec![Node::default(); nodes.len()], profile, state: 1, radius, depth: 1.0, looped: false, fine: false, clip: None }
    }
    #[test]
    fn curves_go_where_they_should() {
        let nodes = [at(0, 0, 0), at(20, 5, 0), at(30, 0, 20), at(5, 9, 25)];
        for c in Curve::ALL {
            let l = line(*c, &nodes, false, 0.2, false);
            assert!((l[0].at - nodes[0]).length() < 1e-6 && (l[l.len() - 1].at - nodes[3]).length() < 1e-6, "{c:?}");
            assert!(l.windows(2).all(|w| (w[1].at - w[0].at).length() < 0.9 && w[1].t > w[0].t), "{c:?}");
            if *c != Curve::Bezier {
                assert!(l.iter().any(|s| (s.at - nodes[1]).length() < 1e-6 && s.t == 1.0), "{c:?}");
            }
        }
        let many: Vec<DVec3> = (0..40).map(|i| at(i * 3, i % 5, 0)).collect();
        assert!((bezier(&many, 0.0) - many[0]).length() < 1e-6 && (bezier(&many, 1.0) - many[39]).length() < 1e-3);
        assert!((bezier(&many, 0.5).x - 59.0).abs() < 1.5);
        // As long as asked, and lowest in the middle.
        let l = line(Curve::Catenary, &[at(0, 0, 0), at(40, 0, 0)], false, 0.25, false);
        let long: f64 = l.windows(2).map(|w| (w[1].at - w[0].at).length()).sum();
        assert!((long - 50.0).abs() < 0.2, "{long}");
        assert!(l[l.len() / 2].at.y < -10.0);
    }
    #[test]
    fn thin_lines_hang_together() {
        let nodes = [at(0, 0, 0), at(17, 11, 5), at(3, 4, 30)];
        for (c, sides) in [(Curve::Bresenham, 3), (Curve::CatmullRom, 3), (Curve::Dda, 1)] {
            let e = way(c, &nodes, 0.0, Profile::Sphere).blocks(&sample()).finish("");
            let all: std::collections::HashSet<P> = e.sections.iter().flat_map(|s| s.mask.iter().map(|i| block_at(s.at, i))).collect();
            let mut seen = std::collections::HashSet::from([[0, 0, 0]]);
            let mut next = vec![[0, 0, 0]];
            while let Some(p) = next.pop() {
                for d in 0..27 {
                    let d = [d % 3 - 1, d / 3 % 3 - 1, d / 9 - 1];
                    let q: P = std::array::from_fn(|i| p[i] + d[i]);
                    if d.iter().map(|v| v * v).sum::<i32>() <= sides && all.contains(&q) && seen.insert(q) {
                        next.push(q);
                    }
                }
            }
            assert_eq!(seen.len(), all.len(), "{c:?}");
            assert!(all.contains(&[3, 4, 30]));
        }
    }
    #[test]
    fn profiles_have_their_width() {
        let s = sample();
        let nodes = [at(0, 0, 0), at(20, 0, 0)];
        let n = |p, r| way(Curve::Dda, &nodes, r, p).blocks(&s).finish("").blocks();
        assert_eq!((n(Profile::Sphere, 0.0), n(Profile::Flat, 2.0), n(Profile::Flat, 0.0)), (21, 21 * 5, 21));
        assert!(n(Profile::Spike, 3.0) < n(Profile::Sphere, 3.0) / 2);
        // Slopes have no holes: one block for every column.
        for y in [5, 9, 14] {
            let e = way(Curve::Dda, &[at(0, 0, 0), at(20, y, 0)], 2.0, Profile::Flat).blocks(&s).finish("");
            assert!((21 * 5..=21 * 5 + 12).contains(&e.blocks()), "{y} {}", e.blocks());
        }
        // Two materials share the way.
        let mut w = way(Curve::Dda, &nodes, 1.0, Profile::Sphere);
        w.nodes[1].block = Some(2);
        let e = w.blocks(&s).finish("");
        let of = |x: i32| e.sections.iter().flat_map(|s| s.mask.iter().map(|i| (block_at(s.at, i), s.states.get(i)))).filter(|(p, s)| (p[0] < 10) == (x < 10) && *s == 2).count();
        assert!(of(0) * 2 < of(20) && of(0) > 0);
        // Half blocks: a slope of stone gets slabs and stairs.
        let stones = super::super::fine::tests::stones();
        let mut w = way(Curve::Dda, &[at(0, 0, 0), at(20, 6, 0)], 1.0, Profile::Flat);
        w.fine = true;
        let e = w.blocks(&stones).finish("");
        assert!(e.sections.iter().flat_map(|s| s.mask.iter().map(|i| s.states.get(i))).any(|s| s > 4));
    }
    #[test]
    fn the_clipboard_is_drawn_along() {
        let mut b = Builder::default();
        // A wall of one with an edge of two on its x = 0 side.
        (0..3).for_each(|y| [(0, 2), (1, 1), (2, 1)].into_iter().for_each(|(x, s)| b.set([x, y, 0], s)));
        let mut w = way(Curve::Dda, &[at(0, 0, 0), at(0, 0, 10)], 0.0, Profile::Clipboard);
        w.clip = Some(Arc::new(Clip { edit: b.finish(""), size: [3, 3, 1], entities: vec![], biomes: None }));
        let out = w.blocks(&sample());
        assert_eq!((out.get([-1, 0, 5]), out.get([1, 2, 5]), out.get([2, 0, 5]), out.get([0, 0, 0])), (Some(2), Some(1), None, Some(1)));
    }
}
