//! The tweaks that only need the mod API's events.
use std::sync::Mutex;

use crate::flags;
use crate::options::{dis, tw};

/// `gui_layer_pre`: `MixinBossHealthOverlay`, `MixinHud` (scoreboard and status effects).
pub fn hides_layer(layer: &str) -> bool {
    match layer {
        "minecraft:boss_overlay" => flags::disabled(dis::BOSS_BAR),
        "minecraft:scoreboard_sidebar" => flags::disabled(dis::SCOREBOARD_RENDERING),
        "minecraft:effects" => flags::disabled(dis::STATUS_EFFECT_HUD),
        _ => false,
    }
}

/// `movement_input`: `MixinKeyboardInput`.
#[derive(Default)]
pub struct Movement {
    keys: [bool; 4],
    /// `lastForwardInput` and `lastSidewaysInput`: true for back and right.
    last_back: bool,
    last_right: bool,
}

pub static MOVEMENT: Mutex<Movement> = Mutex::new(Movement { keys: [false; 4], last_back: false, last_right: false });

pub fn movement(event: &mut mod_api::MovementInputEvent, screen_open: bool, in_water: bool, under_water: bool) {
    let mut m = MOVEMENT.lock().unwrap_or_else(|e| e.into_inner());
    let now = [event.forward_key, event.backward_key, event.left_key, event.right_key];
    if !screen_open {
        let pressed = |i: usize| now[i] && !m.keys[i];
        let (f, b, l, r) = (pressed(0), pressed(1), pressed(2), pressed(3));
        if f {
            m.last_back = false;
        } else if b {
            m.last_back = true;
        }
        if l {
            m.last_right = false;
        } else if r {
            m.last_right = true;
        }
    }
    m.keys = now;
    if flags::tweak(tw::MOVEMENT_KEYS_LAST) {
        if event.left_key && event.right_key {
            event.strafe = if m.last_right { -1.0 } else { 1.0 };
            (event.left_key, event.right_key) = (!m.last_right, m.last_right);
        }
        if event.forward_key && event.backward_key {
            event.forward = if m.last_back { -1.0 } else { 1.0 };
            (event.forward_key, event.backward_key) = (!m.last_back, m.last_back);
        }
    }
    if flags::tweak(tw::PERMANENT_SPRINT) && !in_water {
        event.sprint = true;
    }
    if under_water && flags::tweak(tw::PERMANENT_SWIM) {
        event.sprint = true;
    }
    if flags::tweak(tw::PERMANENT_SNEAK) && (flags::bool("permanentSneakAllowInGUIs") || !screen_open) {
        event.sneak = true;
    }
}

/// Whether a mob or player is left out: other entities than players with `disableEntityRendering`,
/// and the dying with `disableDeadMobRendering`.
pub fn hides_mob(kind: &str, death_time: i32) -> bool {
    crate::flags::disabled(dis::ENTITY_RENDERING) && kind != "minecraft:player"
        || crate::flags::disabled(dis::DEAD_MOB_RENDERING) && death_time > 0
}

/// `MixinEntity`'s `turn`, with `SnapAimUtils`: the aim lock and snap aim.
#[derive(Default)]
pub struct Aim {
    /// `lastFreeYaw` and `lastFreePitch`: the rotation without the locking features.
    free: [f64; 2],
    last_snap: [f64; 2],
}

pub static AIM: Mutex<Aim> = Mutex::new(Aim { free: [0.0; 2], last_snap: [0.0; 2] });

/// `Mth.wrapDegrees`.
pub(crate) fn wrap(degrees: f64) -> f64 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

pub(crate) fn snapped_angle(real: f64, step: f64) -> f64 {
    let offset = real.rem_euclid(360.0) + step / 2.0;
    (((offset / step) as i64) as f64 * step).rem_euclid(360.0)
}

impl Aim {
    /// `getSnappedYaw` (axis 0) and `getSnappedPitch` (axis 1).
    fn snapped(&mut self, axis: usize, real: f64) -> f64 {
        let mode = flags::string("snapAimMode").to_lowercase();
        let (name, other) = [("yaw", "pitch"), ("pitch", "yaw")][axis];
        if mode != other {
            if flags::tweak(tw::SNAP_AIM_LOCK) {
                return self.last_snap[axis];
            }
            let step = flags::double(["snapAimYawStep", "snapAimPitchStep"][axis]);
            let limit = if flags::bool("snapAimPitchOvershoot") { 180.0 } else { 90.0 };
            let angle = if axis == 1 && real < 0.0 { -snapped_angle(-real, step) } else { snapped_angle(real, step) };
            let offset = wrap(angle - real).abs();
            let threshold = flags::double(["snapAimThresholdYaw", "snapAimThresholdPitch"][axis]);
            if step > 0.0 && (!flags::bool("snapAimOnlyCloseToAngle") || offset <= threshold) {
                let angle = if axis == 1 { wrap(angle).clamp(-limit, limit) } else { angle };
                if self.last_snap[axis] != angle {
                    flags::message(format!("Snapped to {name} §a{:?}§r (step §a{step:?}§r)", wrap(angle)));
                    self.last_snap[axis] = angle;
                }
                return wrap(angle);
            }
        }
        self.last_snap[axis] = real;
        real
    }
}

/// When the player last turned (`notifyRotationChanged`).
static TURNED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
/// Whether the elytra camera key is down, and where that camera looks.
static ELYTRA_CAMERA: std::sync::Mutex<(bool, [f64; 2])> = std::sync::Mutex::new((false, [0.0, 0.0]));

/// The unsnapped yaw and pitch, for 750 ms after a turn.
pub fn recent_turn() -> Option<[f64; 2]> {
    let turned = (*TURNED.lock().unwrap_or_else(|e| e.into_inner()))?;
    (turned.elapsed().as_millis() < 750).then(|| AIM.lock().unwrap_or_else(|e| e.into_inner()).free)
}

pub fn set_elytra_camera(held: bool) {
    ELYTRA_CAMERA.lock().unwrap_or_else(|e| e.into_inner()).0 = held;
}

/// The yaw and pitch the view is drawn with while the elytra camera key is down.
pub fn elytra_camera() -> Option<[f64; 2]> {
    let camera = ELYTRA_CAMERA.lock().unwrap_or_else(|e| e.into_inner());
    (camera.0 && flags::tweak(tw::ELYTRA_CAMERA)).then_some(camera.1)
}

pub fn turn(host: &dyn mod_api::ClientHost, event: &mut mod_api::PlayerTurnEvent) -> mod_api::Flow {
    let Some([yaw, pitch]) = host.local_rotation() else { return mod_api::Flow::Continue };
    let (yaw, pitch) = (f64::from(yaw), f64::from(pitch));
    if crate::freecam::turn(event.xo, event.yo) {
        return mod_api::Flow::Cancel;
    }
    *TURNED.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
    {
        // `MixinEntity.overrideYaw`: with the key down the mouse turns the camera alone.
        let mut camera = ELYTRA_CAMERA.lock().unwrap_or_else(|e| e.into_inner());
        if camera.0 && flags::tweak(tw::ELYTRA_CAMERA) {
            let limit = if flags::bool("snapAimPitchOvershoot") { 180.0 } else { 90.0 };
            camera.1[0] += event.xo * 0.15;
            camera.1[1] = (camera.1[1] + event.yo * 0.15).clamp(-limit, limit);
            return mod_api::Flow::Cancel;
        }
        camera.1 = [yaw, pitch];
    }
    let mut aim = AIM.lock().unwrap_or_else(|e| e.into_inner());
    let lock = flags::tweak(tw::AIM_LOCK);
    let snap = flags::tweak(tw::SNAP_AIM);
    if lock && !snap {
        return mod_api::Flow::Cancel;
    }
    if !lock && !snap {
        aim.free = [yaw, pitch];
        return mod_api::Flow::Continue;
    }
    if !lock {
        let mode = flags::string("snapAimMode").to_lowercase();
        let limit = if flags::bool("snapAimPitchOvershoot") { 180.0 } else { 90.0 };
        let snap_lock = flags::tweak(tw::SNAP_AIM_LOCK);
        // Keep the unsnapped axis in step with rotations made outside of `turn`.
        if mode == "yaw" {
            aim.free[1] = pitch;
        } else if mode == "pitch" {
            aim.free[0] = yaw;
        }
        if !snap_lock || mode == "pitch" {
            aim.free[0] += event.xo * 0.15;
        }
        if !snap_lock || mode == "yaw" {
            aim.free[1] = (aim.free[1] + event.yo * 0.15).clamp(-limit, limit);
        }
    }
    let [free_yaw, free_pitch] = aim.free;
    let target_yaw = aim.snapped(0, free_yaw);
    let target_pitch = aim.snapped(1, free_pitch);
    event.xo = wrap(target_yaw - yaw) / 0.15;
    event.yo = (target_pitch - pitch) / 0.15;
    mod_api::Flow::Continue
}

/// `dateFormatString` with the `SimpleDateFormat` fields it commonly holds.
pub fn date(host: &dyn mod_api::ClientHost, pattern: &str) -> String {
    let (tm, now) = crate::local_civil::now(host);
    pattern
        .replace("yyyy", &format!("{:04}", tm.year + 1900))
        .replace("MM", &format!("{:02}", tm.month + 1))
        .replace("dd", &format!("{:02}", tm.day))
        .replace("HH", &format!("{:02}", tm.hour))
        .replace("mm", &format!("{:02}", tm.min))
        .replace("ss", &format!("{:02}", tm.sec))
        .replace("SSS", &format!("{:03}", now.rem_euclid(1000)))
}
