//! `client/gui/Overlay.java`: the 3D indicator, submitted with the level's custom geometry
//! (`LevelRenderEvents.COLLECT_SUBMITS`, vanilla `LevelRenderer.submitFeatures`).
//!
//! `RenderTypes.debugFilledBox()` quads are [`WorldQuad`]s and `submitShapeOutline(…, RenderTypes.lines(),
//! color, thickness, false)` is the shape's edges as [`WorldLine`]s of that width, both tested
//! against the world's depth. Horizon's world draw takes world positions and subtracts the camera
//! itself; the Java arithmetic (`pos - cameraPos`) is kept and the camera added back as the "pose".

use crate::client::feature::placement_feature::{self, HostClient};
use mod_api::{ClientHost, SubmitCustomGeometryEvent, WorldDepth, WorldLine, WorldQuad};

/// `Shapes.create(new AABB(0, 0, 0, 1f, 1f, 1f))`: its outline's edges.
const SHAPE_EDGES: [([f64; 3], [f64; 3]); 12] = [
    ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
    ([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
    ([1.0, 0.0, 0.0], [1.0, 1.0, 0.0]),
    ([1.0, 0.0, 0.0], [1.0, 0.0, 1.0]),
    ([0.0, 1.0, 0.0], [1.0, 1.0, 0.0]),
    ([0.0, 1.0, 0.0], [0.0, 1.0, 1.0]),
    ([0.0, 0.0, 1.0], [1.0, 0.0, 1.0]),
    ([0.0, 0.0, 1.0], [0.0, 1.0, 1.0]),
    ([1.0, 1.0, 0.0], [1.0, 1.0, 1.0]),
    ([1.0, 0.0, 1.0], [1.0, 1.0, 1.0]),
    ([0.0, 1.0, 1.0], [1.0, 1.0, 1.0]),
];

pub struct Overlay;

impl Overlay {
    /// `drawBox(entry, vertexConsumer, x1, y1, z1, x2, y2, z2, color)`: six faces of four vertices.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_box(
        entry: [f64; 3],
        buffer: &mut Vec<WorldQuad>,
        x1: f32,
        y1: f32,
        z1: f32,
        x2: f32,
        y2: f32,
        z2: f32,
        color: i32,
    ) {
        let v = |x: f32, y: f32, z: f32| [entry[0] + f64::from(x), entry[1] + f64::from(y), entry[2] + f64::from(z)];
        let mut quad = |corners: [[f64; 3]; 4]| buffer.push(WorldQuad::new(corners, color as u32, WorldDepth::Tested));

        quad([v(x1, y2, z1), v(x1, y2, z2), v(x2, y2, z2), v(x2, y2, z1)]);

        quad([v(x1, y2, z1), v(x2, y2, z1), v(x2, y1, z1), v(x1, y1, z1)]);

        quad([v(x2, y2, z2), v(x1, y2, z2), v(x1, y1, z2), v(x2, y1, z2)]);

        quad([v(x1, y2, z2), v(x1, y2, z1), v(x1, y1, z1), v(x1, y1, z2)]);

        quad([v(x2, y1, z2), v(x2, y1, z1), v(x2, y2, z1), v(x2, y2, z2)]);

        quad([v(x2, y1, z1), v(x2, y1, z2), v(x1, y1, z2), v(x1, y1, z1)]);
    }

    pub fn render(host: &dyn ClientHost, context: &mut SubmitCustomGeometryEvent<'_>) {
        let config = crate::config();
        let client = HostClient::of(host);
        if !config.render3d || !placement_feature::can_reach_around(client.as_ref()) {
            return;
        }
        let Some(client) = client else { return };

        let camera_pos = context.view.camera;

        if config.indicator_3d_style != 1 {
            let color_solid = if placement_feature::can_place(&client) {
                config.indicator_color_3d_solid
            } else {
                config.indicator_color_3d_obstructed_solid
            };

            let Some(target) = placement_feature::get_current_target() else { return };
            let mut buffer = Vec::with_capacity(6);
            Self::draw_box(
                camera_pos,
                &mut buffer,
                (f64::from(target.pos.get_x()) - camera_pos[0]) as f32,
                (f64::from(target.pos.get_y()) - camera_pos[1]) as f32,
                (f64::from(target.pos.get_z()) - camera_pos[2]) as f32,
                (f64::from(target.pos.get_x()) - camera_pos[0] + 1.0) as f32,
                (f64::from(target.pos.get_y()) - camera_pos[1] + 1.0) as f32,
                (f64::from(target.pos.get_z()) - camera_pos[2] + 1.0) as f32,
                color_solid,
            );
            if let Err(e) = context.draw.quads(&buffer) {
                eprintln!("[reacharound] indicator box refused: {e:?}");
            }
        }

        if config.indicator_3d_style != 2 {
            let color_outline = if placement_feature::can_place(&client) {
                config.indicator_color_3d_outline
            } else {
                config.indicator_color_3d_obstructed_outline
            };
            let a = ((color_outline >> 24) & 0xFF) as f32 / 255.0;
            let r = ((color_outline >> 16) & 0xFF) as f32 / 255.0;
            let g = ((color_outline >> 8) & 0xFF) as f32 / 255.0;
            let b = (color_outline & 0xFF) as f32 / 255.0;
            let Some(target) = placement_feature::get_current_target() else { return };
            // context.poseStack().translate(target - cameraPos), then back by the camera.
            let origin = [
                f64::from(target.pos.get_x()) - camera_pos[0] + camera_pos[0],
                f64::from(target.pos.get_y()) - camera_pos[1] + camera_pos[1],
                f64::from(target.pos.get_z()) - camera_pos[2] + camera_pos[2],
            ];
            let color = color_from_float(a, r, g, b);
            let width = config.indicator_3d_thickness;
            if !(width > 0.0) {
                // A zero-width line draws nothing.
                return;
            }
            let lines: Vec<WorldLine> = SHAPE_EDGES
                .iter()
                .map(|(from, to)| {
                    let at = |p: &[f64; 3]| [origin[0] + p[0], origin[1] + p[1], origin[2] + p[2]];
                    WorldLine::new(at(from), at(to), color, width, WorldDepth::Tested)
                })
                .collect();
            if let Err(e) = context.draw.lines(&lines) {
                eprintln!("[reacharound] indicator outline refused: {e:?}");
            }
        }
    }
}

/// `ARGB.colorFromFloat(a, r, g, b)`.
fn color_from_float(a: f32, r: f32, g: f32, b: f32) -> u32 {
    let c = |f: f32| (f * 255.0).floor() as u32 & 0xFF;
    (c(a) << 24) | (c(r) << 16) | (c(g) << 8) | c(b)
}
