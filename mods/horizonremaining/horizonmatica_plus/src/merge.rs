//! Coloured cells of a section as few rectangles as a simple greedy walk finds.

use crate::overlay::SIDES;

/// One side of the box of blocks `lo..hi` (one block thick along the side's axis).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// Index into `SIDES`.
    pub side: usize,
    pub lo: [i32; 3],
    pub hi: [i32; 3],
    pub argb: u32,
}

/// The index of a section-local cell in the 4096 given to `rects`.
pub fn cell(p: [usize; 3]) -> usize {
    p[1] << 8 | p[2] << 4 | p[0]
}

/// The outer faces of the coloured `cells` of the section at `base`: none between two cells of one
/// colour, and neighbouring faces of one colour in one rectangle.
pub fn rects(base: [i32; 3], cells: &[Option<u32>]) -> Vec<Rect> {
    let mut out = Vec::new();
    if cells.iter().all(Option::is_none) {
        return out;
    }
    for (side, step) in SIDES.iter().enumerate() {
        let axis = step.iter().position(|&v| v != 0).unwrap_or(0);
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for d in 0..16usize {
            let at = |i: usize, j: usize| {
                let mut p = [0usize; 3];
                (p[axis], p[u], p[v]) = (d, i, j);
                p
            };
            let mut open = [[None::<u32>; 16]; 16];
            for (j, row) in open.iter_mut().enumerate() {
                for (i, slot) in row.iter_mut().enumerate() {
                    let p = at(i, j);
                    let own = cells[cell(p)];
                    let next = d as i32 + step[axis];
                    let covered = (0..16).contains(&next) && {
                        let mut n = p;
                        n[axis] = next as usize;
                        cells[cell(n)] == own
                    };
                    *slot = own.filter(|_| !covered);
                }
            }
            for j in 0..16 {
                for i in 0..16 {
                    let Some(argb) = open[j][i] else { continue };
                    let wide = (i..16).take_while(|&x| open[j][x] == Some(argb)).count();
                    let tall = (j..16).take_while(|&y| (i..i + wide).all(|x| open[y][x] == Some(argb))).count();
                    for row in &mut open[j..j + tall] {
                        row[i..i + wide].fill(None);
                    }
                    let lo = at(i, j);
                    let mut size = [1; 3];
                    (size[u], size[v]) = (wide as i32, tall as i32);
                    let lo = [0, 1, 2].map(|a| base[a] + lo[a] as i32);
                    out.push(Rect { side, lo, hi: [0, 1, 2].map(|a| lo[a] + size[a]), argb });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_has_six_faces_and_two_colours_stay_apart() {
        let mut cells = vec![None; 4096];
        for y in 2..5 {
            for z in 0..16 {
                for x in 3..7 {
                    cells[cell([x, y, z])] = Some(7);
                }
            }
        }
        let r = rects([16, 0, -16], &cells);
        assert_eq!(r.len(), 6);
        assert!(r.contains(&Rect { side: 1, lo: [19, 4, -16], hi: [23, 5, 0], argb: 7 }));
        cells[cell([7, 2, 0])] = Some(9);
        assert_eq!(rects([0; 3], &cells).iter().filter(|r| r.argb == 9).count(), 6);
    }
}
