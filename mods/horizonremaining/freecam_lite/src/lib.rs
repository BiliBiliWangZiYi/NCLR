//! Freecam: one small client mod with a Gamma boost.
//!
//! The camera flies freely through blocks, WASD moves only on the horizontal
//! plane, Space/Left Shift change height, the mouse wheel scales speed, and
//! releasing the movement keys glides to a stop. The player's body stays at
//! the exact spot where freecam was switched on.
//!
//! Pressing G toggles a Gamma boost (default 1500%, 1.0 = vanilla's 100% max)
//! without changing the vanilla Brightness setting. A small native mixin feeds
//! the boosted value to the renderer's lightmap gamma.
//!
//! The freecam movement, sprint-compatibility, and camera-turn logic follows
//! the popular Freecam lineage, adapted in part from the MIT-licensed
//! Freecam+ for Horizon; see CREDITS.md and LICENSE for attribution.

use std::cell::RefCell;

use mod_api::{
    self, CameraPoseEvent, CameraType, CameraTypeCycleEvent, ClientHost, ClientTickPostEvent, Flow,
    Hooks, KeyConflictContext, KeyRegistration, MouseScrollingEvent,
    MovementInputEvent, PlayerRef, PlayerTurnEvent, Registrar, RegistrationContext, SettingSpec,
};

const ID: &str = "freecam_lite";
const TOGGLE: &str = "toggle";
const GAMMA_TOGGLE: &str = "gamma_toggle";
const SETTING_SPEED: &str = "speed";
const SETTING_GAMMA: &str = "gamma";

/// Blocks per tick (20 ticks = 1 second).
const DEFAULT_SPEED: f64 = 0.5;
const MIN_SPEED: f64 = 0.1;
const MAX_SPEED: f64 = 8.0;
const SPEED_STEP: f64 = 0.01;

/// Gamma boost level; 1.0 is vanilla's 100% brightness cap, 15.0 is 1500%.
const DEFAULT_GAMMA: f64 = 15.0;
const MIN_GAMMA: f64 = 1.0;
const MAX_GAMMA: f64 = 15.0;
const GAMMA_STEP: f64 = 0.1;
/// One mouse-wheel notch multiplies the speed by this factor.
const WHEEL_STEP: f64 = 1.2;
/// Fraction of the remaining velocity error removed per tick. 0.38 gives a
/// short, smooth ramp up and a roughly 0.4 s glide to a stop after release.
const SMOOTHING: f64 = 0.38;
/// `Entity.turn` degrees per unit for a mouse delta.
const TURN: f64 = 0.15;
const MAX_PITCH: f32 = 90.0;
/// Vanilla's double-tap-forward window, in ticks.
const SPRINT_WINDOW: i32 = 7;

#[derive(Clone, Copy, Default)]
struct Keys {
    forward: bool,
    back: bool,
    left: bool,
    right: bool,
    up: bool,
    down: bool,
}

#[derive(Clone, Copy)]
struct CameraState {
    at: [f64; 3],
    previous: [f64; 3],
    velocity: [f64; 3],
    yaw: f32,
    pitch: f32,
    previous_view: CameraType,
}

/// Vanilla's double-tap-forward logic. `movement_input` listeners own the
/// sprint flag, so outside freecam the mod must request sprint itself:
/// while the sprint key is held, while the player already sprints, or when
/// forward is double-tapped inside the vanilla window.
#[derive(Default)]
struct Sprint {
    previous_forward: bool,
    previous_sneak: bool,
    trigger_time: i32,
}

impl Sprint {
    fn request(
        &mut self,
        forward: bool,
        sneak: bool,
        backward: bool,
        key: bool,
        sprinting: bool,
    ) -> bool {
        if self.trigger_time > 0 {
            self.trigger_time -= 1;
        }
        let old_forward = self.previous_forward;
        let old_sneak = self.previous_sneak;
        self.previous_forward = forward;
        self.previous_sneak = sneak;
        if old_sneak || backward {
            self.trigger_time = 0;
        }
        let mut double_tap = false;
        if !sprinting && forward && !old_forward {
            if self.trigger_time > 0 {
                double_tap = true;
            } else {
                self.trigger_time = SPRINT_WINDOW;
            }
        }
        key || sprinting || double_tap
    }
}

struct State {
    camera: Option<CameraState>,
    anchor: Option<[f64; 3]>,
    anchor_on_ground: bool,
    sprint: Sprint,
    gamma_active: bool,
    gamma_level: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            camera: None,
            anchor: None,
            anchor_on_ground: false,
            sprint: Sprint::default(),
            gamma_active: false,
            gamma_level: DEFAULT_GAMMA,
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn active() -> bool {
    STATE.with_borrow(|s| s.camera.is_some())
}

fn body_anchor() -> Option<([f64; 3], bool)> {
    STATE.with_borrow(|s| s.anchor.map(|anchor| (anchor, s.anchor_on_ground)))
}

fn start(
    at: [f64; 3],
    yaw: f32,
    pitch: f32,
    anchor: [f64; 3],
    on_ground: bool,
    previous_view: CameraType,
) {
    STATE.with_borrow_mut(|s| {
        s.camera = Some(CameraState {
            at,
            previous: at,
            velocity: [0.0; 3],
            yaw,
            pitch,
            previous_view,
        });
        s.anchor = Some(anchor);
        s.anchor_on_ground = on_ground;
        s.sprint = Sprint::default();
    });
}

fn stop() -> Option<CameraType> {
    STATE.with_borrow_mut(|s| {
        s.anchor = None;
        s.anchor_on_ground = false;
        s.camera.take().map(|c| c.previous_view)
    })
}

fn turn(xo: f64, yo: f64) -> bool {
    STATE.with_borrow_mut(|s| {
        let Some(camera) = s.camera.as_mut() else {
            return false;
        };
        camera.yaw += (xo * TURN) as f32;
        camera.pitch = (camera.pitch + (yo * TURN) as f32).clamp(-MAX_PITCH, MAX_PITCH);
        true
    })
}

fn tick(speed: f64, keys: Keys) {
    STATE.with_borrow_mut(|s| {
        let Some(camera) = s.camera.as_mut() else {
            return;
        };
        let target = motion(camera.yaw, keys, speed);
        camera.velocity = approach(camera.velocity, target);
        camera.previous = camera.at;
        for i in 0..3 {
            camera.at[i] += camera.velocity[i];
        }
    });
}

fn view(partial: f32) -> Option<([f64; 3], f32, f32)> {
    STATE.with_borrow(|s| {
        let camera = s.camera?;
        let t = f64::from(partial.clamp(0.0, 1.0));
        Some((
            std::array::from_fn(|i| camera.previous[i] + (camera.at[i] - camera.previous[i]) * t),
            camera.yaw,
            camera.pitch,
        ))
    })
}

fn reset_sprint() {
    STATE.with_borrow_mut(|s| s.sprint = Sprint::default());
}

fn sprint_request(forward: bool, sneak: bool, backward: bool, key: bool, sprinting: bool) -> bool {
    STATE.with_borrow_mut(|s| s.sprint.request(forward, sneak, backward, key, sprinting))
}

fn sanitize_speed(speed: f64) -> f64 {
    if speed.is_finite() {
        speed.clamp(MIN_SPEED, MAX_SPEED)
    } else {
        DEFAULT_SPEED
    }
}

fn sanitize_gamma(level: f64) -> f64 {
    if level.is_finite() {
        level.clamp(MIN_GAMMA, MAX_GAMMA)
    } else {
        DEFAULT_GAMMA
    }
}

fn read_speed(host: &dyn ClientHost) -> f64 {
    sanitize_speed(host.setting_f64(SETTING_SPEED).unwrap_or(DEFAULT_SPEED))
}

fn read_gamma(host: &dyn ClientHost) -> f64 {
    sanitize_gamma(host.setting_f64(SETTING_GAMMA).unwrap_or(DEFAULT_GAMMA))
}

fn update_gamma_level(level: f64) {
    STATE.with_borrow_mut(|s| s.gamma_level = sanitize_gamma(level));
}

fn toggle_gamma() -> bool {
    STATE.with_borrow_mut(|s| {
        s.gamma_active = !s.gamma_active;
        s.gamma_active
    })
}

/// Read by the native lightmap mixin in `src/mixins/gamma.rs`.
pub fn gamma_active() -> bool {
    STATE.with_borrow(|s| s.gamma_active)
}

/// Read by the native lightmap mixin in `src/mixins/gamma.rs`.
pub fn gamma_level() -> f64 {
    STATE.with_borrow(|s| s.gamma_level)
}

fn scrolled_speed(current: f64, steps: i32) -> f64 {
    let next = sanitize_speed(current) * WHEEL_STEP.powi(steps);
    ((next * 100.0).round() / 100.0).clamp(MIN_SPEED, MAX_SPEED)
}

/// Target velocity for this tick. WASD is projected onto the horizontal
/// plane (yaw only, never pitch); Space minus Left Shift is the vertical axis.
fn motion(yaw: f32, keys: Keys, speed: f64) -> [f64; 3] {
    let axis = |plus: bool, minus: bool| f64::from(u8::from(plus)) - f64::from(u8::from(minus));
    let forward = axis(keys.forward, keys.back);
    let strafe = axis(keys.left, keys.right);
    let rise = axis(keys.up, keys.down);

    let radians = f64::from(yaw).to_radians();
    let (sin, cos) = radians.sin_cos();
    let x = strafe * cos - forward * sin;
    let z = forward * cos + strafe * sin;
    let length = x.hypot(z);
    let (x, z) = if length > 0.0 {
        (x / length * speed, z / length * speed)
    } else {
        (0.0, 0.0)
    };
    [x, rise * speed, z]
}

/// Ease the velocity toward `target`. Releasing every key makes the target
/// zero, so the same blend gives a short exponential glide to a full stop.
fn approach(current: [f64; 3], target: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| {
        let mut value = current[i] + (target[i] - current[i]) * SMOOTHING;
        if target[i].abs() < 1.0e-9 && value.abs() < 1.0e-4 {
            value = 0.0;
        }
        value
    })
}

fn held(host: &dyn ClientHost, mapping: &str) -> bool {
    host.mapping_physical_down(mapping)
        .ok()
        .flatten()
        .unwrap_or(false)
}

fn enter(host: &mut dyn ClientHost) {
    if active() || host.camera_entity().is_none() {
        return;
    }
    let Some(player) = host.local_player() else {
        return;
    };
    if player.entity().is_alive(host) == Some(false) {
        return;
    }
    let Some(anchor) = player.entity().position(host) else {
        return;
    };
    let Some(camera) = host.camera() else {
        return;
    };
    let previous_view = host.camera_type();
    let on_ground = host.local_is_on_ground();
    start(
        camera.position,
        camera.yaw,
        camera.pitch,
        anchor,
        on_ground,
        previous_view,
    );
    host.set_local_player_velocity([0.0; 3]);
    host.set_camera_type(CameraType::ThirdPersonBack);
}

fn leave(host: &mut dyn ClientHost) {
    if let Some(view) = stop()
        && host.camera_entity().is_some()
    {
        host.set_camera_type(view);
    }
}

/// Undo the local player's own movement for this tick and keep velocity at
/// zero, so the client keeps reporting the trigger position to the server.
fn freeze_body(host: &mut dyn ClientHost, player: PlayerRef) {
    let Some((anchor, on_ground)) = body_anchor() else {
        return;
    };
    if let Some(current) = player.entity().position(host) {
        let delta = [
            anchor[0] - current[0],
            anchor[1] - current[1],
            anchor[2] - current[2],
        ];
        if delta.iter().any(|v| v.abs() > 1.0e-6) {
            let moved = host.move_local_player_by(delta).ok().flatten();
            let complete = moved.is_some_and(|m| {
                (m[0] - delta[0]).abs() <= 1.0e-3
                    && (m[1] - delta[1]).abs() <= 1.0e-3
                    && (m[2] - delta[2]).abs() <= 1.0e-3
            });
            // If a newly placed block or fast motion blocked the collision
            // move, put the body back exactly without interpolation.
            if !complete {
                let back = [anchor[0] - current[0], anchor[1] - current[1], anchor[2] - current[2]];
                let _ = host.move_local_player_by(back);
            }
        }
    }
    host.set_local_player_velocity([0.0; 3]);
    // Zero velocity skips the move that would normally refresh the ground
    // flag, so put back the flag the body had when freecam was switched on.
    host.set_local_player_on_ground(on_ground);
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new(TOGGLE, "key.keyboard.u")
                .label("key.freecam_lite.toggle")
                .category("key.categories.freecam_lite")
                .context(KeyConflictContext::InGame),
        );
        if let Err(error) = r.register_setting(SettingSpec::range(
            SETTING_SPEED,
            "freecam_lite.setting.speed",
            MIN_SPEED,
            MAX_SPEED,
            SPEED_STEP,
            DEFAULT_SPEED,
        )) {
            eprintln!("[{ID}] speed setting refused: {error:?}");
        }
        r.register_key_mapping(
            KeyRegistration::new(GAMMA_TOGGLE, "key.keyboard.g")
                .label("key.freecam_lite.gamma")
                .category("key.categories.freecam_lite")
                .context(KeyConflictContext::InGame),
        );
        if let Err(error) = r.register_setting(SettingSpec::range(
            SETTING_GAMMA,
            "freecam_lite.setting.gamma",
            MIN_GAMMA,
            MAX_GAMMA,
            GAMMA_STEP,
            DEFAULT_GAMMA,
        )) {
            eprintln!("[{ID}] gamma setting refused: {error:?}");
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        update_gamma_level(read_gamma(host));
        while host.consume_click(ID, GAMMA_TOGGLE) {
            toggle_gamma();
        }
        while host.consume_click(ID, TOGGLE) {
            if active() {
                leave(host);
            } else {
                enter(host);
            }
        }
        if !active() {
            return;
        }
        let Some(player) = host.local_player() else {
            leave(host);
            return;
        };
        if host.camera_entity().is_none() || player.entity().is_alive(host) == Some(false) {
            leave(host);
            return;
        }
        if host.camera_type() != CameraType::ThirdPersonBack {
            host.set_camera_type(CameraType::ThirdPersonBack);
        }

        let speed = read_speed(host);
        let keys = if host.playing() {
            Keys {
                forward: held(host, "key.forward"),
                back: held(host, "key.back"),
                left: held(host, "key.left"),
                right: held(host, "key.right"),
                up: held(host, "key.jump"),
                down: held(host, "key.sneak"),
            }
        } else {
            Keys::default()
        };
        tick(speed, keys);
    }

    fn movement_input(&self, host: &dyn ClientHost, event: &mut MovementInputEvent) {
        if active() {
            event.forward = 0.0;
            event.strafe = 0.0;
            event.jump = false;
            event.sneak = false;
            event.forward_key = false;
            event.backward_key = false;
            event.left_key = false;
            event.right_key = false;
            event.sprint = false;
            reset_sprint();
            return;
        }
        let sprinting = host
            .local_player()
            .and_then(|player| player.entity().is_sprinting(host))
            .unwrap_or(false);
        event.sprint = sprint_request(
            event.forward > 1.0e-5,
            event.sneak,
            event.backward_key,
            event.sprint,
            sprinting,
        );
    }

    fn player_turn(&self, _: &dyn ClientHost, event: &mut PlayerTurnEvent) -> Flow {
        if turn(event.xo, event.yo) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn camera_type_cycle(&self, _: &mut dyn ClientHost, event: &mut CameraTypeCycleEvent<'_>) {
        if active() {
            *event.next = CameraType::ThirdPersonBack;
        }
    }

    fn camera_pose(&self, _: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        if let Some((at, yaw, pitch)) = view(event.partial) {
            *event.position = at;
            event.yaw = yaw;
            event.pitch = pitch;
        }
    }

    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        let steps = event.accumulated[1];
        if !active() || steps == 0 {
            return Flow::Continue;
        }
        let next = scrolled_speed(read_speed(host), steps);
        host.set_setting(ID, SETTING_SPEED, &format!("{next:.2}"));
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasd_never_changes_altitude() {
        for yaw in [-180.0f32, -90.0, 0.0, 45.0, 90.0, 180.0] {
            let keys = Keys {
                forward: true,
                ..Keys::default()
            };
            let v = motion(yaw, keys, 0.5);
            assert_eq!(v[1], 0.0);
            assert!((v[0].hypot(v[2]) - 0.5).abs() < 1e-9);
        }
    }

    #[test]
    fn forward_follows_yaw() {
        let keys = Keys {
            forward: true,
            ..Keys::default()
        };
        let north = motion(0.0, keys, 1.0);
        assert!(north[2] > 0.999 && north[0].abs() < 1e-9);
        let west = motion(90.0, keys, 1.0);
        assert!(west[0] < -0.999 && west[2].abs() < 1e-9);
        let right = motion(
            0.0,
            Keys {
                right: true,
                ..Keys::default()
            },
            1.0,
        );
        assert!(right[0] < -0.999 && right[2].abs() < 1e-9);
    }

    #[test]
    fn diagonals_keep_their_length() {
        let keys = Keys {
            forward: true,
            right: true,
            ..Keys::default()
        };
        let v = motion(37.0, keys, 2.0);
        assert_eq!(v[1], 0.0);
        assert!((v[0].hypot(v[2]) - 2.0).abs() < 1e-9);
    }

    #[test]
    fn space_raises_and_shift_lowers() {
        let up = motion(
            0.0,
            Keys {
                up: true,
                ..Keys::default()
            },
            1.0,
        );
        assert_eq!(up, [0.0, 1.0, 0.0]);
        let down = motion(
            0.0,
            Keys {
                down: true,
                ..Keys::default()
            },
            1.0,
        );
        assert_eq!(down, [0.0, -1.0, 0.0]);
        let both = motion(
            0.0,
            Keys {
                up: true,
                down: true,
                ..Keys::default()
            },
            1.0,
        );
        assert_eq!(both, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn releasing_keys_glides_to_a_stop() {
        let mut v = [1.0, 0.0, 0.0];
        let first = approach(v, [0.0; 3]);
        assert!(first[0] < 1.0 && first[0] > 0.5, "smooth, not instant");
        for _ in 0..40 {
            v = approach(v, [0.0; 3]);
        }
        assert_eq!(v, [0.0; 3]);
    }

    #[test]
    fn acceleration_is_gradual() {
        let first = approach([0.0; 3], [0.5, 0.0, 0.0]);
        assert!(first[0] > 0.0 && first[0] < 0.5);
        let mut v = first;
        for _ in 0..30 {
            v = approach(v, [0.5, 0.0, 0.0]);
        }
        assert!((v[0] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn wheel_scales_and_clamps_speed() {
        assert!((scrolled_speed(0.5, 1) - 0.6).abs() < 1e-9);
        assert!((scrolled_speed(0.5, -1) - 0.42).abs() < 1e-9);
        assert_eq!(scrolled_speed(0.1, -5), MIN_SPEED);
        assert_eq!(scrolled_speed(8.0, 5), MAX_SPEED);
        assert_eq!(sanitize_speed(f64::NAN), DEFAULT_SPEED);
    }

    #[test]
    fn gamma_level_clamps_to_vanilla_to_max() {
        assert_eq!(sanitize_gamma(0.0), MIN_GAMMA);
        assert_eq!(sanitize_gamma(-2.0), MIN_GAMMA);
        assert_eq!(sanitize_gamma(1.0), 1.0);
        assert_eq!(sanitize_gamma(15.0), MAX_GAMMA);
        assert_eq!(sanitize_gamma(999.0), MAX_GAMMA);
        assert_eq!(sanitize_gamma(f64::NAN), DEFAULT_GAMMA);
        assert_eq!(sanitize_gamma(f64::INFINITY), DEFAULT_GAMMA);
    }
}
