use super::{RATTLE_TICKS, RATTLE_UNTIL, RATTLESNAKE, Snake};
use mod_api::{
    AttachmentHolder, AttachmentQueries, BlockEntityDrawContext, ClientHost, CubeDeformation,
    CubeListBuilder, EntityRenderState, EntityRenderer, LayerDefinition, MeshDefinition, ModelPart,
    PartPose,
};
use std::{cell::RefCell, collections::BTreeMap, sync::Mutex};

const SEGMENTS: usize = 40;
const COBRA: &str = "mocreatures_horizon:snake_cobra";

thread_local! {
    static RATTLES: RefCell<BTreeMap<u32, i64>> = const { RefCell::new(BTreeMap::new()) };
}

pub fn update_client(host: &dyn ClientHost) {
    RATTLES.with_borrow_mut(|rattles| {
        rattles.clear();
        if let Ok(rows) = host.query(&RATTLE_UNTIL) {
            for row in rows.iter().filter_map(Result::ok) {
                if let AttachmentHolder::Entity(entity) = row.holder {
                    rattles.insert(entity.id(), *row.value);
                }
            }
        }
    });
}

pub struct Renderer {
    snake: Snake,
    root: Mutex<ModelPart>,
}

impl Renderer {
    pub fn new(snake: Snake) -> Self {
        Self { snake, root: Mutex::new(model(snake.id == COBRA, snake.id == RATTLESNAKE)) }
    }
}

fn model(cobra: bool, rattlesnake: bool) -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    // The Java model uses a 64-by-32 UV layout for both texture resolutions.
    for index in 0..SEGMENTS {
        let taper = match index {
            0..=3 | 34..=39 => -0.20,
            4..=8 | 29..=33 => -0.15,
            _ => 0.0,
        };
        let mut body = CubeListBuilder::create().tex_offs(8, if index % 2 == 0 { 0 } else { 4 })
            .add_box_with([-1.0, -0.5, 0.0], [2.0; 3], CubeDeformation::new(taper));
        if cobra && let Some((indent, u, v)) =
            [(0.0, 8, 4), (0.5, 8, 4), (1.0, 16, 4), (0.5, 16, 8), (0.0, 16, 8)]
                .get(index.wrapping_sub(1)).copied()
        {
            body = body.tex_offs(u, v).add_box([indent, -0.5, 0.0], [2.0; 3])
                .add_box([-2.0 - indent, -0.5, 0.0], [2.0; 3]);
        }
        mesh.add_or_replace_child(root, &format!("segment_{index}"), body, PartPose::ZERO);
    }

    let head = mesh.add_or_replace_child(root, "head",
        CubeListBuilder::create().tex_offs(0, 0).add_box([-1.0, -0.5, -2.0], [2.0; 3]),
        PartPose::ZERO);
    mesh.add_or_replace_child(head, "snout",
        CubeListBuilder::create().tex_offs(16, 0).add_box([-0.5, -0.3, -4.0], [1.0, 1.0, 2.0])
            .tex_offs(46, 0).add_box([-0.4, 0.3, -3.8], [0.0, 1.0, 1.0])
            .tex_offs(44, 0).add_box([0.4, 0.3, -3.8], [0.0, 1.0, 1.0]),
        PartPose::ZERO);
    let jaw = mesh.add_or_replace_child(head, "jaw",
        CubeListBuilder::create().tex_offs(22, 0).add_box([-0.5, 0.3, -4.0], [1.0, 1.0, 2.0]),
        PartPose::ZERO);
    mesh.add_or_replace_child(jaw, "tongue",
        CubeListBuilder::create().tex_offs(28, 0).add_box([-0.5, 0.25, -6.0], [1.0, 0.0, 3.0]),
        PartPose::ZERO);
    if rattlesnake {
        mesh.add_or_replace_child(root, "rattle",
            CubeListBuilder::create().tex_offs(36, 0).add_box([-0.5, 0.5, -1.0], [1.0, 1.0, 5.0]),
            PartPose::ZERO);
    }
    LayerDefinition::create(mesh, 64, 32).bake_root()
}

fn body_pose(index: usize, phase: f32, stride: f32, raised: f32) -> [f32; 3] {
    let section = index as f32;
    let lift = (1.0 - section / 13.0).max(0.0) * raised;
    let wave = (phase - section * 0.30).sin() * (0.50 + stride * 0.85);
    [wave, -1.5 - lift, (section - 19.5) * 1.6]
}

impl EntityRenderer for Renderer {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let mut root = self.root.lock().map_err(|_| "Snake model state is unavailable")?;
        let phase = state.age * 0.16 + living.walk_animation_pos * 0.32;
        let stride = living.walk_animation_speed.clamp(0.0, 1.0);
        let raised = if self.snake.id == COBRA || self.snake.id == RATTLESNAKE { 2.8 } else { 0.9 };
        let pitch = living.x_rot.clamp(-30.0, 30.0).to_radians();
        let yaw = living.y_rot.clamp(-45.0, 45.0).to_radians();
        for (index, (_, part)) in root.children_mut().take(SEGMENTS).enumerate() {
            let [x, y, z] = body_pose(index, phase, stride, raised);
            let head_turn = (1.0 - index as f32 / 7.0).max(0.0);
            part.set_pos(x, y, z);
            part.set_rotation(pitch * head_turn, yaw * head_turn, 0.0);
        }
        if let Some(head) = root.get_child_mut("head") {
            let [x, y, z] = body_pose(0, phase, stride, raised);
            head.set_pos(x, y, z);
            head.set_rotation(pitch, yaw, 0.0);
            if let Some(jaw) = head.get_child_mut("jaw") {
                let flick = (state.age + (state.id % 13) as f32).rem_euclid(75.0);
                jaw.x_rot = if flick >= 68.0 { 0.10 } else { 0.0 };
                if let Some(tongue) = jaw.get_child_mut("tongue") {
                    tongue.visible = flick >= 68.0;
                    tongue.z = (flick - 68.0).abs().min(2.0) - 1.0;
                }
            }
        }
        if let Some(tail) = root.get_child_mut("rattle") {
            let [x, y, z] = body_pose(SEGMENTS - 1, phase, stride, raised);
            tail.set_pos(x, y, z + 1.4);
            let remaining = RATTLES.with_borrow(|rattles| rattles.get(&state.id).copied())
                .map_or(0, |end| (end - draw.game_time()).clamp(0, RATTLE_TICKS));
            let lift = (remaining as f32 / 5.0).min(1.0);
            tail.set_rotation(lift * (1.45 + (state.age * 2.7).cos() * 0.32), 0.0, 0.0);
        }

        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        if living.death_time > 0.0 {
            draw.rotate_about([0.0, 0.0, 1.0], 90.0 * (living.death_time / 20.0).clamp(0.0, 1.0), [0.0; 3]);
        }
        let scale = self.snake.size as f32 * living.age_scale;
        draw.scale([scale, -scale, -scale]);
        let textured = draw.model_part(&root, self.snake.texture, 0xffffff);
        draw.pop();
        if textured { Ok(()) } else { Err(format!("Missing snake texture {}", self.snake.texture)) }
    }
}
