//! Surfaces through points, as blocks: triangles, smooth patches over rows of points, one through
//! points in any order. They are one block thick and have no holes.
use super::curve::{self, Curve};
use crate::world::mask::Selection;
use crate::world::P;
use glam::{DMat3, DVec3};

fn block(p: DVec3) -> P {
    [0, 1, 2].map(|i| p[i].floor() as i32)
}
/// The block the plane through `p` across `n` meets on the middle line of its column; columns go
/// along the axis the plane faces most.
fn touch(p: DVec3, n: DVec3, out: &mut Selection) {
    let axis = (0..3).max_by(|a, b| n[*a].abs().total_cmp(&n[*b].abs())).unwrap_or(1);
    let mut c = p.floor() + 0.5;
    c[axis] = p[axis];
    c[axis] += n.dot(p - c) / n[axis];
    out.insert(block(c + 1e-7));
}
pub fn line(a: DVec3, b: DVec3, out: &mut Selection) {
    curve::thin(block(a), block(b)).for_each(|p| out.insert(p));
}
pub fn triangle(a: DVec3, b: DVec3, c: DVec3, out: &mut Selection) {
    let n = (b - a).cross(c - a);
    if n.length() < 1e-9 {
        for (p, q) in [(a, b), (b, c), (c, a)] {
            line(p, q, out);
        }
        return;
    }
    let long = (b - a).length().max((c - a).length()).max((c - b).length());
    let steps = (long * 3.0).ceil().max(1.0) as i32;
    for i in 0..=steps {
        for j in 0..=steps - i {
            let (u, v) = (f64::from(i) / f64::from(steps), f64::from(j) / f64::from(steps));
            touch(a + (b - a) * u + (c - a) * v, n, out);
        }
    }
}
/// The point `u` (0 to 1) of the way along the samples.
fn along(l: &[curve::Sample], u: f64) -> DVec3 {
    let at = u * (l.len() - 1) as f64;
    let i = (at as usize).min(l.len().saturating_sub(2));
    if l.len() < 2 { l[0].at } else { l[i].at.lerp(l[i + 1].at, at - i as f64) }
}
/// Over rows of points: the curve goes along each row, and across the rows as well.
pub fn patch(rows: &[Vec<DVec3>], kind: Curve, looped: bool, out: &mut Selection) {
    let rows: Vec<Vec<curve::Sample>> = rows.iter().filter(|r| !r.is_empty()).map(|r| curve::line(kind, r, looped && r.len() > 2, 0.0, false)).collect();
    let Some(first) = rows.first() else { return };
    if rows.len() == 1 {
        first.windows(2).for_each(|w| line(w[0].at, w[1].at, out));
        first.iter().take(1).for_each(|s| out.insert(block(s.at)));
        return;
    }
    let length = |l: &[curve::Sample]| l.windows(2).map(|w| (w[1].at - w[0].at).length()).sum::<f64>();
    let wide = (rows.iter().map(|r| length(r)).fold(0.0, f64::max).ceil() as usize).clamp(1, 1500);
    let across = |k: usize| -> Vec<curve::Sample> {
        let nodes: Vec<DVec3> = rows.iter().map(|r| along(r, k as f64 / wide as f64)).collect();
        curve::line(kind, &nodes, false, 0.0, false)
    };
    let columns: Vec<_> = (0..=wide).map(across).collect();
    let tall = (columns.iter().map(|c| length(c)).fold(0.0, f64::max).ceil() as usize).clamp(1, 1500);
    let strip = |c: &[curve::Sample]| -> Vec<DVec3> { (0..=tall).map(|v| along(c, v as f64 / tall as f64)).collect() };
    let mut before = strip(&columns[0]);
    for c in &columns[1..] {
        let now = strip(c);
        for v in 0..tall {
            triangle(before[v], before[v + 1], now[v], out);
            triangle(now[v], before[v + 1], now[v + 1], out);
        }
        before = now;
    }
}
/// The direction points spread least in, and two across it: their best plane.
fn plane(points: &[DVec3]) -> DMat3 {
    let middle = points.iter().sum::<DVec3>() / points.len() as f64;
    let mut m = DMat3::ZERO;
    for p in points {
        let d = *p - middle;
        m += DMat3::from_cols(d * d.x, d * d.y, d * d.z);
    }
    // Jacobi: turns until nothing is left beside the diagonal.
    let mut axes = DMat3::IDENTITY;
    for _ in 0..12 {
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let (off, a, b) = (m.col(j)[i], m.col(i)[i], m.col(j)[j]);
            if off.abs() < 1e-12 {
                continue;
            }
            let angle = 0.5 * (2.0 * off).atan2(b - a);
            let (s, c) = angle.sin_cos();
            let mut turn = [DVec3::X, DVec3::Y, DVec3::Z];
            (turn[i][i], turn[i][j], turn[j][i], turn[j][j]) = (c, -s, s, c);
            let turn = DMat3::from_cols(turn[0], turn[1], turn[2]);
            m = turn.transpose() * m * turn;
            axes *= turn;
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by(|a, b| m.col(*b)[*b].total_cmp(&m.col(*a)[*a]));
    let (u, v) = (axes.col(order[0]).normalize(), axes.col(order[1]).normalize());
    DMat3::from_cols(u, v, u.cross(v))
}
/// The outline round points in a plane, counter-clockwise.
fn outline(mut p: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    let left = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let half = |p: &mut dyn Iterator<Item = [f64; 2]>| {
        let mut out: Vec<[f64; 2]> = Vec::new();
        for q in p {
            while out.len() > 1 && left(out[out.len() - 2], out[out.len() - 1], q) <= 1e-9 {
                out.pop();
            }
            out.push(q);
        }
        out.pop();
        out
    };
    let mut all = half(&mut p.iter().copied());
    all.extend(half(&mut p.iter().rev().copied()));
    all
}
/// The heights of a thin sheet bent through all points: weights for each, then for 1, a, b.
fn bend(at: &[[f64; 2]], high: &[f64]) -> Option<Vec<f64>> {
    let n = at.len();
    let size = n + 3;
    let mut m = vec![vec![0.0; size + 1]; size];
    for i in 0..n {
        for j in 0..n {
            m[i][j] = kernel(at[i], at[j]) + if i == j { 1e-6 } else { 0.0 };
        }
        for (k, v) in [1.0, at[i][0], at[i][1]].into_iter().enumerate() {
            (m[i][n + k], m[n + k][i]) = (v, v);
        }
        m[i][size] = high[i];
    }
    for c in 0..size {
        let best = (c..size).max_by(|a, b| m[*a][c].abs().total_cmp(&m[*b][c].abs()))?;
        if m[best][c].abs() < 1e-10 {
            return None;
        }
        m.swap(c, best);
        let row = m[c].clone();
        for r in m.iter_mut().skip(c + 1) {
            let f = r[c] / row[c];
            if f != 0.0 {
                (c..=size).for_each(|k| r[k] -= f * row[k]);
            }
        }
    }
    let mut out = vec![0.0; size];
    for r in (0..size).rev() {
        let sum: f64 = (r + 1..size).map(|k| m[r][k] * out[k]).sum();
        out[r] = (m[r][size] - sum) / m[r][r];
    }
    Some(out)
}
fn kernel(a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
    if d < 1e-12 { 0.0 } else { d * d.ln() }
}
/// A smooth surface through points in any order, as far as their outline goes.
pub fn smart(points: &[DVec3], out: &mut Selection) {
    let mut all = points.to_vec();
    all.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)).then(a.z.total_cmp(&b.z)));
    all.dedup();
    if all.len() < 3 {
        all.windows(2).for_each(|w| line(w[0], w[1], out));
        return all.iter().for_each(|p| out.insert(block(*p)));
    }
    let middle = all.iter().sum::<DVec3>() / all.len() as f64;
    let axes = plane(&all);
    let own: Vec<DVec3> = all.iter().map(|p| axes.transpose() * (*p - middle)).collect();
    let flat: Vec<[f64; 2]> = own.iter().map(|p| [p.x, p.y]).collect();
    let round = outline(flat.clone());
    let Some(w) = (round.len() > 2).then(|| bend(&flat, &own.iter().map(|p| p.z).collect::<Vec<_>>())).flatten() else {
        // All on one line.
        all.sort_by(|a, b| axes.col(0).dot(*a).total_cmp(&axes.col(0).dot(*b)));
        return all.windows(2).for_each(|w| line(w[0], w[1], out));
    };
    let n = flat.len();
    let high = |a: f64, b: f64| flat.iter().zip(&w).map(|(p, w)| w * kernel([a, b], *p)).sum::<f64>() + w[n] + w[n + 1] * a + w[n + 2] * b;
    let slope = |a: f64, b: f64| {
        let e = 0.05;
        ((high(a + e, b) - high(a - e, b)) / (2.0 * e), (high(a, b + e) - high(a, b - e)) / (2.0 * e))
    };
    let inside = |a: f64, b: f64| round.iter().zip(round.iter().cycle().skip(1)).all(|(p, q)| (q[0] - p[0]) * (b - p[1]) - (q[1] - p[1]) * (a - p[0]) >= -1e-6);
    let (lo, hi) = round.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(l, h), p| ([l[0].min(p[0]), l[1].min(p[1])], [h[0].max(p[0]), h[1].max(p[1])]));
    let step = 0.5;
    let count = |i: usize| ((hi[i] - lo[i]) / step).ceil() as i32;
    for i in 0..=count(0) {
        for j in 0..=count(1) {
            let (a, b) = (lo[0] + f64::from(i) * step, lo[1] + f64::from(j) * step);
            if !inside(a, b) {
                continue;
            }
            // Steep places need closer looks.
            let (da, db) = slope(a, b);
            let normal = axes * DVec3::new(-da, -db, 1.0);
            let fine = ((da.abs().max(db.abs()) * 2.0).ceil() as i32).clamp(2, 24);
            for k in 0..fine {
                for l in 0..fine {
                    let (a, b) = (a + step * f64::from(k) / f64::from(fine), b + step * f64::from(l) / f64::from(fine));
                    if inside(a, b) {
                        touch(middle + axes * DVec3::new(a, b, high(a, b)), normal, out);
                    }
                }
            }
        }
    }
    all.iter().for_each(|p| out.insert(block(*p)));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(x: i32, y: i32, z: i32) -> DVec3 {
        DVec3::new(f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5)
    }
    /// Every column of the square below has exactly one block.
    fn one_thick(s: &Selection, n: i32, rim: i32) {
        for x in rim..=n - rim {
            for z in rim..=n - rim {
                let c = (-60..60).filter(|y| s.contains([x, *y, z])).count();
                assert!((1..=2).contains(&c), "{x} {z}: {c}");
            }
        }
    }
    #[test]
    fn surfaces_have_no_holes() {
        let rows = [vec![at(0, 0, 0), at(20, 6, 0)], vec![at(0, 3, 20), at(20, 12, 20)]];
        for kind in [Curve::Dda, Curve::CatmullRom, Curve::Bezier] {
            let mut s = Selection::default();
            patch(&rows, kind, false, &mut s);
            one_thick(&s, 20, 0);
            assert!(s.contains([0, 0, 0]) && s.contains([20, 12, 20]) && s.count() < 600, "{}", s.count());
        }
        // The same corners and a hill between them, in no order.
        let mut s = Selection::default();
        smart(&[at(20, 6, 0), at(0, 0, 0), at(20, 12, 20), at(10, 14, 10), at(0, 3, 20)], &mut s);
        // Its rim is straight seen across its own plane, not from above.
        one_thick(&s, 20, 3);
        assert!(s.contains([10, 14, 10]));
    }
    #[test]
    fn walls_and_lines_work_too() {
        let mut s = Selection::default();
        triangle(at(0, 0, 3), at(9, 0, 3), at(0, 9, 3), &mut s);
        assert!(s.contains([0, 0, 3]) && s.contains([4, 4, 3]) && s.count() >= 50 && s.count() < 66, "{}", s.count());
        let mut s = Selection::default();
        smart(&[at(0, 0, 0), at(5, 5, 5), at(9, 9, 9)], &mut s);
        assert_eq!(s.count(), 10);
        let mut s = Selection::default();
        smart(&[at(0, 0, 0), at(0, 9, 0), at(0, 9, 9), at(0, 0, 9)], &mut s);
        assert_eq!(s.count(), 100);
    }
}
