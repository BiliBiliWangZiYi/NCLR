//! Quadrupeds in model pixels, local +Z forward. All joints rotate at their
//! attachment points. The engine supplies the interpolated gait and head turn.
use super::*;
pub struct Animal(pub Species);
pub(super) enum Body {
    Beast(Species),
    Chicken,
    Rabbit,
}
pub(super) fn piece(
    d: &mut dyn BlockEntityDrawContext,
    center: [f32; 3],
    size: [f32; 3],
    tint: u32,
) {
    let face = Some(CubeFace::new("block/white_wool").with_uv([0., 0., 16., 16.]));
    d.cube(
        std::array::from_fn(|i| center[i] - size[i] * 0.5),
        std::array::from_fn(|i| center[i] + size[i] * 0.5),
        [face; 6],
        tint | 0xff000000,
    );
}
const BONE: u32 = 0xffebbe;
const BLACK: u32 = 0x241d1c;
impl EntityRenderer for Animal {
    fn submit(
        &self,
        e: &EntityRenderState,
        d: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(l) = e.living else { return Ok(()) };
        if l.death_time == 0. {
            animal_pose(d, self.0, l.body_rot, Some(e));
        }
        Ok(())
    }
}
impl EntityRenderer for Body {
    fn submit(
        &self,
        e: &EntityRenderState,
        d: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        match self {
            Self::Beast(s) => animal_pose(d, *s, e.yaw, None),
            Self::Rabbit | Self::Chicken => {
                let rabbit = matches!(self, Self::Rabbit);
                let coat = if rabbit { 0x937861 } else { 0xf1eddd };
                d.push();
                d.rotate_about([0., 1., 0.], -e.yaw, [0.; 3]);
                d.translate([0., 0.2, 0.]);
                d.rotate_about([0., 0., 1.], 90., [0.; 3]);
                piece(d, [0., 0., 0.], [6., 6., 8.], coat);
                piece(d, [0., 0., 5.], [5., 5., 4.], coat);
                piece(d, [2.45, 0.35, 5.5], [0.2, 0.3, 1.3], BLACK);
                for side in [-1., 1.] {
                    piece(
                        d,
                        [side * 1.6, -3., -2.],
                        [1.3, 3., 2.],
                        if rabbit { coat } else { 0xdc9e40 },
                    );
                    if rabbit {
                        piece(d, [side * 1.45, 3., 3.], [1.3, 1.3, 5.5], coat);
                    } else {
                        piece(d, [side * 3., 0., 0.], [1., 4., 6.], 0xd4cfc3);
                    }
                }
                if !rabbit {
                    piece(d, [0., 0., 7.6], [3.3, 1.5, 1.4], 0xe9aa31);
                    piece(d, [0., -1.6, 7.], [1.6, 1.7, 1.], 0xba3b25);
                }
                d.pop();
            }
        }
        Ok(())
    }
}

fn animal_pose(
    d: &mut dyn BlockEntityDrawContext,
    s: Species,
    yaw: f32,
    live: Option<&EntityRenderState>,
) {
    let living = live.and_then(|e| e.living);
    let fallen = living.is_none();
    // Width, depth, back length, leg height, coat, mane, belly.
    let (w, h, b, y, fur, mane, bib) = match s {
        Wolf => (8., 8., 14., 7., 0x96948d, 0x514f50, 0xe3dbc5),
        Hyena => (9., 9., 15., 7., 0xc19255, 0x50322b, 0xe9c995),
        Cat => (11., 10., 19., 8., 0xc78135, 0x633f27, 0xffdb94),
        Bear => (16., 16., 23., 9., 0x69402c, 0x432819, 0x9f7049),
        Croc => (12., 6., 22., 2., 0x53653e, 0x293d27, 0xb7af74),
        Boar => (11., 10., 16., 5., 0x76513c, 0x3e3027, 0xb99877),
        Ox => (16., 15., 24., 10., 0x503327, 0x241c1b, 0xb8885b),
        Sheep => (10., 10., 16., 8., 0xb69773, 0x674a39, 0xf4debc),
        Deer => (9., 9., 15., 12., 0xa96234, 0x69402a, 0xffe6c6),
    };
    let fur = if living.is_some_and(|l| l.has_red_overlay) {
        0xbd4438
    } else {
        fur
    };
    d.push();
    d.rotate_about([0., 1., 0.], -yaw, [0.; 3]);
    let mid = y + h * 0.5;
    let swing = if let Some(l) = living {
        let scale = l.scale * l.age_scale;
        d.scale([scale; 3]);
        (l.walk_animation_pos * 0.6662).cos() * l.walk_animation_speed.min(1.)
    } else {
        // Centre the rib cage over the pick box and rest one flank on the ground.
        d.translate([0., (w * 0.5 + 0.1) / 16., 0.]);
        d.rotate_about([0., 0., 1.], 90., [0.; 3]);
        d.translate([0., -mid / 16., 0.]);
        0.
    };
    let front = b * 0.5;
    piece(d, [0., mid, 0.], [w, h, b], fur);
    piece(d, [0., y + 0.9, 0.], [w + 0.1, 2., b - 1.], bib);
    if matches!(s, Bear | Wolf | Ox | Boar | Hyena) {
        piece(
            d,
            [0., mid + 1., front - 3.],
            [w + 1., h + 1.5, 6.],
            if s == Wolf { mane } else { fur },
        );
        piece(d, [0., y + h + 1., front - 4.], [w * 0.42, 2.6, 8.], mane);
    }
    for side in [-1., 1.] {
        for end in [-1., 1.] {
            let x = side * (w * 0.5 - if s == Croc { -0.4 } else { 1.7 });
            let z = end * (front - 2.);
            let thick = match s {
                Bear | Ox => 4.8,
                Deer => 2.,
                _ => 3.,
            };
            d.push();
            d.rotate_about(
                [1., 0., 0.],
                if fallen {
                    -end * 19. + side * 9.
                } else {
                    side * end * swing * 39.
                },
                [x / 16., (y + 1.) / 16., z / 16.],
            );
            piece(d, [x, y * 0.55, z], [thick, y * 1.1, thick], fur);
            piece(d, [x, 1., z + 0.4], [thick + 0.3, 2., thick + 0.8], mane);
            d.pop();
        }
        if matches!(s, Cat | Hyena | Deer) {
            for i in 0..6 {
                let z = front - 2.5 - i as f32 * 2.2;
                let off = if i % 2 == 0 { 1. } else { -1. };
                piece(
                    d,
                    [side * w * 0.5, mid + off, z],
                    [0.2, if s == Cat { 4. } else { 1.7 }, 1.4],
                    if s == Deer { bib } else { mane },
                );
            }
        }
    }
    let long = matches!(s, Deer | Sheep);
    let neck = if long {
        h * 0.72
    } else if s == Croc {
        -1.
    } else {
        h * 0.22
    };
    let head = match s {
        Croc => 8.,
        Ox | Bear => 10.,
        Deer => 6.,
        Boar | Cat => 8.,
        _ => 6.5,
    };
    if long {
        piece(d, [0., mid + neck * 0.52, front], [5., neck + 3., 6.], fur);
    }
    d.push();
    d.translate([0., (mid + neck) / 16., front / 16.]);
    if fallen {
        d.translate([(head - w) * 0.5 / 16., 0., 0.]);
    }
    d.rotate_about(
        [0., 1., 0.],
        living.map_or(0., |l| -l.y_rot.clamp(-48., 48.)),
        [0.; 3],
    );
    d.rotate_about(
        [1., 0., 0.],
        living.map_or(16., |l| l.x_rot.clamp(-28., 28.)),
        [0.; 3],
    );
    let high = if s == Croc { 4. } else { head };
    piece(d, [0., 0., 2.], [head, high, head], fur);
    let snout = match s {
        Croc => 10.,
        Cat => 2.5,
        Boar => 5.,
        _ => 3.5,
    };
    let tip = 1.5 + head * 0.5 + snout;
    let jaw = head * if s == Croc { 0.87 } else { 0.66 };
    piece(
        d,
        [0., -high * 0.22, tip - snout * 0.5],
        [jaw, high * 0.52, snout],
        bib,
    );
    piece(
        d,
        [0., -0.1, tip],
        [jaw * 0.85, 1.65, 0.8],
        if s == Boar { 0xb9806d } else { mane },
    );
    for side in [-1., 1.] {
        let x = side * head * 0.39;
        piece(
            d,
            [x, high * 0.12, 2. + head * 0.5],
            [1.45, if fallen { 0.25 } else { 1.35 }, 0.25],
            BLACK,
        );
        if !fallen {
            piece(
                d,
                [x - side * 0.22, high * 0.17, 2.18 + head * 0.5],
                [0.45, 0.45, 0.1],
                0xffcc66,
            );
        }
        if s != Croc {
            piece(
                d,
                [x, high * 0.56, 1.],
                [
                    2.,
                    if matches!(s, Wolf | Hyena | Deer) {
                        3.6
                    } else {
                        2.
                    },
                    2.,
                ],
                mane,
            );
        }
        match s {
            Deer => {
                piece(d, [x, 6., 2.], [1., 6., 1.], bib);
                piece(d, [x * 1.6, 8., 2.], [3.5, 1., 1.], bib);
                for i in [1.2, 2.2] {
                    piece(d, [x * i, 9.5, 2.], [0.8, 3.8, 1.], BONE);
                }
            }
            Ox | Sheep => {
                piece(d, [x * 1.5, high * 0.46, 2.], [head * 0.62, 2., 2.], BONE);
                piece(
                    d,
                    [x * 2.2, high * 0.5 + if s == Ox { 1. } else { -2. }, 2.],
                    [1.6, 4., 1.7],
                    BONE,
                );
                if s == Sheep {
                    piece(d, [x * 2., 0., 3.], [2.5, 1.75, 3.], BONE);
                }
            }
            Cat | Boar => piece(
                d,
                [
                    side * jaw * 0.5,
                    if s == Cat { -4. } else { -0.5 },
                    tip - 0.6,
                ],
                [1.15, if s == Cat { 5.5 } else { 3.5 }, 1.35],
                BONE,
            ),
            Croc => {
                for i in 0..5 {
                    piece(
                        d,
                        [side * jaw * 0.5, -1.7, tip - 1. - i as f32 * 2.],
                        [0.7, 1.4, 1.],
                        BONE,
                    );
                }
            }
            _ => (),
        }
    }
    d.pop();
    d.push();
    d.translate([0., mid / 16., -front / 16.]);
    d.rotate_about(
        [0., 1., 0.],
        swing * 20. + live.map_or(0., |e| (e.age * 0.09).sin() * 7.),
        [0.; 3],
    );
    if s == Croc {
        for i in 0..4 {
            let f = i as f32;
            piece(
                d,
                [0., -0.6, -2. - f * 4.],
                [9. - 2. * f, 4. - f * 0.55, 4.2],
                fur,
            );
        }
        for i in 0..7 {
            piece(d, [0., 3., 1. + 3. * i as f32], [6., 2., 1.7], mane);
        }
    } else {
        let length = match s {
            Wolf | Hyena | Ox => 8.,
            Cat | Deer => 4.,
            _ => 2.5,
        };
        d.rotate_about([1., 0., 0.], -42., [0.; 3]);
        piece(
            d,
            [0., 0., -length * 0.5],
            [3., 3., length],
            if s == Deer { bib } else { mane },
        );
    }
    d.pop();
    d.pop();
}
