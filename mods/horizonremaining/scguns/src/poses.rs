// Third person one-arm pointing pose (`"pose": "point"` in a bone model). Linked to: animation, lib.

use crate::locks::MutexExt;
use crate::{animation, guns};
use mod_api::*;
use std::sync::Mutex;

const STEP: f32 = 5.0;
// From -90 (looking up) to 90 degrees.
const STEPS: usize = 37;

static POSES: Mutex<Vec<CustomArmPose>> = Mutex::new(Vec::new());

pub fn register(registrar: &mut dyn Registrar) {
    let mut poses = POSES.guard();
    poses.clear();
    for step in 0..STEPS {
        poses.push(registrar.register_arm_pose(&format!("scguns:point_{step}"), false, false));
    }
}

// Pose of the hand holding a gun whose model asks for `"pose": "point"`.
pub fn choose(host: &dyn ClientHost, event: &mut GetArmPoseEvent<'_>) -> Option<ArmPose> {
    let gun = guns::gun_id(host, event.stack)?;
    if !animation::points_arm(&gun) {
        return None;
    }
    let pitch = host.entity(event.entity_id)?.rotation(host)?[1];
    let step = ((pitch.clamp(-90.0, 90.0) + 90.0) / STEP).round() as usize;
    POSES.guard().get(step).copied().map(ArmPose::Custom)
}

pub fn apply(event: &mut ArmPoseTransformEvent<'_>) {
    let Some(step) = POSES.guard().iter().position(|pose| *pose == event.pose) else {
        return;
    };
    let pitch = (step as f32 * STEP - 90.0).to_radians();
    // A quarter turn brings the arm forward; the small turn brings the hand to the middle, as when aiming a bow.
    let lift = pitch - std::f32::consts::FRAC_PI_2;
    if event.right_arm {
        event.angles.right = [lift, -0.1, 0.0];
    } else {
        event.angles.left = [lift, 0.1, 0.0];
    }
}
