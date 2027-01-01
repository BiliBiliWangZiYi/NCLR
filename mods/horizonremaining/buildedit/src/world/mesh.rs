//! The outside faces of a selection as rectangles, one section at a time.
use super::{Bounds, S};
use super::mask::{Mask, Selection};

/// One rectangle: its lowest block, and `face | (w - 1) << 3 | (h - 1) << 7`. Faces: 0 -y, 1 +y,
/// 2 -z, 3 +z, 4 -x, 5 +x; w runs along x (z on the x faces), h along the other axis.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)]
pub struct Quad {
    pub at: [i32; 3],
    pub shape: u32,
}

/// Which way the faces of a [`Quad`] look, by their numbers.
pub const SIDES: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// Rows of 16 planes: `planes[p][v]` bit u.
fn merge(s: S, face: u32, planes: &mut [[u16; 16]; 16], out: &mut Vec<Quad>) {
    for (p, plane) in planes.iter_mut().enumerate() {
        for v in 0..16 {
            while plane[v] != 0 {
                let u = plane[v].trailing_zeros();
                let w = (plane[v] >> u).trailing_ones();
                let run = (((1u32 << w) - 1) << u) as u16;
                let mut h = 0;
                while v + h < 16 && plane[v + h] & run == run {
                    plane[v + h] &= !run;
                    h += 1;
                }
                let (u, v, p) = (u as i32, v as i32, p as i32);
                let local = match face {
                    0 | 1 => [u, p, v],
                    2 | 3 => [u, v, p],
                    _ => [p, v, u],
                };
                out.push(Quad { at: std::array::from_fn(|i| s[i] * 16 + local[i]), shape: face | (w - 1) << 3 | (h as u32 - 1) << 7 });
            }
        }
    }
}

/// The faces of section `s` towards blocks that are not selected.
pub fn section(sel: &Selection, s: S, out: &mut Vec<Quad>) {
    let Some(m) = sel.section(s) else { return };
    let beside = |d: S| sel.section([s[0] + d[0], s[1] + d[1], s[2] + d[2]]).map(|m| &**m).unwrap_or(&Mask::EMPTY);
    let (down, up, north, south, west, east) = (beside([0, -1, 0]), beside([0, 1, 0]), beside([0, 0, -1]), beside([0, 0, 1]), beside([-1, 0, 0]), beside([1, 0, 0]));
    if [m as &Mask, down, up, north, south, west, east].iter().all(|m| m.is_full()) {
        return;
    }
    let mut f = Box::new([[[0u16; 16]; 16]; 6]);
    for y in 0..16 {
        for z in 0..16 {
            let row = m.row(y, z);
            if row == 0 {
                continue;
            }
            f[0][y][z] = row & !if y > 0 { m.row(y - 1, z) } else { down.row(15, z) };
            f[1][y][z] = row & !if y < 15 { m.row(y + 1, z) } else { up.row(0, z) };
            f[2][z][y] = row & !if z > 0 { m.row(y, z - 1) } else { north.row(y, 15) };
            f[3][z][y] = row & !if z < 15 { m.row(y, z + 1) } else { south.row(y, 0) };
            let west_open = row & !(row << 1 | west.row(y, z) >> 15);
            let east_open = row & !(row >> 1 | east.row(y, z) << 15);
            for x in 0..16 {
                f[4][x][y] |= (west_open >> x & 1) << z;
                f[5][x][y] |= (east_open >> x & 1) << z;
            }
        }
    }
    for (face, planes) in f.iter_mut().enumerate() {
        merge(s, face as u32, planes, out);
    }
}

/// The faces of a box, in squares of at most 16.
fn of_box(b: Bounds) -> Vec<Quad> {
    let mut out = Vec::new();
    for face in 0..6u32 {
        let (axis, u, v) = [(1, 0, 2), (2, 0, 1), (0, 2, 1)][face as usize / 2];
        for q in (b.min[v]..=b.max[v]).step_by(16) {
            for p in (b.min[u]..=b.max[u]).step_by(16) {
                let mut at = [0; 3];
                (at[axis], at[u], at[v]) = (if face & 1 == 0 { b.min[axis] } else { b.max[axis] }, p, q);
                let long = |from: i32, axis: usize| (b.max[axis] - from).min(15) as u32;
                out.push(Quad { at, shape: face | long(p, u) << 3 | long(q, v) << 7 });
            }
        }
    }
    out
}
/// The whole selection, on all cores.
pub fn build(sel: &Selection) -> Vec<Quad> {
    if let Some(b) = sel.bounds().filter(|b| b.volume() == sel.count()) {
        return of_box(b);
    }
    let sections: Vec<S> = sel.sections().map(|(s, _)| s).collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    if sections.len() < 256 {
        let mut out = Vec::new();
        sections.iter().for_each(|s| section(sel, *s, &mut out));
        return out;
    }
    std::thread::scope(|scope| {
        let parts: Vec<_> = sections
            .chunks(sections.len().div_ceil(threads))
            .map(|part| {
                scope.spawn(move || {
                    let mut out = Vec::new();
                    part.iter().for_each(|s| section(sel, *s, &mut out));
                    out
                })
            })
            .collect();
        parts.into_iter().flat_map(|p| p.join().unwrap_or_default()).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Blocks' faces the quads cover.
    fn area(q: &[Quad]) -> u32 {
        q.iter().map(|q| ((q.shape >> 3 & 15) + 1) * ((q.shape >> 7 & 15) + 1)).sum()
    }
    #[test]
    fn only_outside_faces_are_covered_once() {
        let b = Bounds::of([-5, 60, 3], [40, 90, 33]);
        let [x, y, z] = b.size();
        let mut s = Selection::of_box(b);
        assert_eq!(area(&build(&s)), (2 * (x * y + y * z + x * z)) as u32);
        assert_eq!(build(&s).len(), 2 * (3 * 2 + 2 * 2 + 3 * 2));
        // One block taken out of the middle shows its six neighbours' faces.
        s.join(Selection::of_box(Bounds::of([16, 70, 16], [16, 70, 16])), super::super::mask::Join::Subtract);
        assert_eq!(area(&build(&s)), (2 * (x * y + y * z + x * z)) as u32 + 6);
    }
}
