//! Split wood. Each end and both long faces share the same broken edge.
use mod_api::ModelLoaderQuad;

pub const LOADER: &str = "civilization:split_firewood";
type Point = [f32; 3];

// Height, lateral offset and end splinter length, in model pixels. Start at
// the torn heartwood ridge. Only edges 4..8 carry the original bark.
const SECTION: [(f32, f32, f32); 12] = [
    (2.96, -0.26, 0.26),
    (2.68, 0.12, -0.09),
    (2.11, 0.49, 0.12),
    (1.63, 1.06, -0.13),
    (1.02, 1.65, 0.02),
    (0.32, 1.02, -0.09),
    (0., 0.09, 0.05),
    (0.18, -0.86, 0.),
    (0.78, -1.62, -0.14),
    (1.45, -1.29, 0.06),
    (2.06, -0.91, -0.06),
    (2.71, -0.61, 0.17),
];

pub fn bake(model: &str, out: &mut Vec<ModelLoaderQuad>) {
    // The item uses the exact single-piece mesh, centered for display.
    let count = model
        .trim_end_matches(".json")
        .rsplit_once('_')
        .and_then(|(_, n)| n.parse::<usize>().ok())
        .unwrap_or(0);
    let floor = if count == 0 { 6.55 } else { 0. };
    let count = count.clamp(1, super::loose::MAX as usize);
    for (i, (x, length)) in [(0.8, 14.4), (1.9, 13.5), (0.7, 13.), (1.4, 13.6)]
        .into_iter()
        .take(count)
        .enumerate()
    {
        let z = 8. + (i as f32 - (count - 1) as f32 * 0.5) * super::loose::PITCH;
        split(out, [x, floor, z], length, i);
    }
}

fn split(out: &mut Vec<ModelLoaderQuad>, [x, y, z]: Point, length: f32, variant: usize) {
    let mut face = |positions, uvs, texture: &str| {
        out.push(ModelLoaderQuad {
            positions,
            uvs,
            texture: texture.into(),
            cull: None,
            tint_index: -1,
            shade: true,
        })
    };
    // Rest the wood on the broad part of the curved bark. Keep the end
    // projection in tree coordinates so the rings still follow the bark.
    let (sin, cos) = [40_f32, -31., 46., -42.][variant].to_radians().sin_cos();
    let profile = SECTION.map(|(h, w, tear)| (cos * h - sin * w, sin * h + cos * w, tear));
    let bottom = profile.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
    let left = profile.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let right = profile
        .iter()
        .map(|p| p.1)
        .fold(f32::NEG_INFINITY, f32::max);
    let knot = [0.61, 0.34, 0.52, 0.43][variant];
    // Taper the section along the grain. The ridge bends around the knot
    // and falls away at the far end, without a separate branch glued on.
    let section = |t: f32, bend: f32, swell: f32| {
        profile.map(|(h, w, tear)| {
            let h = h - bottom;
            let w = 3.16 * ((w - left) / (right - left) - 0.5);
            let end = if t == 0. {
                -tear
            } else if t == 1. {
                tear
            } else {
                0.
            };
            let width = w * (1. - 0.09 * t + 0.04 * swell);
            let height = h * (1. - 0.08 * t) + swell * (1. - w.abs()).max(0.) * 0.15;
            [
                (x + length * t + end) / 16.,
                (y + height) / 16.,
                (z + width + bend * h / 3.) / 16.,
            ]
        })
    };
    let stations = [
        (0., 0., 0.),
        (knot - 0.15, -0.08, 0.),
        (knot, 0.15, 1.),
        (knot + 0.13, 0.04, 0.),
        (1., -0.16, 0.),
    ];
    let rings = stations.map(|(t, b, s)| section(t, b, s));
    let n = SECTION.len();
    for (k, pair) in rings.windows(2).enumerate() {
        let u = [0., 0.45, 0.61, 0.74, 1.];
        for i in 0..n {
            let j = (i + 1) % n;
            let (tex, row) = match i {
                0..=3 => ("grain", i),
                4..=7 => ("bark", i - 4),
                _ => ("grain", 11 - i),
            };
            let mut a = row as f32 / 4.;
            let mut b = (row + 1) as f32 / 4.;
            if i >= 8 {
                std::mem::swap(&mut a, &mut b);
            }
            face(
                [pair[0][i], pair[0][j], pair[1][j], pair[1][i]],
                [[u[k], a], [u[k], b], [u[k + 1], b], [u[k + 1], a]],
                tex,
            );
        }
    }

    // One end-grain projection across the whole cut, including the bark rim.
    let uv = SECTION.map(|(h, w, _)| [0.5 + w / 3.4, 1. - h / 3.]);
    for (k, t) in [(0, 0.), (rings.len() - 1, 1.)] {
        let center = [(x + length * t) / 16., (y + 1.32) / 16., z / 16.];
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b) = if k == 0 { (j, i) } else { (i, j) };
            face(
                [center, rings[k][a], rings[k][b], center],
                [[0.5, 0.56], uv[a], uv[b], [0.5, 0.56]],
                "end",
            );
        }
    }
}

#[test]
fn split_logs_have_closed_seams_and_valid_uvs() {
    for count in 0..=super::loose::MAX {
        let mut quads = vec![];
        let model = if count == 0 {
            "civilization:item/firewood".into()
        } else {
            format!("civilization:block/loose_firewood_{count}")
        };
        bake(&model, &mut quads);
        assert_eq!(quads.len(), SECTION.len() * 6 * usize::from(count.max(1)));
        let mut edges = std::collections::HashSet::new();
        for q in &quads {
            for uv in q.uvs {
                assert!(uv.iter().all(|v| (0.0..=1.0).contains(v)));
            }
            for p in q.positions {
                assert!(p.iter().all(|v| (0.0..=1.0).contains(v)));
            }
            let v = q.positions.map(|p| p.map(f32::to_bits));
            for i in 0..4 {
                let (a, b) = (v[i], v[(i + 1) % 4]);
                if a != b && !edges.remove(&(b, a)) {
                    assert!(edges.insert((a, b)));
                }
            }
        }
        assert!(!quads.is_empty() && edges.is_empty());
    }
}
