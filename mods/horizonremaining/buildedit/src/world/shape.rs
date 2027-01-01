//! Changing a selection as a whole: larger, smaller, smoother, torn, its box, its hull.
use super::mask::{Mask, Selection};
use super::{Bounds, P, block_at, index_in, section_of};

/// A box of bits, a row of words along x for each y and z.
struct Grid {
    b: Bounds,
    words: usize,
    bits: Vec<u64>,
}
/// Bits a grid may have: 2 GiB of blocks in 256 MiB.
const MOST: u64 = 1 << 31;
impl Grid {
    fn new(b: Bounds) -> Option<Self> {
        let [x, y, z] = b.size().map(|v| v as usize);
        (b.volume() <= MOST).then(|| Self { b, words: x.div_ceil(64), bits: vec![0; x.div_ceil(64) * y * z] })
    }
    fn of(s: &Selection, pad: i32) -> Option<Self> {
        let (b, pad) = (s.bounds()?, pad.max(0));
        let mut g = Self::new(Bounds { min: b.min.map(|v| v - pad), max: b.max.map(|v| v + pad) })?;
        for (at, m) in s.sections() {
            for i in m.iter() {
                let p = block_at(at, i);
                let r = g.row(p[1], p[2]);
                let x = (p[0] - g.b.min[0]) as usize;
                g.bits[r + (x >> 6)] |= 1 << (x & 63);
            }
        }
        Some(g)
    }
    fn row(&self, y: i32, z: i32) -> usize {
        (((y - self.b.min[1]) * self.b.size()[2] + z - self.b.min[2]) as usize) * self.words
    }
    fn get(&self, p: P) -> bool {
        self.b.contains(p) && {
            let x = (p[0] - self.b.min[0]) as usize;
            self.bits[self.row(p[1], p[2]) + (x >> 6)] >> (x & 63) & 1 != 0
        }
    }
    fn rows(&self) -> impl Iterator<Item = (i32, i32)> + use<> {
        let b = self.b;
        (b.min[1]..=b.max[1]).flat_map(move |y| (b.min[2]..=b.max[2]).map(move |z| (y, z)))
    }
    fn selection(&self) -> Selection {
        let mut all: std::collections::HashMap<super::S, Mask> = Default::default();
        for (y, z) in self.rows() {
            let r = self.row(y, z);
            for (n, mut w) in self.bits[r..r + self.words].iter().copied().enumerate() {
                while w != 0 {
                    let p = [self.b.min[0] + (n * 64) as i32 + w.trailing_zeros() as i32, y, z];
                    all.entry(section_of(p)).or_insert(Mask::EMPTY).set(index_in(p), true);
                    w &= w - 1;
                }
            }
        }
        let mut out = Selection::default();
        all.into_iter().for_each(|(s, m)| out.put(s, m));
        out
    }
    /// Every block within `r` of a set one, by the brush's rule for a sphere.
    fn grown(&self, r: i32) -> Self {
        let mut out = Self { bits: self.bits.clone(), ..*self };
        let far = (f64::from(r) + 0.5).powi(2);
        // How far a row reaches along x, from a row so far off.
        let wide = |d: i32| (0..=r).rev().find(|x| f64::from(x * x + d) < far);
        let mut spread: Vec<Option<Vec<u64>>>;
        for (y, z) in self.rows() {
            let from = self.row(y, z);
            let row = &self.bits[from..from + self.words];
            if row.iter().all(|w| *w == 0) {
                continue;
            }
            spread = vec![None; r as usize + 1];
            for dy in -r..=r {
                for dz in -r..=r {
                    let (y, z) = (y + dy, z + dz);
                    let Some(w) = wide(dy * dy + dz * dz) else { continue };
                    if !(self.b.min[1]..=self.b.max[1]).contains(&y) || !(self.b.min[2]..=self.b.max[2]).contains(&z) {
                        continue;
                    }
                    let own = spread[w as usize].get_or_insert_with(|| {
                        (0..w).fold(row.to_vec(), |row, _| {
                            let at = |i: usize| row.get(i).copied().unwrap_or(0);
                            (0..row.len()).map(|i| row[i] | row[i] << 1 | row[i] >> 1 | if i > 0 { at(i - 1) >> 63 } else { 0 } | at(i + 1) << 63).collect()
                        })
                    });
                    let to = self.row(y, z);
                    out.bits[to..to + self.words].iter_mut().zip(own.iter()).for_each(|(a, b)| *a |= b);
                }
            }
        }
        out
    }
}

/// Growing goes over every row round every row: what would take minutes is not begun.
fn quick(s: &Selection, r: i32) -> bool {
    let (Some(b), r) = (s.bounds(), f64::from(r)) else { return false };
    let size = b.size().map(|v| f64::from(v) + r * 2.0 + 2.0);
    size[1] * size[2] * (size[0] / 64.0 + 1.0) * ((2.0 * r + 1.0).powi(2) + r * r / 2.0) < 6e9
}
pub fn expand(s: &Selection, r: i32) -> Option<Selection> {
    let r = r.max(0);
    if !quick(s, r) {
        return None;
    }
    Some(Grid::of(s, r)?.grown(r).selection())
}
pub fn shrink(s: &Selection, r: i32) -> Option<Selection> {
    let r = r.max(0);
    // Nothing is further inside than half its thinnest side.
    if s.bounds().is_none_or(|b| b.size().iter().any(|n| n / 2 < r)) {
        return Some(Selection::default());
    }
    if !quick(s, r) {
        return None;
    }
    // What is not selected grows.
    let mut g = Grid::of(s, r + 1)?;
    g.bits.iter_mut().for_each(|w| *w = !*w);
    let mut out = g.grown(r);
    out.bits.iter_mut().for_each(|w| *w = !*w);
    // Bits behind the end of a row belong to nothing.
    let used = out.b.size()[0] as usize & 63;
    if used != 0 {
        out.bits.iter_mut().skip(out.words - 1).step_by(out.words).for_each(|w| *w &= (1 << used) - 1);
    }
    Some(out.selection())
}
/// Blurred with a bell curve and cut again where it is above `threshold`.
pub fn smooth(s: &Selection, deviation: f64, threshold: f32) -> Option<Selection> {
    let r = (deviation * 3.0).ceil().max(1.0);
    let volume: f64 = s.bounds()?.size().iter().map(|v| f64::from(*v) + 2.0 * r).product();
    if volume > MOST as f64 / 8.0 || volume * r > 2e9 {
        return None;
    }
    let r = r as i32;
    let g = Grid::of(s, r)?;
    let bell: Vec<f32> = (-r..=r).map(|d| (-f64::from(d * d) / (2.0 * deviation * deviation)).exp() as f32).collect();
    let all: f32 = bell.iter().sum();
    let [w, h, d] = g.b.size().map(|v| v as usize);
    let mut f = vec![0f32; w * h * d];
    for (i, v) in f.iter_mut().enumerate() {
        let p = [i % w, i / (w * d), i / w % d];
        *v = f32::from(u8::from(g.get(std::array::from_fn(|k| g.b.min[k] + p[k] as i32))));
    }
    for (step, len) in [(1, w), (w, d), (w * d, h)] {
        let old = f.clone();
        f.iter_mut().enumerate().for_each(|(i, v)| {
            let at = (i / step % len) as i32;
            *v = bell.iter().enumerate().filter(|(n, _)| (0..len as i32).contains(&(at + *n as i32 - r))).map(|(n, b)| b * old[(i as i64 + (n as i64 - i64::from(r)) * step as i64) as usize]).sum::<f32>() / all;
        });
    }
    let mut out = Selection::default();
    f.iter().enumerate().filter(|(_, v)| **v > threshold).for_each(|(i, _)| out.insert([g.b.min[0] + (i % w) as i32, g.b.min[1] + (i / (w * d)) as i32, g.b.min[2] + (i / w % d) as i32]));
    Some(out)
}
/// Its surface pushed about by noise with features of `radius` blocks, up to `distance`.
pub fn distort(s: &Selection, radius: f32, distance: f32, seed: u64) -> Option<Selection> {
    let volume: f64 = s.bounds()?.size().iter().map(|v| f64::from(*v) + 2.0 * f64::from(distance.ceil())).product();
    if volume > 5e7 {
        return None;
    }
    let g = Grid::of(s, distance.ceil() as i32)?;
    let noise = crate::noise::Noise { scale: [radius.max(1.0); 3], seed: seed as _, ..Default::default() };
    let mut out = Selection::default();
    for (y, z) in g.rows() {
        for x in g.b.min[0]..=g.b.max[0] {
            // Three far apart places of one noise are three noises.
            let by = |k: f32| ((noise.at([x as f32 + k * 1000.0, y as f32 - k * 700.0, z as f32 + k * 300.0]) - 0.5) * 2.0 * distance).round() as i32;
            if g.get([x + by(0.0), y + by(1.0), z + by(2.0)]) {
                out.insert([x, y, z]);
            }
        }
    }
    Some(out)
}

/// Everything between the selected blocks: the blocks whose middle is in the convex hull.
pub fn hull(s: &Selection) -> Option<Selection> {
    type V = [i128; 3];
    let b = s.bounds().filter(|b| b.volume() <= MOST)?;
    // The outermost blocks of each row are enough; their eight corners make it a solid. Corners
    // are moved by a hair, so that no four of them lie on one plane.
    let mut rows: std::collections::HashMap<(i32, i32), (i32, i32)> = Default::default();
    for (at, m) in s.sections() {
        for i in m.iter() {
            let p = block_at(at, i);
            let r = rows.entry((p[1], p[2])).or_insert((p[0], p[0]));
            *r = (r.0.min(p[0]), r.1.max(p[0] ));
        }
    }
    const FINE: i128 = 1024;
    let mut corners: std::collections::BTreeSet<P> = Default::default();
    for ((y, z), (x0, x1)) in rows {
        for (dy, dz) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            corners.extend([[x0, y + dy, z + dz], [x1 + 1, y + dy, z + dz]]);
        }
    }
    let mut dice = 0x9E37_79B9_7F4A_7C15u64;
    let mut roll = || {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        dice
    };
    let mut points: Vec<V> = corners.into_iter().map(|p| std::array::from_fn(|i| i128::from(p[i] - b.min[i]) * FINE + i128::from(roll() % 7) - 3)).collect();
    // In any order, or the hull has too many faces on the way.
    (1..points.len()).rev().for_each(|i| points.swap(i, (roll() % (i as u64 + 1)) as usize));
    let sub = |a: V, b: V| -> V { std::array::from_fn(|i| a[i] - b[i]) };
    let cross = |a: V, b: V| -> V { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] };
    let dot = |a: V, b: V| -> i128 { (0..3).map(|i| a[i] * b[i]).sum() };
    let face = |a: usize, b: usize, c: usize, pts: &[V]| {
        let n = cross(sub(pts[b], pts[a]), sub(pts[c], pts[a]));
        ([a, b, c], n, dot(n, pts[a]))
    };
    // Four corners that make a body.
    let a = points[0];
    let i = (1..points.len()).find(|&i| points[i] != a)?;
    points.swap(1, i);
    let i = (2..points.len()).find(|&i| cross(sub(points[1], a), sub(points[i], a)) != [0; 3])?;
    points.swap(2, i);
    let n = cross(sub(points[1], a), sub(points[2], a));
    let i = (3..points.len()).find(|&i| dot(n, sub(points[i], a)) != 0)?;
    points.swap(3, i);
    let mut faces = Vec::new();
    for [p, q, r, o] in [[0, 1, 2, 3], [0, 1, 3, 2], [0, 2, 3, 1], [1, 2, 3, 0]] {
        let f = face(p, q, r, &points);
        faces.push(if dot(f.1, points[o]) > f.2 { face(p, r, q, &points) } else { f });
    }
    for i in 4..points.len() {
        let (seen, kept): (Vec<_>, Vec<_>) = faces.into_iter().partition(|f: &([usize; 3], V, i128)| dot(f.1, points[i]) > f.2);
        faces = kept;
        let edges: std::collections::HashSet<(usize, usize)> = seen.iter().flat_map(|f| [(f.0[0], f.0[1]), (f.0[1], f.0[2]), (f.0[2], f.0[0])]).collect();
        faces.extend(edges.iter().filter(|(a, b)| !edges.contains(&(*b, *a))).map(|&(a, b)| face(a, b, i, &points)));
    }
    let planes: Vec<([f64; 3], f64)> = faces
        .iter()
        .map(|f| {
            let n = f.1.map(|v| v as f64);
            let long = n.iter().map(|v| v * v).sum::<f64>().sqrt().max(1.0);
            // A middle on the very face is outside, or slanted hulls get a block too thick; the
            // margin is more than the corners were moved by.
            (n.map(|v| v / long), f.2 as f64 / long - 6.0)
        })
        .collect();
    let mut out = Selection::default();
    let fine = FINE as f64;
    for y in b.min[1]..=b.max[1] {
        for z in b.min[2]..=b.max[2] {
            let (mut lo, mut hi) = (0.5 * fine, (f64::from(b.size()[0]) - 0.5) * fine);
            let (py, pz) = ((f64::from(y - b.min[1]) + 0.5) * fine, (f64::from(z - b.min[2]) + 0.5) * fine);
            for (n, d) in &planes {
                let left = d - n[1] * py - n[2] * pz;
                if n[0].abs() < 1e-9 {
                    if left < 0.0 {
                        hi = f64::MIN;
                    }
                } else if n[0] > 0.0 {
                    hi = hi.min(left / n[0]);
                } else {
                    lo = lo.max(left / n[0]);
                }
            }
            let mut x = (lo / fine - 0.5).ceil() as i32;
            while f64::from(x) + 0.5 <= hi / fine {
                out.insert([x + b.min[0], y, z]);
                x += 1;
            }
        }
    }
    // No block of its own is ever lost to rounding.
    out.join(s.clone(), super::mask::Join::Add);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::super::mask::Join;
    use super::*;
    fn cube(a: i32, b: i32) -> Selection {
        Selection::of_box(Bounds::of([a; 3], [b; 3]))
    }
    #[test]
    fn what_would_take_minutes_is_not_begun() {
        let s = Selection::of_box(crate::world::Bounds::of([0; 3], [20, 9, 20]));
        let began = std::time::Instant::now();
        for n in [10_000, 1_000_000_000, i32::MAX] {
            assert!(expand(&s, n).is_none() && smooth(&s, f64::from(n), 0.5).is_none() && distort(&s, 4.0, n as f32, 1).is_none(), "{n}");
            _ = (shrink(&s, n), distort(&s, n as f32, 2.0, 1));
        }
        for n in [0, -7] {
            _ = (expand(&s, n), shrink(&s, n), smooth(&s, f64::from(n), 0.5), distort(&s, n as f32, n as f32, 1));
        }
        assert!(began.elapsed().as_secs() < 5);
    }
    #[test]
    fn growing_and_shrinking() {
        let one = Selection::of_box(Bounds::of([63, 5, -1], [63, 5, -1]));
        let ball = expand(&one, 2).unwrap();
        assert_eq!(ball.count(), 81);
        assert!(ball.contains([65, 5, -1]) && ball.contains([61, 5, -1]));
        assert_eq!(shrink(&ball, 2).unwrap().count(), 1);
        assert_eq!(shrink(&cube(0, 99), 3).unwrap().bounds(), Some(Bounds::of([3; 3], [96; 3])));
        assert_eq!(shrink(&cube(0, 9), 3).unwrap().count(), 64);
    }
    #[test]
    fn a_hull_fills_what_is_between() {
        let mut two = cube(0, 1);
        two.join(cube(20, 21), Join::Add);
        let h = hull(&two).unwrap();
        assert!(h.contains([10, 10, 10]) && !h.contains([0, 21, 0]) && (130..180).contains(&h.count()), "{}", h.count());
        assert_eq!(hull(&cube(-3, 6)).unwrap().count(), 1000);
        // One flat layer stays flat.
        let mut l = Selection::of_box(Bounds::of([0, 4, 0], [30, 4, 0]));
        l.join(Selection::of_box(Bounds::of([0, 4, 0], [0, 4, 30])), Join::Add);
        let l = hull(&l).unwrap();
        assert_eq!(l.bounds(), Some(Bounds::of([0, 4, 0], [30, 4, 30])));
        assert!((450..=530).contains(&l.count()), "{}", l.count());
    }
    #[test]
    fn smoothing_rounds_and_distorting_keeps_about_the_size() {
        let s = smooth(&cube(0, 15), 1.5, 0.5).unwrap();
        assert!(!s.contains([0, 0, 0]) && s.contains([8, 8, 0]) && s.count() > 3500);
        let d = distort(&cube(0, 29), 6.0, 2.0, 1).unwrap().count();
        assert!((22_000..32_000).contains(&d), "{d}");
    }
}
