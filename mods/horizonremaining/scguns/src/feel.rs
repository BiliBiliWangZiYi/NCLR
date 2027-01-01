// How holding a gun feels on screen, after the original mod: the camera tilts when walking sideways, and the gun in
// first person sways when jumping or falling.
//
// Linked to: lib.rs (`client_tick`, `camera_roll`, `render_hand`, the tilt setting), guns.rs (is a gun in hand, is it
// aiming).

use crate::guns;
use crate::locks::MutexExt;
use mod_api::*;
use std::sync::Mutex;

pub const TILT_SETTING: &str = "camera_tilt";
// Degrees of the camera tilt and how fast it follows (values of the original).
const TILT: f32 = 1.5;
const FOLLOW: f32 = 0.15;
// Sideways speed (blocks per tick) that gives the whole tilt.
const FULL_SPEED: f64 = 0.2;
// Degrees of gun sway for one block per tick of vertical speed, and the most it changes in a tick.
const SWAY: f32 = 18.0;
const SWAY_STEP: f32 = 10.0;
// Vertical speed of a player standing still (gravity, after drag).
const RESTING_FALL: f64 = -0.0784;

// (previous tick, this tick), so frames in between are smooth.
static ROLL: Mutex<(f32, f32)> = Mutex::new((0.0, 0.0));
static FALL: Mutex<(f32, f32)> = Mutex::new((0.0, 0.0));

pub fn client_tick(host: &mut dyn ClientHost) {
    let mut side = 0.0;
    let mut drop = 0.0;
    let holding = guns::holds_gun(host);
    if let (Some(player), Some(camera)) = (host.local_player(), host.camera()) {
        let entity = player.entity();
        if let Some(velocity) = entity.velocity(host) {
            let yaw = f64::from(camera.yaw).to_radians();
            // Speed to the player's left.
            let left = velocity[0] * yaw.cos() + velocity[2] * yaw.sin();
            // "Only with guns" is the default (choice 0).
            if holding || host.setting_choice(TILT_SETTING) == Some(1) {
                side = (left / FULL_SPEED).clamp(-1.0, 1.0) as f32;
            }
            // Read from the speed alone: standing on the ground it stays at the resting pull of gravity.
            if holding && (velocity[1] - RESTING_FALL).abs() > 0.03 {
                let level = 1.0 - (f64::from(camera.pitch).abs() / 90.0).min(1.0);
                let aim = if guns::is_aiming(host) { 0.2 } else { 1.0 };
                drop = (velocity[1].clamp(-1.0, 1.0) * level) as f32 * SWAY * aim;
            }
        }
    }
    let mut roll = ROLL.guard();
    let next = roll.1 + (-side * TILT - roll.1) * FOLLOW;
    *roll = (roll.1, next);
    let mut fall = FALL.guard();
    let next = fall.1 + (drop - fall.1).clamp(-SWAY_STEP, SWAY_STEP);
    *fall = (fall.1, next);
}

pub fn camera_roll(event: &mut CameraRollEvent) {
    let (before, now) = *ROLL.guard();
    event.roll += before + (now - before) * event.partial;
}

// Degrees the held gun is tipped right now.
pub fn gun_sway(partial: f32) -> f32 {
    let (before, now) = *FALL.guard();
    before + (now - before) * partial
}
