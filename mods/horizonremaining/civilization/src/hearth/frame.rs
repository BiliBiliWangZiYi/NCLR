//! Tripod of split branches. Each end is a ring perpendicular to the branch.
use super::*;

pub const LOADER: &str = "civilization:hearth_frame";
type Point = [f32; 3];

fn branch(out: &mut Vec<ModelLoaderQuad>, a: Point, b: Point, width: f32, bark: &str) {
    let [x, y, z] = std::array::from_fn(|i| b[i] - a[i]);
    let run = x.hypot(z);
    let len = run.hypot(y);
    let u = [z / run, 0., -x / run];
    let v = [-x * y / run / len, run / len, -z * y / run / len];
    let ring = |p: Point, r: f32| {
        [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
            .map(|(s, t)| std::array::from_fn(|i| (p[i] + r * (s * u[i] + t * v[i])) / 16.))
    };
    let lo = ring(a, width * 0.5);
    let hi = ring(b, width * 0.41);
    let mut face = |positions, texture: &str, w: f32, h: f32| {
        out.push(ModelLoaderQuad {
            positions,
            texture: texture.into(),
            cull: None,
            tint_index: -1,
            shade: true,
            uvs: [[0., h], [w, h], [w, 0.], [0., 0.]],
        })
    };
    face([lo[3], lo[2], lo[1], lo[0]], "end", 1., 1.);
    face(hi, "end", 1., 1.);
    for i in 0..4 {
        let j = (i + 1) % 4;
        face([lo[i], lo[j], hi[j], hi[i]], bark, width / 8., 1.);
    }
}

pub fn bake(out: &mut Vec<ModelLoaderQuad>) {
    // Paired sticks around three feet leave the middle open on all sides.
    for (a, b, w, tex) in [
        // Low crossed sleepers support the feet without closing the front.
        ([1.2, 0.69, 3.3], [14.9, 0.69, 4.1], 1.46, "dark"),
        ([1.1, 0.83, 11.6], [14.6, 0.83, 12.9], 1.78, "oak"),
        ([2.2, 1.73, 1.1], [4.1, 1.84, 14.5], 1.35, "oak"),
        ([13.8, 1.59, 2.], [12.0, 1.86, 14.9], 1.24, "dark"),
        ([4.9, 0.47, 2.1], [11.1, 0.47, 1.8], 0.94, "pale"),
        ([2.1, 0.6, 4.4], [9.6, 12.6, 8.5], 2.1, "oak"),
        ([3.6, 0.4, 2.9], [8.2, 11.4, 9.3], 1.45, "dark"),
        ([13.8, 0.6, 4.3], [6.9, 13.3, 9.6], 2.0, "dark"),
        ([12.0, 0.45, 2.9], [8.4, 10.8, 7.8], 1.4, "pale"),
        ([8.6, 0.6, 14.2], [7.3, 12.7, 6.6], 2.1, "oak"),
        ([6.6, 0.45, 13.7], [8.9, 11.9, 7.5], 1.5, "dark"),
        ([4.4, 4.3, 5.8], [3.6, 7.2, 7.4], 0.85, "oak"),
        ([11.0, 5.8, 6.5], [12.1, 8.5, 6.2], 0.8, "dark"),
        ([8.2, 4.4, 11.8], [10.3, 6.8, 12.1], 0.8, "oak"),
    ] {
        branch(out, a, b, w, tex);
    }
}

pub fn contents(e: &mut BlockEntitySubmitEvent) {
    let Some(k) = KEYS.get() else { return };
    let fire = Fire::read(&e.entity.nbt);
    let Some(tinder) = fire.tinder.key(k) else {
        return;
    };
    let d = &mut *e.draw;
    if fire.bark {
        d.push();
        d.translate([0.5, 0.062, 0.5]);
        d.rotate_about([0., 1., 0.], -23., [0.; 3]);
        d.scale([0.58, 0.36, 0.58]);
        d.item(&ItemStack::of(k.bark), ItemDisplayContext::None, None, 0);
        d.pop();
    }
    let lift = if fire.bark { 0.08 } else { 0. };
    let loose = matches!(fire.tinder, Tinder::Fluff | Tinder::Nest);
    draw_tinder(d, tinder, loose, lift);
    d.keep();
}

pub(crate) fn draw_tinder(
    d: &mut dyn BlockEntityDrawContext,
    tinder: ItemKey,
    loose: bool,
    lift: f32,
) {
    for i in 0..if loose { 3 } else { 1 } {
        d.push();
        d.translate([0.5, lift + if loose { 0.145 } else { 0.11 }, 0.5]);
        d.rotate_about([0., 1., 0.], 18. + i as f32 * 60., [0.; 3]);
        if loose {
            d.rotate_about([1., 0., 0.], 38., [0.; 3]);
        }
        d.scale([0.49, 0.52, 0.49]);
        d.item(&ItemStack::of(tinder), ItemDisplayContext::None, None, 0);
        d.pop();
    }
}

#[test]
fn branches_fit_inside_the_hearth() {
    let mut quads = vec![];
    bake(&mut quads);
    assert!(!quads.is_empty());
    for quad in quads {
        for [x, y, z] in quad.positions {
            assert!(
                (0.0..=1.).contains(&x) && (-0.01..=0.9).contains(&y) && (0.0..=1.).contains(&z)
            );
        }
    }
}
