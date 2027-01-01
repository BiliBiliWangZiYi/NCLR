//! Static pieces use the block renderer. Moving parts share its coordinates,
//! depth buffer and camera via Horizon's textured scene faces.
use super::*;
mod fire;
mod workshop;
use crate::hearth::strike::{STRING_HEIGHT, TRAVEL};
use mod_api::{Scene, SceneBlock, SceneTexturedQuad, SceneView};
use std::f32::consts::{PI, TAU};
pub(crate) use workshop::submit_preview;
type Point = [f32; 3];
const WOOD: &str = "minecraft:block/stripped_oak_log";
const ROCK: &str = "minecraft:block/stone";
const CORD: &str = "minecraft:block/sandstone";
const WHITE: u32 = 0xffffff;
struct Stage<'a> {
    host: &'a dyn ClientHost,
    scene: Scene,
    faces: Vec<SceneTexturedQuad>,
}
impl Stage<'_> {
    fn block(&mut self, pos: [i32; 3], name: &str) {
        if let Some(state) = self.host.block_state_id(name) {
            self.scene.blocks.push(SceneBlock::new(pos, state, None));
        }
    }
    // A yaw about the centre, with a bright top and shaded end grain.
    fn piece(&mut self, [x, y, z]: Point, [w, h, d]: Point, yaw: f32, sprite: &str, rgb: u32) {
        let (s, c) = yaw.sin_cos();
        let corners: [Point; 8] = std::array::from_fn(|i| {
            let u = w * ((i & 1) as f32 - 0.5);
            let v = d * (((i >> 1) & 1) as f32 - 0.5);
            [
                x + u * c - v * s,
                y + h * ((i >> 2) as f32 - 0.5),
                z + u * s + v * c,
            ]
        });
        for (face, shade) in [
            ([4, 5, 7, 6], 100),
            ([2, 3, 1, 0], 54),
            ([4, 5, 1, 0], 77),
            ([6, 7, 3, 2], 86),
            ([4, 6, 2, 0], 67),
            ([5, 7, 3, 1], 72),
        ] {
            let tint = [0, 8, 16].into_iter().fold(0xff000000u32, |color, shift| {
                color | ((((rgb >> shift) & 255u32) * shade / 100) << shift)
            });
            self.faces.push(SceneTexturedQuad::new(
                sprite,
                face.map(|i| corners[i]),
                [[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
                tint,
            ));
        }
    }
    fn base(&mut self, fire: bool) {
        let x = if fire { 1. } else { 0.5 };
        let w = x * 2. + 0.28;
        self.piece(
            [x, -0.115, 0.5],
            [w, 0.19, 1.22],
            0.,
            "minecraft:block/dirt",
            0xcdad90,
        );
        self.piece(
            [x, -0.025, 0.5],
            [w + 0.02, 0.05, 1.24],
            0.,
            if fire {
                "minecraft:block/coarse_dirt"
            } else {
                ROCK
            },
            if fire { 0xffe6c6 } else { 0xffefd7 },
        );
        for (i, (a, b)) in [
            (0.01, 0.08),
            (0.14, 0.),
            (0., 0.88),
            (2. * x - 0.1, 0.93),
            (2. * x, 0.84),
        ]
        .into_iter()
        .enumerate()
        {
            let size = 0.07 + 0.03 * (i % 3) as f32;
            self.piece(
                [a, size * 0.2, b],
                [size, size * 0.48, size * 0.8],
                i as f32,
                ROCK,
                0xd7cfba,
            );
        }
    }
    fn stone(&mut self, sample: &StoneSample, step: usize, t: f32) {
        let hits = sample.method.amount as usize;
        let progress = t * hits as f32;
        let cycle = progress.fract();
        let hit = if (progress as usize).is_multiple_of(2) {
            0.55
        } else {
            0.45
        };
        let count = match step {
            0 | 1 => 0,
            2 => (progress as usize + usize::from(cycle >= hit)).min(hits),
            _ => hits,
        };
        let stage = crate::knapping::visual_stage(count as i32, hits as i32);
        let material = sample.material;
        let texture = format!("civilization:block/{material}_rubble");
        // Lift the actual finished model for collection and lower the raw core
        // onto the rock. Use baked world blocks whenever they are at rest.
        if (step == 0 && t < 0.24) || (step == 3 && t > 0.22) {
            let (parts, dy) = if step == 0 {
                (RAW, 0.4 * (1. - (t / 0.24).powi(2)))
            } else {
                (DONE, 0.36 * ((t - 0.22) * 4.).min(1.))
            };
            for part in parts {
                let [x, y, z] = part.center();
                self.piece([x, y + dy, z], part.size(), 0., &texture, WHITE);
            }
        } else {
            self.block(
                [0, 0, 0],
                &format!("civilization:knapping_core[material={material},stage={stage}]"),
            );
        }
        if step == 1 || step == 2 {
            let swing = if step == 1 {
                0.
            } else {
                (1. - ((cycle - hit) / 0.28).abs()).max(0.).powi(2)
            };
            let contact = if step == 2 && t >= 0.5 { 0.25 } else { 0.3125 };
            let y = 0.79 - (0.79 - contact - 0.13) * swing;
            let x = 0.94 - 0.21 * swing;
            for (dy, w) in [(0., 0.31), (0.089, 0.23), (-0.089, 0.24)] {
                self.piece(
                    [x, y + dy, 0.57],
                    [w, 0.09, w * 0.88],
                    -0.37 + swing * 0.24,
                    if sample.hammer == "civilization:quartzite_pebble" {
                        "civilization:block/quartzite_rubble"
                    } else {
                        "civilization:block/basalt_rubble"
                    },
                    WHITE,
                );
            }
        }
        // Each blow ejects chips along a short ballistic arc, then they settle.
        for blow in 0..count {
            let impact = blow as f32 + if blow % 2 == 0 { 0.55 } else { 0.45 };
            let age = if step == 3 {
                2.
            } else {
                (progress - impact) * 3.
            };
            for i in 0..6 {
                let a = (i + blow * 6) as f32 * 2.39;
                let dt = age.min(0.42 + 0.034 * i as f32);
                let r = 0.16 + dt * 0.64;
                let y = (0.24 + dt * (0.85 + 0.5 * a.cos()) - 4. * dt * dt).max(0.014);
                self.piece(
                    [0.54 + r * a.cos(), y, 0.5 + r * a.sin()],
                    [0.06, 0.025, 0.04],
                    a + dt * 10.,
                    &texture,
                    WHITE,
                );
            }
        }
    }
    fn drill(&mut self, travel: f32) {
        let radius = 0.064;
        let spin = travel / radius;
        self.piece([0.5, 0.48, 0.5], [0.1, 0.69, 0.1], spin, WOOD, WHITE);
        self.piece(
            [0.5, STRING_HEIGHT, 0.5],
            [radius * 2., 0.048, radius * 2.],
            spin,
            CORD,
            WHITE,
        );
        for part in BOW {
            let [x, y, z] = part.center();
            let [w, h, d] = part.size();
            self.piece(
                [
                    x + travel,
                    STRING_HEIGHT + 0.5 - z,
                    0.5 + radius + y - 6.215 / 16.,
                ],
                [w, d, h],
                0.,
                part.2,
                WHITE,
            );
        }
    }
}

// Moving cuboids in model pixels. The standalone SDK compiler stages only
// Rust source. Tests compare all bounds and materials with the asset JSON.
struct Part(Point, Point, &'static str);
impl Part {
    fn center(&self) -> Point {
        std::array::from_fn(|i| (self.0[i] + self.1[i]) / 32.)
    }
    fn size(&self) -> Point {
        std::array::from_fn(|i| (self.1[i] - self.0[i]) / 16.)
    }
}
const BARK: &str = "minecraft:block/spruce_log";
const FLINT: &str = "civilization:block/flint_rubble";
const RAW: &[Part] = &[
    Part([3.0, 0.0, 3.0], [13.0, 5.0, 13.0], FLINT),
    Part([5.0, 5.0, 5.0], [11.0, 6.0, 11.0], FLINT),
];
const DONE: &[Part] = &[
    Part([4.0, 0.0, 6.0], [12.0, 1.5, 10.0], FLINT),
    Part([6.0, 1.5, 5.0], [10.0, 2.0, 11.0], FLINT),
];
const BOW: &[Part] = &[
    Part([0.5, 6.0, 7.77], [15.5, 6.43, 8.23], CORD),
    Part([4.0, 10.0, 7.3], [12.0, 11.4, 8.7], BARK),
    Part([6.0, 9.85, 7.18], [10.0, 11.55, 8.82], WOOD),
    Part([0.5, 5.65, 7.37], [2.15, 8.2, 8.63], BARK),
    Part([0.4, 5.92, 7.25], [2.25, 6.69, 8.75], CORD),
    Part([13.85, 5.65, 7.37], [15.5, 8.2, 8.63], BARK),
    Part([13.75, 5.92, 7.25], [15.6, 6.69, 8.75], CORD),
    Part([1.85, 7.7, 7.37], [3.5, 9.6, 8.63], BARK),
    Part([12.5, 7.7, 7.37], [14.15, 9.6, 8.63], BARK),
    Part([3.2, 9.05, 7.37], [4.85, 10.65, 8.63], BARK),
    Part([11.15, 9.05, 7.37], [12.8, 10.65, 8.63], BARK),
];
pub(super) fn draw(
    h: &dyn ClientHost,
    p: &mut Page,
    [x, y, w, height]: Rect,
    player: &Player,
    step: usize,
    t: f32,
) {
    let mut stage = Stage {
        host: h,
        scene: Scene::new(vec![]),
        faces: Vec::with_capacity(240),
    };
    let fire = player.lesson == Lesson::Fire;
    stage.base(fire);
    let timing = player.lesson == Lesson::Stone && step == 2;
    let (center, scale) = if let Lesson::Recipe(i) = player.lesson {
        stage.workshop(i, step, t);
        ([0.5, 0.33, 0.5], 71.)
    } else if fire {
        stage.fire(step, t, player.time, player.tinder);
        ([1., 0.24, 0.5], 62.0_f32)
    } else {
        stage.stone(player.stone.as_ref().unwrap(), step, t);
        // Center the full swing between the base (-0.21) and the top of
        // the raised hammer (0.924), including when the timing strip is up.
        ([0.5, 0.36, 0.5], 73.)
    };
    // Keep the near corners above the timing strip even with the long
    // side turned towards the camera or the view tilted down.
    let viewport = height - if timing { 16. } else { 0. };
    let (sin, cos) = player.yaw.to_radians().sin_cos();
    let (pitch, flat) = player.pitch.to_radians().sin_cos();
    let depth = sin.abs() * if fire { 1.15 } else { 0.65 } + cos.abs() * 0.62;
    let low = (center[1] + 0.21) * flat + depth * pitch;
    let scale = scale * (height / 126.).min(w / 330.);
    let scale = scale.min((viewport * 0.5 - 2.) / low);
    let view = SceneView::new(center, player.yaw, player.pitch, scale);
    if let Err(err) = p.d.draw_scene_with_quads(
        [x, y, x + w, y + viewport],
        &stage.scene,
        view,
        &stage.faces,
    ) {
        static WARN: std::sync::Once = std::sync::Once::new();
        WARN.call_once(|| eprintln!("Journal scene: {err:?}"));
        p.middle([x, y + 44., w, 18.], &tr(h, "scene_error"), LIGHT);
    }
    if timing {
        let left = x + (w - 100.) / 2.;
        let top = y + height - 13.;
        p.d.fill([left - 2., top - 2., 104., 10.], DARK);
        p.d.fill([left, top, 100., 6.], MUTED);
        p.d.fill([left + 40., top, 30., 6.], 0xff55ad64);
        p.d.fill([left + 49., top, 12., 6.], 0xffffca42);
        let beat = t * player.stone.as_ref().unwrap().method.amount as f32;
        let cursor = 1. - (beat % 2. - 1.).abs();
        p.d.fill([left + cursor * 100. - 1., top - 2., 2., 10.], LIGHT);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json;
    #[test]
    fn moving_parts_match_world_models() {
        for (name, parts) in [
            ("block/knapping_core_flint_0", RAW),
            ("block/knapping_core_flint_4", DONE),
            ("item/fire_bow_pulling", BOW),
        ] {
            let bytes = std::fs::read(format!("assets/civilization/models/{name}.json")).unwrap();
            let model: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            let elements = model["elements"].as_array().unwrap();
            assert_eq!(elements.len(), parts.len());
            for (e, part) in elements.iter().zip(parts) {
                assert!(e.get("rotation").is_none());
                let tex = e["faces"]["up"]["texture"]
                    .as_str()
                    .unwrap()
                    .trim_start_matches('#');
                assert_eq!(model["textures"][tex], part.2);
                for (key, bounds) in [("from", part.0), ("to", part.1)] {
                    assert_eq!(
                        serde_json::from_value::<Point>(e[key].clone()).unwrap(),
                        bounds
                    );
                }
            }
        }
    }
}
