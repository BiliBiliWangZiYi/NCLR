use mod_api::{BlockEntityDrawContext, EntityInteractEvent, EntityRenderState, EntityRenderer, HostSide, InteractionResult};

pub const ID: &str = "mocreatures_horizon:turkey";
pub const HABITAT: &str = "mocreatures_horizon:turkey_habitats";

pub fn interact(host: HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let stack = event.stack?;
    let item = match host {
        HostSide::Server(host) => stack.item().id(&*host),
        HostSide::Client(host) => stack.item().id(&*host),
    };
    matches!(
        item.as_str(),
        "minecraft:wheat_seeds" | "minecraft:beetroot_seeds" | "minecraft:pumpkin_seeds"
            | "minecraft:torchflower_seeds" | "minecraft:pitcher_pod" | "minecraft:cookie"
    ).then_some(InteractionResult::Consume)
}

pub struct Turkey;

impl EntityRenderer for Turkey {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &entity.living else { return Ok(()); };
        let body = 0x5f4230;
        let stripe = 0xc4a082;
        let wing = 0x493527;
        let skin = 0x8e97b5;
        let wattle = 0xbb3b35;
        let beak = 0xd0a562;

        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([super::sizes::model_scale(
            living.scale, living.age_scale, super::sizes::PARROT_HEIGHT, 0.625,
        ); 3]);
        if living.is_upside_down {
            draw.rotate_about([0.0, 0.0, 1.0], 180.0, [0.0, 0.25, 0.0]);
        } else if living.death_time > 0.0 {
            let angle = (living.death_time / 20.0).clamp(0.0, 1.0) * 90.0;
            draw.rotate_about([0.0, 0.0, 1.0], angle, [0.0, 0.21, 0.0]);
        }
        if !super::color_box(draw, [-0.153, 0.18, -0.21], [0.153, 0.44, 0.17], body) {
            draw.pop();
            return Err("Missing wild turkey feather sprite".into());
        }
        for feather in -3_i32..=3 {
            let pivot = [0.0, 0.29, -0.22];
            draw.push();
            draw.rotate_about([0.0, 0.0, 1.0], feather as f32 * 18.0, pivot);
            let height = 0.73 - feather.abs() as f32 * 0.029;
            super::color_box(draw, [-0.045, 0.31, -0.253], [0.045, height, -0.197], wing);
            super::color_box(draw, [-0.045, height - 0.082, -0.255], [0.045, height - 0.054, -0.195], stripe);
            draw.pop();
        }

        for side in [-1.0, 1.0] {
            let x = side * 0.095;
            let wing_x = side * 0.157;
            super::color_box(draw, [wing_x - 0.041, 0.214, -0.18], [wing_x + 0.041, 0.391, 0.14], wing);
            super::color_box(draw, [wing_x - 0.042, 0.229, -0.16], [wing_x + 0.042, 0.246, 0.128], stripe);
            let walk = (living.walk_animation_pos * 0.6662).cos() * 43.0 * side * living.walk_animation_speed;
            draw.push();
            draw.rotate_about([1.0, 0.0, 0.0], walk, [x, 0.22, 0.03]);
            super::color_box(draw, [x - 0.021, 0.025, 0.01], [x + 0.021, 0.22, 0.056], beak);
            super::color_box(draw, [x - 0.035, 0.0, -0.007], [x + 0.035, 0.032, 0.104], beak);
            draw.pop();
        }

        let pivot = [0.0, 0.365, 0.142];
        draw.rotate_about([0.0, 1.0, 0.0], -living.y_rot, pivot);
        draw.rotate_about([1.0, 0.0, 0.0], living.x_rot, pivot);
        super::color_box(draw, [-0.047, 0.343, 0.104], [0.047, 0.576, 0.207], skin);
        super::color_box(draw, [-0.068, 0.508, 0.109], [0.068, 0.625, 0.242], skin);
        super::color_box(draw, [-0.038, 0.507, 0.235], [0.038, 0.552, 0.32], beak);
        super::color_box(draw, [-0.031, 0.42, 0.208], [0.025, 0.543, 0.251], wattle);
        for eye_x in [-0.065, 0.065] {
            super::color_box(draw, [eye_x-0.004, 0.563, 0.202], [eye_x+0.004, 0.593, 0.233], 0x191c22);
        }
        draw.pop();
        Ok(())
    }
}
