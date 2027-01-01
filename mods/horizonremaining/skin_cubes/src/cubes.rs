//! An outer skin layer turned into real cubes, one per painted texel.
//!
//! The layer's box is cut into a grid of one texel cells, as many as the body part under it has.
//! A painted texel fills the cell of the surface it is on: on an edge of the box the two faces
//! share one cell, so the cubes stay square all the way round. The grid is then stretched a little
//! about the box's middle, which lifts the cubes off the body while their inner half stays in it.

/// A quad: corners as x, y, z, u, v (model units, one per texel; UVs of the whole skin).
#[derive(Clone, Copy, Debug)]
pub struct Quad {
    pub normal: [f32; 3],
    pub corners: [[f32; 5]; 4],
}

/// The box a part's faces span.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Bounds {
    pub const EMPTY: Bounds = Bounds { min: [f32::MAX; 3], max: [f32::MIN; 3] };

    pub fn add(&mut self, corners: &[[f32; 5]; 4]) {
        for corner in corners {
            for axis in 0..3 {
                self.min[axis] = self.min[axis].min(corner[axis]);
                self.max[axis] = self.max[axis].max(corner[axis]);
            }
        }
    }
}

/// A texel this transparent makes no cube (alpha of 0 to 255).
const ALPHA_CUTOFF: u8 = 8;

type V = [f32; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn place(quad: &Quad, k: usize) -> V {
    [quad.corners[k][0], quad.corners[k][1], quad.corners[k][2]]
}

/// The side a quad turns to against its stored normal. The game lights a quad by it, so the
/// cubes have to turn as the faces they come from.
fn winding(quad: &Quad) -> f32 {
    dot(cross(sub(place(quad, 1), place(quad, 0)), sub(place(quad, 2), place(quad, 1))), quad.normal)
        .signum()
}

/// A face read as a rectangle of texels: its corners at (u0, v0), (u1, v0) and (u0, v1).
struct Texels {
    wide: i32,
    high: i32,
    at: [V; 3],
    uv: [f32; 2],
    inflate: f32,
}

fn texels(face: &Quad, size: usize) -> Option<Texels> {
    let (mut u0, mut u1, mut v0, mut v1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for c in &face.corners {
        (u0, u1, v0, v1) = (u0.min(c[3]), u1.max(c[3]), v0.min(c[4]), v1.max(c[4]));
    }
    let wide = ((u1 - u0) * size as f32).round() as i32;
    let high = ((v1 - v0) * size as f32).round() as i32;
    if !(1..=32).contains(&wide) || !(1..=32).contains(&high) {
        return None;
    }
    let corner = |u: f32, v: f32| {
        face.corners
            .iter()
            .find(|c| (c[3] - u).abs() < 1e-4 && (c[4] - v).abs() < 1e-4)
            .map(|c| [c[0], c[1], c[2]])
    };
    let at = [corner(u0, v0)?, corner(u1, v0)?, corner(u0, v1)?];
    let length = |a: V| dot(a, a).sqrt();
    // How much larger than the body the vanilla layer is. A limb cut in half to bend has a
    // height that does not say it, so the larger of the two answers is kept.
    let inflate = ((length(sub(at[1], at[0])) - wide as f32) * 0.5)
        .max((length(sub(at[2], at[0])) - high as f32) * 0.5)
        .clamp(0.0, 0.6);
    Some(Texels { wide, high, at, uv: [u0, v0], inflate })
}

/// How much the grid is stretched on each axis, for a part of `cells` texels: the sizes 3D Skin
/// Layers starts with. A head stands out the most; the body barely widens, so the arms beside it
/// don't sink into it, and nothing grows much in length, so the joints stay where they are.
fn stretch(cells: [i32; 3]) -> V {
    if cells == [8, 8, 8] {
        [1.18; 3]
    } else {
        [if cells[0] >= 8 { 1.05 } else { 1.15 }, 1.035, 1.15]
    }
}

/// The cubes of an outer layer, from a `size` by `size` RGBA skin. `faces` are all the faces of
/// one box, each with the number of the piece it is on (a limb that bends has two); every quad
/// comes back with the piece it goes to. `None` when a face is not a rectangle of texels.
pub fn cubes(faces: &[(usize, Quad)], bounds: &Bounds, skin: &[u8], size: usize) -> Option<Vec<(usize, Quad)>> {
    if skin.len() < size * size * 4 || faces.is_empty() {
        return None;
    }
    let read: Vec<Texels> = faces.iter().map(|(_, face)| texels(face, size)).collect::<Option<_>>()?;
    let inflate = read.iter().fold(0.0f32, |most, t| most.max(t.inflate));
    let cells: [i32; 3] = std::array::from_fn(|k| (bounds.max[k] - bounds.min[k] - 2.0 * inflate).round() as i32);
    if cells.iter().any(|n| !(1..=32).contains(n)) {
        return None;
    }
    // Each filled cell: the piece it is on and the middle of its texel. A map that keeps its
    // order, so the same skin always gives the same model.
    let mut filled = std::collections::BTreeMap::<[i32; 3], (usize, [f32; 2])>::new();
    let step = 1.0 / size as f32;
    for ((piece, _), t) in faces.iter().zip(&read) {
        let [a, b, c] = t.at;
        for j in 0..t.high {
            for i in 0..t.wide {
                let x = (t.uv[0] * size as f32).round() as usize + i as usize;
                let y = (t.uv[1] * size as f32).round() as usize + j as usize;
                if x >= size || y >= size || skin[(y * size + x) * 4 + 3] <= ALPHA_CUTOFF {
                    continue;
                }
                let (s, u) = ((i as f32 + 0.5) / t.wide as f32, (j as f32 + 0.5) / t.high as f32);
                let cell = std::array::from_fn(|k| {
                    let p = a[k] + (b[k] - a[k]) * s + (c[k] - a[k]) * u;
                    let along = (p - bounds.min[k]) / (bounds.max[k] - bounds.min[k]);
                    ((along * cells[k] as f32).floor() as i32).clamp(0, cells[k] - 1)
                });
                let middle = [t.uv[0] + (i as f32 + 0.5) * step, t.uv[1] + (j as f32 + 0.5) * step];
                filled.entry(cell).or_insert((*piece, middle));
            }
        }
    }
    let wound = winding(&faces[0].1);
    let stretched = stretch(cells);
    // Where the line `n` of the grid is on an axis.
    let line = |k: usize, n: i32| {
        let centre = (bounds.min[k] + bounds.max[k]) * 0.5;
        centre + (n as f32 - cells[k] as f32 * 0.5) * stretched[k]
    };
    let mut out = Vec::new();
    for (cell, (piece, uv)) in &filled {
        for axis in 0..3 {
            for side in [-1, 1] {
                let mut next = *cell;
                next[axis] += side;
                // Nothing to see against another cube of the piece, nor towards the inside of
                // the body.
                let beside = filled.get(&next).is_some_and(|n| n.0 == *piece);
                let inside = (0..3).all(|k| next[k] > 0 && next[k] < cells[k] - 1);
                if beside || inside {
                    continue;
                }
                let (one, two) = ((axis + 1) % 3, (axis + 2) % 3);
                let corners = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(a, b)| {
                    let mut p = [0.0; 3];
                    p[axis] = line(axis, cell[axis] + i32::from(side > 0));
                    p[one] = line(one, cell[one] + a);
                    p[two] = line(two, cell[two] + b);
                    [p[0], p[1], p[2], uv[0], uv[1]]
                });
                let mut normal = [0.0; 3];
                normal[axis] = side as f32;
                let mut quad = Quad { normal, corners };
                if winding(&quad) != wound {
                    quad.corners.reverse();
                }
                out.push((*piece, quad));
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hat: the six faces of a box 0.5 larger than a head, with the UVs of the hat.
    fn hat() -> Vec<(usize, Quad)> {
        let (l, h, b) = (-4.5, 4.5, 8.5);
        // Each face: normal, then the corners at (u0, v0), (u1, v0), (u1, v1), (u0, v1), and the
        // texel its rectangle starts at.
        let faces: [([f32; 3], [V; 4], (i32, i32)); 6] = [
            ([0.0, 0.0, -1.0], [[l, -b, l], [h, -b, l], [h, 0.5, l], [l, 0.5, l]], (40, 8)),
            ([0.0, 0.0, 1.0], [[h, -b, h], [l, -b, h], [l, 0.5, h], [h, 0.5, h]], (56, 8)),
            ([-1.0, 0.0, 0.0], [[l, -b, h], [l, -b, l], [l, 0.5, l], [l, 0.5, h]], (32, 8)),
            ([1.0, 0.0, 0.0], [[h, -b, l], [h, -b, h], [h, 0.5, h], [h, 0.5, l]], (48, 8)),
            ([0.0, -1.0, 0.0], [[l, -b, h], [h, -b, h], [h, -b, l], [l, -b, l]], (40, 0)),
            ([0.0, 1.0, 0.0], [[l, 0.5, h], [h, 0.5, h], [h, 0.5, l], [l, 0.5, l]], (48, 0)),
        ];
        faces
            .into_iter()
            .map(|(normal, at, (x, y))| {
                let uv = [(x, y), (x + 8, y), (x + 8, y + 8), (x, y + 8)];
                let corners = std::array::from_fn(|k| {
                    [at[k][0], at[k][1], at[k][2], uv[k].0 as f32 / 64.0, uv[k].1 as f32 / 64.0]
                });
                (0, Quad { normal, corners })
            })
            .collect()
    }

    fn bounds() -> Bounds {
        Bounds { min: [-4.5, -8.5, -4.5], max: [4.5, 0.5, 4.5] }
    }

    fn skin(painted: &[(usize, usize)]) -> Vec<u8> {
        let mut skin = vec![0; 64 * 64 * 4];
        for (x, y) in painted {
            skin[(y * 64 + x) * 4 + 3] = 255;
        }
        skin
    }

    fn make(painted: &[(usize, usize)]) -> Vec<Quad> {
        cubes(&hat(), &bounds(), &skin(painted), 64).unwrap().into_iter().map(|q| q.1).collect()
    }

    #[test]
    fn a_lone_texel_is_a_square_cube() {
        let out = make(&[(43, 11)]);
        // All six sides: its inner one is still outside the grid's inside.
        assert!((5..=6).contains(&out.len()), "{}", out.len());
        for axis in 0..3 {
            let all: Vec<f32> = out.iter().flat_map(|q| q.corners.map(|c| c[axis])).collect();
            let span = all.iter().copied().fold(f32::MIN, f32::max) - all.iter().copied().fold(f32::MAX, f32::min);
            assert!((span - 1.18).abs() < 1e-3, "{span}");
        }
    }

    #[test]
    fn every_quad_is_flat_on_one_axis_with_no_slant() {
        let all: Vec<(usize, usize)> = (32..64).flat_map(|x| (8..16).map(move |y| (x, y))).collect();
        for q in make(&all) {
            let flat = (0..3).filter(|&k| q.corners.iter().all(|c| (c[k] - q.corners[0][k]).abs() < 1e-4));
            assert_eq!(flat.count(), 1);
        }
    }

    #[test]
    fn two_faces_share_the_cube_on_their_edge() {
        // The front face's first column and the side's last one are the same cells.
        let front = make(&[(40, 11)]);
        let both = make(&[(40, 11), (39, 11)]);
        assert_eq!(front.len(), both.len());
    }

    #[test]
    fn neighbours_hide_the_sides_between_them() {
        let one = make(&[(43, 11)]).len();
        assert_eq!(make(&[(43, 11), (44, 11)]).len(), 2 * one - 2);
    }

    #[test]
    fn cubes_turn_as_the_faces_they_come_from() {
        let mut flipped = hat();
        flipped.iter_mut().for_each(|(_, q)| q.corners.reverse());
        for faces in [hat(), flipped] {
            let wound = winding(&faces[0].1);
            let out = cubes(&faces, &bounds(), &skin(&[(40, 8), (47, 15), (50, 3)]), 64).unwrap();
            assert!(!out.is_empty() && out.iter().all(|(_, q)| winding(q) == wound));
        }
    }

    #[test]
    fn an_unpainted_layer_draws_nothing_and_an_odd_one_is_kept() {
        assert!(make(&[]).is_empty());
        let mut odd = hat();
        odd[0].1.corners.iter_mut().for_each(|c| c[3] = 0.5);
        assert!(cubes(&odd, &bounds(), &skin(&[]), 64).is_none());
        assert!(cubes(&hat(), &bounds(), &[0; 4], 64).is_none());
    }
}
