//! `flight/DroneFlightController.java` and `platform/ClientLifecycleBridge.java`: when the drone
//! starts and stops, its fixed 1/240 s steps, and what the camera, the HUD and F3 read from it.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Instant;

use crate::config::{CrashResetMode, DroneConfig};
use crate::input::{self, Device};
use crate::sim::{self, CameraAngles, Launch, State, V3, World};

const FIXED_STEP_SECONDS: f64 = 1.0 / 240.0;
const MAX_CATCH_UP_SECONDS: f64 = 0.050;
const MAX_SUB_STEPS: u32 = 12;
const MAX_FRAME_SECONDS: f64 = 0.250;
const KEY_CAMERA_ANGLE_RATE_DPS: f32 = 45.0;

/// The player this frame.
pub struct Player {
    pub eye: V3,
    pub yaw: f32,
    pub health: f32,
    pub dead: bool,
    pub dimension: String,
}

/// What the game tells the drone each frame.
pub struct Frame {
    /// None outside a world.
    pub player: Option<Player>,
    pub screen_open: bool,
    /// The camera is the player's, not a spectated entity's.
    pub own_camera: bool,
    pub escape: bool,
    pub up: bool,
    pub down: bool,
    /// Forward, back, left, right, jump, sneak, sprint.
    pub movement: [bool; 7],
}

pub struct Controller {
    pub config: DroneConfig,
    pub state: State,
    devices: Vec<Device>,
    previous_buttons: HashSet<i32>,
    last_frame: Option<Instant>,
    accumulator: f64,
    camera: Option<(V3, CameraAngles)>,
    /// The menu waits for a button or stick to bind.
    binding: bool,
    /// The game's own controller support stays off until the buttons are let go.
    releasing: bool,
}

static CONTROLLER: LazyLock<Mutex<Controller>> = LazyLock::new(|| Mutex::new(Controller::new(DroneConfig::load(Path::new("config")))));

pub fn get() -> MutexGuard<'static, Controller> {
    CONTROLLER.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set_devices(devices: Vec<Device>) {
    get().devices = devices;
}

pub fn add_device(device: Device) {
    get().devices.push(device);
}

pub fn devices() -> Vec<Device> {
    get().devices.clone()
}

/// The menu waits for a button or stick to bind, or no longer does.
pub fn set_binding(binding: bool) {
    get().binding = binding;
}

/// Whether the configured controller is the drone's now: it flies, this press starts it, or the
/// menu waits for what to bind.
pub fn holds_controller(screen_open: bool) -> bool {
    let mut c = get();
    if c.state.active || c.binding {
        c.releasing = true;
        return true;
    }
    let config = &c.config.controller;
    let device = input::resolve(config, &c.devices);
    if c.releasing {
        let held = device.is_some_and(|d| d.buttons.contains(&true));
        c.releasing = held;
        return held;
    }
    !screen_open && device.is_some_and(|d| d.pressed(config.arm_button))
}

/// One frame. True while the drone flies.
pub fn update(frame: Frame, world: &mut impl World) -> bool {
    let mut c = get();
    c.update_frame(&frame, world);
    let camera = (c.state.active && frame.own_camera && frame.player.is_some())
        .then(|| (c.state.render_position(), c.state.camera_angles()));
    c.camera = camera;
    c.state.active
}

/// Where the camera is, while the drone flies.
pub fn camera() -> Option<(V3, CameraAngles)> {
    get().camera
}

/// What the HUD and F3 show.
pub struct Snapshot {
    pub controller: String,
    pub camera_angle: f32,
    pub speed: f32,
    pub throttle_percent: f32,
    pub sag_percent: f32,
    pub armed: bool,
    pub crashed: bool,
    pub crash_reset_mode: CrashResetMode,
    /// Roll, pitch, yaw.
    pub rates: [f32; 3],
    /// Yaw, throttle, roll, pitch, as the sticks stand (without the inversions).
    pub sticks: [f32; 4],
}

pub fn snapshot() -> Option<Snapshot> {
    let c = get();
    let s = &c.state;
    let k = &c.config.controller;
    let shown = |value: f32, inverted: bool| if inverted { -value } else { value };
    s.active.then(|| Snapshot {
        controller: s.controller_name.clone(),
        camera_angle: s.camera_angle_deg,
        speed: sim::length(s.velocity) as f32,
        throttle_percent: s.motor_throttle * 100.0,
        sag_percent: s.battery_sag_loss * 100.0,
        armed: s.armed,
        crashed: s.crashed,
        crash_reset_mode: c.config.crash.crash_reset_mode,
        rates: s.rates,
        sticks: [
            shown(s.input[1], k.invert_yaw),
            shown(s.input[0], k.invert_throttle),
            shown(s.input[3], k.invert_roll),
            shown(s.input[2], k.invert_pitch),
        ],
    })
}

/// `getOverlayLines`.
pub fn overlay_lines() -> Vec<String> {
    let Some(s) = snapshot() else { return Vec::new() };
    // `Math.round`: halves go up.
    let round = |v: f32| (v + 0.5).floor() as i32;
    let state = if s.crashed { "Crashed" } else if s.armed { "Armed" } else { "Disarmed" };
    let controller = if s.controller.trim().is_empty() { "unknown" } else { &s.controller };
    vec![
        format!("FPV Freecam [{state}]"),
        format!(
            "Speed {:.1} m/s | Throttle {}% | Sag {}%",
            round(s.speed * 10.0) as f32 / 10.0,
            round(s.throttle_percent),
            round(s.sag_percent)
        ),
        format!(
            "Camera {}° | Rates R {} / P {} / Y {}°/s",
            round(s.camera_angle),
            round(s.rates[0]),
            round(s.rates[1]),
            round(s.rates[2])
        ),
        format!("Controller {controller} | Crash reset {}", s.crash_reset_mode.label()),
    ]
}

impl Controller {
    pub fn new(config: DroneConfig) -> Self {
        Self {
            config,
            state: State::default(),
            devices: Vec::new(),
            previous_buttons: HashSet::new(),
            last_frame: None,
            accumulator: 0.0,
            camera: None,
            binding: false,
            releasing: false,
        }
    }

    /// `forceDeactivate`: back to the player, with the camera angle set in flight kept.
    pub fn deactivate(&mut self) {
        if self.state.active && self.config.craft.camera_angle_deg != self.state.camera_angle_deg {
            self.config.craft.camera_angle_deg = self.state.camera_angle_deg;
            self.config.save();
        }
        self.state.deactivate();
        self.camera = None;
        self.reset_frame_timer();
    }

    fn reset_frame_timer(&mut self) {
        self.last_frame = None;
        self.accumulator = 0.0;
        self.state.render_alpha = 1.0;
    }

    fn frame_seconds(&mut self) -> f64 {
        let now = Instant::now();
        let seconds = self.last_frame.map_or(0.0, |last| now.duration_since(last).as_secs_f64());
        self.last_frame = Some(now);
        seconds.min(MAX_FRAME_SECONDS)
    }

    pub(crate) fn update_frame(&mut self, frame: &Frame, world: &mut impl World) {
        let Some(player) = &frame.player else {
            if self.state.active {
                self.deactivate();
            }
            return;
        };
        let poll = input::poll(&self.config, &self.devices, &mut self.previous_buttons);
        self.state.input = [poll.throttle, poll.yaw, poll.pitch, poll.roll];
        if self.state.active && poll.controller.is_none() {
            return self.deactivate();
        }
        if self.state.active && (player.dead || self.state.dimension.as_ref() != Some(&player.dimension)) {
            return self.deactivate();
        }
        let movement_pressed = self.state.movement_exit_edge(frame.movement);
        let damaged = self.state.damage_exit_edge(player.health);
        if self.state.active && frame.escape && !self.state.escape_down {
            self.deactivate();
            self.state.escape_down = true;
            return;
        }
        self.state.escape_down = frame.escape;
        if !self.state.active {
            if let Some(controller) = poll.controller.as_ref().filter(|_| poll.arm && !frame.screen_open) {
                self.state.activate(Launch {
                    eye: player.eye,
                    yaw: player.yaw,
                    dimension: player.dimension.clone(),
                    controller: controller.clone(),
                    camera_angle_deg: self.config.craft.camera_angle_deg,
                    health: player.health,
                    movement_keys: frame.movement,
                });
            }
            return self.reset_frame_timer();
        }
        if poll.reset || movement_pressed || self.config.crash.exit_to_player_on_damage && damaged {
            return self.deactivate();
        }
        if poll.disarm && self.state.armed {
            self.state.armed = false;
        } else if poll.arm && !self.state.armed && !self.state.crashed {
            self.state.armed = true;
        }
        if self.state.crashed {
            return;
        }
        let seconds = self.frame_seconds();
        if self.config.controller.allow_in_flight_camera_angle_adjust && frame.up != frame.down {
            let direction = if frame.up { 1.0 } else { -1.0 };
            self.state.adjust_camera_angle(direction * KEY_CAMERA_ANGLE_RATE_DPS * seconds as f32);
        }
        if seconds <= 0.0 {
            return;
        }
        self.accumulator = (self.accumulator + seconds).min(MAX_CATCH_UP_SECONDS);
        let mut steps = 0;
        while self.accumulator >= FIXED_STEP_SECONDS && steps < MAX_SUB_STEPS {
            if let Some(speed) = sim::step(&mut self.state, &self.config, &poll, world, FIXED_STEP_SECONDS) {
                return self.crash(speed);
            }
            self.accumulator -= FIXED_STEP_SECONDS;
            steps += 1;
        }
        if steps >= MAX_SUB_STEPS && self.accumulator >= FIXED_STEP_SECONDS {
            self.accumulator = 0.0;
        }
        self.state.render_alpha = (self.accumulator / FIXED_STEP_SECONDS).clamp(0.0, 1.0) as f32;
    }

    #[cfg(test)]
    pub(crate) fn set_controllers(&mut self, devices: Vec<Device>) {
        self.devices = devices;
    }
    /// As if the last frame was `by` ago.
    #[cfg(test)]
    pub(crate) fn rewind(&mut self, by: std::time::Duration) {
        self.last_frame = self.last_frame.map(|_| Instant::now() - by);
    }

    fn crash(&mut self, speed: f32) {
        self.state.mark_crash(speed);
        match self.config.crash.crash_reset_mode {
            CrashResetMode::ExitToPlayer => self.deactivate(),
            CrashResetMode::QuickRearm => self.state.recover_from_quick_rearm(),
            CrashResetMode::CheckpointRespawn => {
                if !self.state.restore_checkpoint() {
                    self.deactivate();
                }
            }
            CrashResetMode::NoCollision => {}
        }
    }
}
