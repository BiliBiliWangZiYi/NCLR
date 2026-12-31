// SPDX-License-Identifier: MIT
use mod_api::*;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub struct Mod {
    model_hands: AtomicBool,
}

// Return true only if this view has a pair of world-space hands to replace
// the independent hand pass. Creative flight keeps the ordinary upright pose.
fn pose_body(
    body: &mut FirstPersonBody,
    pose: Pose,
    yaw: f32,
    pitch: f32,
    model_hands: bool,
) -> bool {
    if !matches!(pose, Pose::Standing | Pose::Crouching | Pose::Sitting) {
        // In particular, never put the glider's torso or wings through the eyes.
        return false;
    }

    let crouch = if pose == Pose::Crouching { 0.05 } else { 0.0 };
    let back = 0.25 + 0.15 * (pitch / 90.0).clamp(0.0, 1.0) + crouch;
    let (sin, cos) = yaw.to_radians().sin_cos();
    body.offset = [sin * back, 0.0, -cos * back];
    body.show = true;
    use FirstPersonBodyLayer as Layer;
    use HumanoidPart as Part;
    body.hidden.hide(Part::Head);
    body.hidden.hide(Part::Hat);
    for layer in [Layer::Helmet, Layer::HeadItem, Layer::Ears, Layer::StuckItems, Layer::Cosmetics] {
        body.hide_layer(layer);
    }
    if !model_hands {
        for part in [Part::RightArm, Part::RightSleeve, Part::LeftArm, Part::LeftSleeve] {
            body.hidden.hide(part);
        }
        body.hide_layer(Layer::HeldItems);
    }
    model_hands
}

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let _ = r.register_setting(SettingSpec::toggle("model_arms", "Show items in the model's hands", true));
        let _ = r.register_setting(SettingSpec::toggle("use_hand", "Use game hands during item use", true));
    }

    fn render_frame_pre(&self, _host: &mut dyn ClientHost, _event: &mut RenderFramePreEvent) {
        // The body hook is skipped altogether in some views.
        self.model_hands.store(false, Ordering::Relaxed);
    }

    fn render_first_person_body(&self, host: &dyn ClientHost, event: &mut RenderFirstPersonBodyEvent<'_>) {
        let Some(living) = &event.player.living else { return };
        let use_hand = host.local_item_use().is_some() && host.setting_bool("use_hand").unwrap_or(true);
        let model_hands = host.setting_bool("model_arms").unwrap_or(true) && !use_hand;
        let drawn = pose_body(event.body, living.pose, event.player.yaw, event.player.pitch, model_hands);
        self.model_hands.store(drawn, Ordering::Relaxed);
    }

    fn render_hand(&self, _host: &dyn ClientHost, _event: &mut RenderHandEvent<'_, '_>) -> Flow {
        if self.model_hands.load(Ordering::Relaxed) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
}
