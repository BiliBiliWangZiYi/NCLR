//! `CameraEntity`: `tweakFreeCamera`'s view, flown on its own while the player stays put.

use std::sync::Mutex;

use mod_api::{CameraType, ClientHost};

use crate::flags;
use crate::options::tw;

struct Camera {
    pos: [f64; 3],
    last: [f64; 3],
    yaw: f64,
    pitch: f64,
    /// `cameraMotion`: forward, up, strafe, each ramped.
    motion: [f64; 3],
    sprinting: bool,
    /// The view to go back to.
    view: CameraType,
}

static CAMERA: Mutex<Option<Camera>> = Mutex::new(None);

/// A preset being recalled while the camera is off: where it starts.
static START: Mutex<Option<([f64; 3], f64, f64)>> = Mutex::new(None);

pub fn start_at(eye: [f64; 3], yaw: f64, pitch: f64) {
    *START.lock().unwrap_or_else(|e| e.into_inner()) = Some((eye, yaw, pitch));
}

/// `updatePositionAtPreset`.
pub fn jump(eye: [f64; 3], new_yaw: f64, new_pitch: f64) {
    if let Some(c) = camera().as_mut() {
        (c.pos, c.last, c.yaw, c.pitch, c.motion) = (eye, eye, new_yaw, new_pitch, [0.0; 3]);
    }
}

fn camera() -> std::sync::MutexGuard<'static, Option<Camera>> {
    CAMERA.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn active() -> bool {
    camera().is_some()
}

/// The camera's own place, and `setPos`: the turn and the motion stay.
pub fn place() -> Option<[f64; 3]> {
    camera().as_ref().map(|c| c.pos)
}
pub fn set_place(eye: [f64; 3]) {
    if let Some(c) = camera().as_mut() {
        c.pos = eye;
    }
}

/// `shouldPreventPlayerMovement`.
pub fn holds_player() -> bool {
    active() && !flags::bool("freeCameraPlayerMovement")
}

/// `shouldPreventPlayerInputs`.
pub fn blocks_clicks() -> bool {
    active() && !flags::bool("freeCameraPlayerInputs")
}

/// `updateCameraRotations`: true when the mouse turned the camera instead of the player.
pub fn turn(xo: f64, yo: f64) -> bool {
    if flags::bool("freeCameraPlayerMovement") {
        return false;
    }
    let mut camera = camera();
    let Some(camera) = camera.as_mut() else { return false };
    camera.yaw += xo * 0.15;
    camera.pitch = (camera.pitch + yo * 0.15).clamp(-90.0, 90.0);
    true
}

/// Where the view is drawn from, `partial` ticks past the last one.
pub fn pose(partial: f64) -> Option<([f64; 3], f64, f64)> {
    let camera = camera();
    let c = camera.as_ref()?;
    let pos = [0, 1, 2].map(|k| c.last[k] + (c.pos[k] - c.last[k]) * partial);
    Some((pos, c.yaw, c.pitch))
}

/// `getRampedMotion`.
fn ramp(current: f64, input: i32) -> f64 {
    if input == 0 {
        return current * 0.4;
    }
    // Changing direction kills the motion at once.
    let current = if (input < 0) != (current < 0.0) { 0.0 } else { current };
    (current + if input < 0 { -0.15 } else { 0.15 }).clamp(-1.0, 1.0)
}

/// The toggle, and `movementTick`.
pub fn tick(host: &dyn ClientHost) {
    let on = flags::tweak(tw::FREE_CAMERA);
    let mut camera = camera();
    let Some(player) = host.local_player().map(|p| p.entity()) else {
        *camera = None;
        return;
    };
    if !on {
        if let Some(old) = camera.take() {
            host.set_camera_type(old.view);
        }
        return;
    }
    let Some(c) = camera.as_mut() else {
        let Some(eye) = player.eye_position(host) else { return };
        let Some([yaw, pitch]) = host.local_rotation() else { return };
        let preset = START
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .or_else(|| flags::bool("freeCameraActivateLastPreset").then(|| crate::presets::last_view(host)).flatten());
        let (pos, yaw, pitch) =
            preset.unwrap_or(([eye[0], eye[1] + 0.125, eye[2]], f64::from(yaw), f64::from(pitch)));
        *camera = Some(Camera {
            pos,
            last: pos,
            yaw,
            pitch,
            motion: [0.0; 3],
            sprinting: false,
            view: host.camera_type(),
        });
        host.set_camera_type(CameraType::ThirdPersonBack);
        return;
    };
    c.last = c.pos;
    if flags::bool("freeCameraPlayerMovement") {
        return;
    }
    let playing = host.current_screen().is_none();
    let down = |key: &str| playing && matches!(host.mapping(key), Ok(Some(m)) if m.down);
    let axis = |plus: &str, minus: &str| i32::from(down(plus)) - i32::from(down(minus));
    let forward = axis("key.forward", "key.back");
    let strafe = axis("key.left", "key.right");
    let up = axis("key.jump", "key.sneak");
    if down("key.sprint") {
        c.sprinting = true;
    } else if !down("key.forward") && !down("key.back") {
        c.sprinting = false;
    }
    let diagonal = if forward != 0 && strafe != 0 { 1.2 } else { 1.0 };
    c.motion = [ramp(c.motion[0], forward) / diagonal, ramp(c.motion[1], up), ramp(c.motion[2], strafe) / diagonal];
    let base = if flags::tweak(tw::FLY_SPEED) { flags::double(crate::keys::active_fly_speed()) } else { 0.07 };
    let scale = base * 10.0;
    let [mut forward, up, strafe] = c.motion;
    if c.sprinting {
        forward *= 3.0;
    }
    let (sin, cos) = c.yaw.to_radians().sin_cos();
    c.pos[0] += (strafe * cos - forward * sin) * scale;
    c.pos[1] += up * scale;
    c.pos[2] += (forward * cos + strafe * sin) * scale;
    drop(camera);
    crate::presets::live_update(host);
}

/// The HUD layers `MixinHud_freeCam` leaves out.
pub fn hides(layer: &str) -> bool {
    if !active() {
        return false;
    }
    match layer {
        "minecraft:hotbar" => !flags::bool("freeCameraShowHotBar"),
        "minecraft:selected_item_name" => !flags::bool("freeCameraShowHotBar") && !flags::bool("freeCameraShowHands"),
        "minecraft:player_health" | "minecraft:vehicle_health" | "minecraft:contextual_info_bar" => {
            !flags::bool("freeCameraShowStatusBars")
        }
        _ => false,
    }
}
