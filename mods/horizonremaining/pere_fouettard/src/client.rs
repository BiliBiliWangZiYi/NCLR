//! The client half: the Whip Father drawn with its own model (`model.rs`) and
//! a simple walk: legs and arms swing, the head follows the look.

use std::sync::{Arc, OnceLock};

use mod_api::{
    BlockEntityDrawContext, EntityRenderState, EntityRenderer, LivingRenderState, ModelPart,
    RegisterEntityRenderersEvent,
};

use crate::model;

pub const KIND: &str = "pere_fouettard:pere_fouettard";

pub fn register(event: &mut RegisterEntityRenderersEvent<'_>) {
    event.renderers.register(KIND.to_owned(), Arc::new(BossRenderer::default()));
}

/// The walk: rotations (x) of the right leg, left leg, right arm, left arm.
fn walk_swing(walk_position: f32, walk_speed: f32) -> [f32; 4] {
    let speed = walk_speed.clamp(0.0, 1.0);
    let swing = (walk_position * 0.6662).cos() * 1.2 * speed;
    [swing, -swing, -swing * 0.8, swing * 0.8]
}

/// How far a dying boss has tipped over, in degrees, as vanilla's mobs do.
fn death_tilt(death_time: f32) -> f32 {
    ((death_time - 1.0).max(0.0) / 20.0 * 1.6).sqrt().min(1.0) * 90.0
}

#[derive(Default)]
struct BossRenderer {
    /// The model at rest, baked once.
    rest: OnceLock<ModelPart>,
}

fn pose(model: &mut ModelPart, living: &LivingRenderState) {
    let [right_leg, left_leg, right_arm, left_arm] =
        walk_swing(living.walk_animation_pos, living.walk_animation_speed);
    let mut turn = |path: &[&str], x: f32, y: f32| {
        let part = path.iter().try_fold(&mut *model, |part, name| part.get_child_mut(name));
        if let Some(part) = part {
            part.x_rot = x;
            part.y_rot = y;
        }
    };
    turn(&["right_leg"], right_leg, 0.0);
    turn(&["left_leg"], left_leg, 0.0);
    // The switches raised a little, as if about to strike.
    turn(&["body", "right_arm"], -model::STOOP - 0.3 + right_arm, 0.0);
    turn(&["body", "left_arm"], -model::STOOP + left_arm, 0.0);
    turn(&["body", "head"], -model::STOOP + living.x_rot.to_radians(), living.y_rot.to_radians());
}

impl EntityRenderer for BossRenderer {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &entity.living else {
            return Ok(());
        };
        let mut model = self.rest.get_or_init(|| model::layer().bake_root()).clone();
        pose(&mut model, living);
        let tint = if living.has_red_overlay { 0xFF8080 } else { 0xFFFFFF };
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        if living.death_time > 0.0 {
            draw.rotate_about([0.0, 0.0, 1.0], death_tilt(living.death_time), [0.0; 3]);
        }
        // Into the model's frame: y down, the front towards -z, the feet at 24.
        draw.scale([living.scale, -living.scale, -living.scale]);
        draw.translate([0.0, -1.5, 0.0]);
        let drawn = draw.model_part(&model, model::TEXTURE, tint);
        draw.pop();
        if drawn { Ok(()) } else { Err(format!("unknown texture {}", model::TEXTURE)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_still_does_not_swing_and_walking_swings_opposite() {
        assert_eq!(walk_swing(3.0, 0.0).map(f32::abs), [0.0; 4]);
        let [right_leg, left_leg, right_arm, left_arm] = walk_swing(0.0, 1.0);
        assert!(right_leg > 1.0 && left_leg < -1.0);
        assert!(right_arm < 0.0 && left_arm > 0.0);
    }

    #[test]
    fn every_moving_part_exists_in_the_model() {
        let mut model = model::layer().bake_root();
        for name in ["right_leg", "left_leg", "body"] {
            assert!(model.get_child_mut(name).is_some(), "{name}");
        }
        let body = model.get_child_mut("body").unwrap();
        for name in ["right_arm", "left_arm", "head"] {
            assert!(body.get_child_mut(name).is_some(), "{name}");
        }
    }
}
