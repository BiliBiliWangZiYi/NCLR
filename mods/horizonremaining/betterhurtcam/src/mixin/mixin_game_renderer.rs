//! `MixinGameRenderer.java`, on `GameRenderer.bobHurt`. Horizon calls `hurt_camera` at the
//! start of `bobHurt` with the values its four `PoseStack.rotateDegrees` calls are built from.

use crate::better_hurt_cam;
use crate::config::hurt_cam_type::HurtCamType;
use mod_api::{ClientHost, Flow, HurtCameraEvent};

/// `disableHurtCam`: `@Inject(HEAD, cancellable)` cancels `bobHurt` when disabled.
pub fn disable_hurt_cam(host: &dyn ClientHost) -> Flow {
    if !better_hurt_cam::config(host).is_enabled() { Flow::Cancel } else { Flow::Continue }
}

/// `changeHurtCamType`: `@WrapOperation` on the `hurtDir` read.
pub fn change_hurt_cam_type(host: &dyn ClientHost, original: f32) -> f32 {
    match better_hurt_cam::config(host).get_type() {
        HurtCamType::Old => 0.0,
        HurtCamType::YawBased => original,
    }
}

/// `changeBobIntensity`: `@ModifyArg(index = 1)` on each `rotateDegrees(axis, angle)` in
/// `bobHurt` (`require = 4`): `(float) (multiplier * value)`.
pub fn change_bob_intensity(host: &dyn ClientHost, value: f32) -> f32 {
    (better_hurt_cam::config(host).get_multiplier() * f64::from(value)) as f32
}

/// The three mixins on Horizon's `bobHurt` inputs. The angles of the second, third and fourth
/// `rotateDegrees` are `-hurtDir`, `-hurt * 14 * strength` and `hurtDir`, so scaling them is
/// scaling `hurt_dir` and `strength`. The first is the death twist, which `hurt_camera`
/// cannot scale (see the README).
pub fn bob_hurt(host: &dyn ClientHost, event: &mut HurtCameraEvent) -> Flow {
    if let Flow::Cancel = disable_hurt_cam(host) {
        return Flow::Cancel;
    }
    let rr = change_hurt_cam_type(host, event.hurt_dir);
    event.hurt_dir = change_bob_intensity(host, rr);
    // `(float) (mult * (float) (-hurt * 14 * strength))`: the strength is a double in
    // Horizon's event, multiplied before the renderer narrows the angle to a float.
    event.strength *= better_hurt_cam::config(host).get_multiplier();
    Flow::Continue
}
