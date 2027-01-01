//! A ridged hoof growing out of the trunk, shared by block and item.
use mod_api::ModelLoaderQuad;
use std::f32::consts::PI;

pub const LOADER: &str = "civilization:hoof_fungus";
// Hand-shaped from one end of the attachment to the other. Each sample
// controls outward growth and vertical lift in model pixels. Adjacent bands
// inherit the same bends, including the underside of the lip.
const EDGE: [(f32, f32); 17] = [
    (0., -0.18),
    (-0.12, -0.25),
    (-0.35, -0.22),
    (-0.26, 0.02),
    (0.25, 0.16),
    (0.54, 0.08),
    (0.39, -0.16),
    (0.02, -0.26),
    (-0.42, -0.14),
    (-0.28, 0.18),
    (0.12, 0.38),
    (0.2, 0.29),
    (-0.13, 0.12),
    (-0.45, 0.23),
    (-0.28, 0.45),
    (-0.12, 0.48),
    (0., 0.32),
];
const SEGMENTS: usize = EDGE.len() - 1;
type Point = [f32; 3];

// Successive growth shelves bulge out, then tuck back under the previous rim.
// The first 16 intervals sample successive rows of one continuous strip.
const PROFILE: &[(f32, f32)] = &[
    (0., 12.35),
    (0.26, 12.12),
    (0.40, 11.77),
    (0.48, 11.32),
    (0.50, 10.96),
    (0.48, 10.79),
    (0.61, 10.48),
    (0.69, 9.91),
    (0.70, 9.54),
    (0.68, 9.39),
    (0.79, 9.02),
    (0.87, 8.44),
    (0.89, 8.09),
    (0.88, 7.89),
    (0.97, 7.46),
    (1., 6.90),
    (0.99, 6.29),
    (0.94, 5.86),
    (0.71, 5.55),
    (0., 5.39),
];

fn arc(radius: f32, height: f32) -> [Point; SEGMENTS + 1] {
    std::array::from_fn(|i| {
        let angle = PI * (i as f32 / SEGMENTS as f32 - 0.5);
        let (s, c) = angle.sin_cos();
        let (growth, lift) = EDGE[i];
        // Offset the crown towards the fuller shoulder. Fade the scalloping
        // towards the centre so both poles remain single shared vertices.
        let outer = radius * radius;
        let x = 8. - 1.15 * (1. - outer) + s * (7.65 * radius + growth * outer);
        let depth = c.max(0.) * ((9.9 - 0.65 * s) * radius + growth * outer);
        let ripple = (4. * angle + height * 0.8).sin();
        let y = height + lift * radius + 0.29 * radius * ripple;
        [x / 16., y / 16., 1. - depth / 16.]
    })
}

pub fn bake(quads: &mut Vec<ModelLoaderQuad>) {
    for (row, pair) in PROFILE.windows(2).enumerate() {
        let [(r0, y0), (r1, y1)] = [pair[0], pair[1]];
        let previous = arc(r0, y0);
        let next = arc(r1, y1);
        let mut push = |mut positions: [Point; 4], mut uvs: [[f32; 2]; 4], texture: &str| {
            // At either pole the quad is a triangle. Keep three distinct
            // vertices first so the renderer can calculate a normal.
            if positions[0] == positions[1] {
                positions.rotate_left(1);
                uvs.rotate_left(1);
            }
            if positions[1] == positions[2] {
                positions.rotate_left(2);
                uvs.rotate_left(2);
            }
            quads.push(ModelLoaderQuad {
                positions,
                uvs,
                texture: texture.into(),
                cull: None,
                tint_index: -1,
                shade: texture != "cap",
            });
        };
        for i in 0..SEGMENTS {
            let face = [previous[i], previous[i + 1], next[i + 1], next[i]];
            if row < 16 {
                let u = i as f32 / SEGMENTS as f32;
                let v = (i + 1) as f32 / SEGMENTS as f32;
                let a = row as f32 / 16.;
                let b = (row + 1) as f32 / 16.;
                push(face, [[u, a], [v, a], [v, b], [u, b]], "cap");
            } else {
                push(face, face.map(|[x, _, z]| [x, z]), "pores");
            }
        }
        let back = [previous[0], next[0], next[SEGMENTS], previous[SEGMENTS]];
        push(back, back.map(|[x, y, _]| [x, 1. - y]), "cut");
    }
}

#[test]
fn cap_is_closed_and_inside_block() {
    // Every non-degenerate edge must have a matching opposite on its neighbour.
    let mut quads = Vec::new();
    bake(&mut quads);
    assert!(!quads.is_empty());
    let mut edges = std::collections::HashSet::new();
    for q in quads {
        for uv in q.uvs {
            assert!(uv.iter().all(|v| (0.0..=1.0).contains(v)));
        }
        for p in q.positions {
            assert!(p.iter().all(|v| (0.0..=1.0).contains(v)));
        }
        let vertices = q.positions.map(|p| p.map(f32::to_bits));
        for i in 0..4 {
            let (a, b) = (vertices[i], vertices[(i + 1) % 4]);
            if a != b && !edges.remove(&(b, a)) {
                assert!(edges.insert((a, b)));
            }
        }
    }
    assert!(edges.is_empty());
}
