//! The drone itself: `flight/DroneSimulationState`, `DronePhysicsModel`, `DroneRateModel` and
//! `DroneCrashModel`. Numbers are floats or doubles exactly where the Java has them.

use std::f64::consts::TAU;

use crate::config::{CollisionSettings, CrashResetMode, CrashSettings, DroneConfig, RateProfile, RealismProfile, ThrottleProfile, clamp};
use crate::input::Poll;

pub type V3 = [f64; 3];
/// min x, y, z, max x, y, z.
pub type Aabb = [f64; 6];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, s: f64) -> V3 {
    a.map(|v| v * s)
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}
/// `Vec3.normalize`.
pub fn normalize(a: V3) -> V3 {
    let l = length(a);
    if l < 1.0e-5 { [0.0; 3] } else { scale(a, 1.0 / l) }
}
fn wrap(degrees: f32) -> f32 {
    let mut d = degrees % 360.0;
    if d >= 180.0 {
        d -= 360.0;
    }
    if d < -180.0 {
        d += 360.0;
    }
    d
}
fn clampd(v: f64, min: f64, max: f64) -> f64 {
    if v < min { min } else { v.min(max) }
}

/// JOML's `Quaternionf`: x, y, z, w.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat(pub [f32; 4]);

impl Quat {
    pub const IDENTITY: Self = Self([0.0, 0.0, 0.0, 1.0]);
    fn axis(axis: [f32; 3], angle: f32) -> Self {
        let (s, c) = (angle * 0.5).sin_cos();
        Self([axis[0] * s, axis[1] * s, axis[2] * s, c])
    }
    /// `this * r`: turns about the drone's own axes.
    fn mul(self, r: Self) -> Self {
        let ([x, y, z, w], [rx, ry, rz, rw]) = (self.0, r.0);
        Self([
            w * rx + x * rw + y * rz - z * ry,
            w * ry - x * rz + y * rw + z * rx,
            w * rz + x * ry - y * rx + z * rw,
            w * rw - x * rx - y * ry - z * rz,
        ])
    }
    fn normalized(self) -> Self {
        let l = self.0.iter().map(|v| v * v).sum::<f32>().sqrt();
        Self(self.0.map(|v| v / l))
    }
    fn slerp(self, to: Self, t: f32) -> Self {
        let cos: f32 = self.0.iter().zip(to.0).map(|(a, b)| a * b).sum();
        let abs = cos.abs();
        let (a, b) = if 1.0 - abs > 1.0e-6 {
            let sin_sq = 1.0 - abs * abs;
            let inv = 1.0 / sin_sq.sqrt();
            let omega = (sin_sq * inv).atan2(abs);
            (((1.0 - t) * omega).sin() * inv, (t * omega).sin() * inv)
        } else {
            (1.0 - t, t)
        };
        let b = if cos >= 0.0 { b } else { -b };
        Self(std::array::from_fn(|i| a * self.0[i] + b * to.0[i]))
    }
    pub fn rotate(self, v: [f32; 3]) -> V3 {
        let [x, y, z, w] = self.0;
        let (xx, yy, zz, ww) = (x * x, y * y, z * z, w * w);
        let (xy, xz, yz, xw, yw, zw) = (x * y, x * z, y * z, x * w, y * w, z * w);
        let k = 1.0 / (xx + yy + zz + ww);
        [
            ((xx - yy - zz + ww) * k * v[0] + 2.0 * (xy - zw) * k * v[1] + 2.0 * (xz + yw) * k * v[2]) as f64,
            (2.0 * (xy + zw) * k * v[0] + (yy - xx - zz + ww) * k * v[1] + 2.0 * (yz - xw) * k * v[2]) as f64,
            (2.0 * (xz - yw) * k * v[0] + 2.0 * (yz + xw) * k * v[1] + (zz - xx - yy + ww) * k * v[2]) as f64,
        ]
    }
    /// `setFromNormalized(Matrix3f)`, `m[column][row]`.
    fn from_matrix(m: [[f32; 3]; 3]) -> Self {
        let trace = m[0][0] + m[1][1] + m[2][2];
        if trace >= 0.0 {
            let t = (trace + 1.0).sqrt();
            let k = 0.5 / t;
            Self([(m[1][2] - m[2][1]) * k, (m[2][0] - m[0][2]) * k, (m[0][1] - m[1][0]) * k, t * 0.5])
        } else if m[0][0] >= m[1][1] && m[0][0] >= m[2][2] {
            let t = (m[0][0] - (m[1][1] + m[2][2]) + 1.0).sqrt();
            let k = 0.5 / t;
            Self([t * 0.5, (m[1][0] + m[0][1]) * k, (m[0][2] + m[2][0]) * k, (m[1][2] - m[2][1]) * k])
        } else if m[1][1] > m[2][2] {
            let t = (m[1][1] - (m[2][2] + m[0][0]) + 1.0).sqrt();
            let k = 0.5 / t;
            Self([(m[1][0] + m[0][1]) * k, t * 0.5, (m[2][1] + m[1][2]) * k, (m[2][0] - m[0][2]) * k])
        } else {
            let t = (m[2][2] - (m[0][0] + m[1][1]) + 1.0).sqrt();
            let k = 0.5 / t;
            Self([(m[0][2] + m[2][0]) * k, (m[2][1] + m[1][2]) * k, t * 0.5, (m[0][1] - m[1][0]) * k])
        }
    }
}

const WORLD_UP: V3 = [0.0, 1.0, 0.0];
const FORWARD: [f32; 3] = [0.0, 0.0, 1.0];
const UP: [f32; 3] = [0.0, 1.0, 0.0];
const RIGHT: [f32; 3] = [-1.0, 0.0, 0.0];

#[derive(Clone, Debug)]
struct Snapshot {
    position: V3,
    velocity: V3,
    orientation: Quat,
    motor_throttle: f32,
    motor_thrust: f32,
    battery_sag_loss: f32,
    camera_angle_deg: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraAngles {
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

#[derive(Clone, Debug)]
pub struct State {
    pub active: bool,
    pub armed: bool,
    pub crashed: bool,
    pub position: V3,
    previous_position: V3,
    pub velocity: V3,
    pub orientation: Quat,
    previous_orientation: Quat,
    pub camera_angle_deg: f32,
    /// Throttle, yaw, pitch, roll.
    pub input: [f32; 4],
    filtered: [f32; 4],
    /// Roll, pitch, yaw, in degrees a second.
    pub rates: [f32; 3],
    pub motor_throttle: f32,
    motor_thrust: f32,
    pub battery_sag_loss: f32,
    pub last_impact_speed: f32,
    pub dimension: Option<String>,
    pub controller_name: String,
    pub escape_down: bool,
    movement_keys: [bool; 7],
    last_health: f32,
    sim_time: f64,
    checkpoint_age: f64,
    pub render_alpha: f32,
    checkpoints: Vec<Snapshot>,
    last_yaw: f32,
    last_roll: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            active: false,
            armed: false,
            crashed: false,
            position: [0.0; 3],
            previous_position: [0.0; 3],
            velocity: [0.0; 3],
            orientation: Quat::IDENTITY,
            previous_orientation: Quat::IDENTITY,
            camera_angle_deg: 0.0,
            input: [0.0; 4],
            filtered: [0.0; 4],
            rates: [0.0; 3],
            motor_throttle: 0.0,
            motor_thrust: 0.0,
            battery_sag_loss: 0.0,
            last_impact_speed: 0.0,
            dimension: None,
            controller_name: String::new(),
            escape_down: false,
            movement_keys: [false; 7],
            last_health: -1.0,
            sim_time: 0.0,
            checkpoint_age: 0.0,
            render_alpha: 1.0,
            checkpoints: Vec::new(),
            last_yaw: 0.0,
            last_roll: 0.0,
        }
    }
}

/// What `activate` starts from.
pub struct Launch {
    pub eye: V3,
    pub yaw: f32,
    pub dimension: String,
    pub controller: String,
    pub camera_angle_deg: f32,
    pub health: f32,
    pub movement_keys: [bool; 7],
}

impl State {
    pub fn activate(&mut self, launch: Launch) {
        *self = Self {
            active: true,
            armed: true,
            position: launch.eye,
            previous_position: launch.eye,
            camera_angle_deg: clamp(launch.camera_angle_deg, -90.0, 90.0),
            dimension: Some(launch.dimension),
            controller_name: launch.controller,
            movement_keys: launch.movement_keys,
            last_health: launch.health.max(0.0),
            ..Self::default()
        };
        self.set_orientation_from_view(launch.yaw, 0.0);
        self.checkpoints.push(self.snapshot());
    }

    pub fn deactivate(&mut self) {
        *self = Self::default();
    }

    /// `recoverFromQuickRearm`: stays where it hit, disarmed.
    pub fn recover_from_quick_rearm(&mut self) {
        self.active = true;
        self.crashed = false;
        self.armed = false;
        self.last_impact_speed = 0.0;
        self.motor_throttle = 0.0;
        self.motor_thrust = 0.0;
        self.battery_sag_loss = 0.0;
        self.filtered = [0.0; 4];
        self.input = [0.0; 4];
        self.rates = [0.0; 3];
        self.sim_time = 0.0;
    }

    pub fn restore_checkpoint(&mut self) -> bool {
        let Some(s) = self.checkpoints.pop() else { return false };
        self.position = s.position;
        self.previous_position = s.position;
        self.velocity = s.velocity;
        self.orientation = s.orientation.normalized();
        self.previous_orientation = self.orientation;
        self.motor_throttle = s.motor_throttle;
        self.motor_thrust = s.motor_thrust;
        self.battery_sag_loss = s.battery_sag_loss;
        self.camera_angle_deg = s.camera_angle_deg;
        self.armed = true;
        self.crashed = false;
        self.filtered = [0.0; 4];
        self.input = [0.0; 4];
        self.last_impact_speed = 0.0;
        self.checkpoint_age = 0.0;
        true
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            position: self.position,
            velocity: self.velocity,
            orientation: self.orientation,
            motor_throttle: self.motor_throttle,
            motor_thrust: self.motor_thrust,
            battery_sag_loss: self.battery_sag_loss,
            camera_angle_deg: self.camera_angle_deg,
        }
    }

    fn consider_checkpoint(&mut self, dt: f64) {
        if !self.active || self.crashed || !self.armed {
            return;
        }
        self.checkpoint_age += dt;
        if self.checkpoint_age >= 1.0 {
            self.checkpoints.push(self.snapshot());
            self.checkpoint_age = 0.0;
        }
    }

    pub fn mark_crash(&mut self, impact_speed: f32) {
        self.crashed = true;
        self.armed = false;
        self.last_impact_speed = impact_speed;
        self.velocity = [0.0; 3];
    }

    /// Any movement key newly pressed.
    pub fn movement_exit_edge(&mut self, down: [bool; 7]) -> bool {
        let edge = down.iter().zip(self.movement_keys).any(|(now, before)| *now && !before);
        self.movement_keys = down;
        edge
    }

    pub fn damage_exit_edge(&mut self, health: f32) -> bool {
        let health = health.max(0.0);
        let dropped = self.last_health >= 0.0 && health + 1.0e-4 < self.last_health;
        self.last_health = health;
        dropped
    }

    pub fn adjust_camera_angle(&mut self, delta: f32) {
        self.camera_angle_deg = clamp(self.camera_angle_deg + delta, -90.0, 90.0);
    }

    /// The basis goes into JOML's matrix by rows and is a mirrored one, so its quaternion comes out
    /// as no turn for a level view: the Fabric mod's drone always starts facing south. Kept as is.
    pub fn set_orientation_from_view(&mut self, yaw: f32, pitch: f32) {
        let (sy, cy) = f64::from(yaw).to_radians().sin_cos();
        let (sp, cp) = f64::from(pitch).to_radians().sin_cos();
        let forward = normalize([-sy * cp, -sp, cy * cp]);
        let mut right = cross(forward, WORLD_UP);
        if dot(right, right) < 1.0e-8 {
            right = [-cy, 0.0, -sy];
        }
        let right = normalize(right);
        let up = normalize(cross(right, forward));
        self.orientation =
            Quat::from_matrix(std::array::from_fn(|i| [right[i] as f32, up[i] as f32, forward[i] as f32])).normalized();
        self.previous_orientation = self.orientation;
        self.last_yaw = wrap(yaw);
        self.last_roll = 0.0;
    }

    pub fn render_position(&self) -> V3 {
        let t = f64::from(clamp(self.render_alpha, 0.0, 1.0));
        std::array::from_fn(|i| self.previous_position[i] + t * (self.position[i] - self.previous_position[i]))
    }

    pub fn camera_angles(&mut self) -> CameraAngles {
        let base = self.previous_orientation.slerp(self.orientation, clamp(self.render_alpha, 0.0, 1.0)).normalized();
        let q = if self.camera_angle_deg.abs() <= 1.0e-7 {
            base
        } else {
            let right = base.rotate(RIGHT).map(|v| v as f32);
            Quat::axis(right, self.camera_angle_deg.to_radians()).mul(base).normalized()
        };
        let forward = q.rotate(FORWARD);
        if forward[0] * forward[0] + forward[2] * forward[2] >= 1.0e-8 {
            self.last_yaw = wrap((-forward[0]).atan2(forward[2]).to_degrees() as f32);
        }
        let pitch = wrap(clampd(-forward[1], -1.0, 1.0).asin().to_degrees() as f32);
        let up = q.rotate(UP);
        let world = sub(WORLD_UP, scale(forward, dot(WORLD_UP, forward)));
        let own = sub(up, scale(forward, dot(up, forward)));
        if dot(world, world) >= 1.0e-8 && dot(own, own) >= 1.0e-8 {
            let (world, own) = (normalize(world), normalize(own));
            let sin = dot(forward, cross(world, own));
            self.last_roll = wrap(sin.atan2(dot(own, world)).to_degrees() as f32);
        }
        CameraAngles { yaw: self.last_yaw, pitch, roll: self.last_roll }
    }
}

/// `DroneRateModel.axisRateDegPerSecond`: Betaflight's rate curve.
pub fn axis_rate(input: f32, rc_rate: f32, super_rate: f32, expo: f32, limit: f32) -> f32 {
    let input = input.min(1.0).max(-1.0);
    let absolute = input.abs();
    let shaped = f64::from(input) * ((1.0 - f64::from(expo)) + f64::from(expo * absolute * absolute * absolute));
    let adjusted = if rc_rate > 2.0 { f64::from(rc_rate) + 14.54 * (f64::from(rc_rate) - 2.0) } else { f64::from(rc_rate) };
    let raw = 200.0 * adjusted * shaped / f64::from((1.0 - absolute * super_rate).min(1.0).max(0.01));
    raw.abs().min(f64::from(limit)).copysign(raw) as f32
}

/// The world as the drone meets it.
pub trait World {
    fn loaded(&mut self, at: V3) -> bool;
    fn water(&mut self, at: V3) -> bool;
    fn lava(&mut self, at: V3) -> bool;
    /// Every box in reach of `swept`: blocks as `settings` lets them collide, entities unless they
    /// already touch `drone`, and the world border.
    fn boxes(&mut self, swept: Aabb, drone: Aabb, settings: &CollisionSettings) -> Vec<Aabb>;
}

/// A step that ended in a crash, with its impact speed.
pub type Crash = Option<f32>;

const HALF_BOX: f64 = 0.175;

fn around(p: V3) -> Aabb {
    [p[0] - HALF_BOX, p[1] - HALF_BOX, p[2] - HALF_BOX, p[0] + HALF_BOX, p[1] + HALF_BOX, p[2] + HALF_BOX]
}
fn moved(b: Aabb, by: V3) -> Aabb {
    std::array::from_fn(|i| b[i] + by[i % 3])
}
fn corners(b: Aabb) -> [V3; 8] {
    std::array::from_fn(|i| [b[(i >> 2 & 1) * 3], b[1 + (i >> 1 & 1) * 3], b[2 + (i & 1) * 3]])
}
/// `1 - e^(-dt / max(floor, seconds))`.
fn alpha(dt: f64, seconds: f32, floor: f64) -> f32 {
    1.0 - (-dt / floor.max(f64::from(seconds))).exp() as f32
}

pub fn hover_rotor_speed(thrust_to_weight: f32) -> f32 {
    clamp((1.0 / f64::from(thrust_to_weight.max(1.0))).sqrt() as f32, 0.05, 0.95)
}
fn expo_shape(t: f32, expo: f32) -> f32 {
    let t = clamp(t, 0.0, 1.0);
    t + expo * (t * t * t - t)
}
pub fn throttle_curve(input: f32, p: &ThrottleProfile, hover: f32) -> f32 {
    let input = clamp(input, 0.0, 1.0);
    let mid = clamp(p.throttle_mid, 0.15, 0.85);
    let expo = clamp(p.throttle_expo, 0.0, 1.0);
    let hover = clamp(hover, 0.05, 0.95);
    if input < mid {
        return clamp(hover * expo_shape(input / mid, expo), 0.0, 1.0);
    }
    clamp(hover + (1.0 - hover) * expo_shape((input - mid) / (1.0 - mid), expo), 0.0, 1.0)
}
fn signed_throttle_curve(input: f32, p: &ThrottleProfile, hover: f32) -> f32 {
    let input = clamp(input, -1.0, 1.0);
    if input.abs() <= 1.0e-6 { 0.0 } else { throttle_curve(input.abs(), p, hover).copysign(input) }
}
fn air_density(y: f64, r: &RealismProfile) -> f32 {
    let altitude = y - 64.0;
    if !r.thin_air_enabled || altitude <= 0.0 {
        return 1.0;
    }
    let floor = 1.0 - clamp(r.thin_air_max_loss, 0.0, 0.8);
    (f64::from(floor) + (1.0 - f64::from(floor)) * (-altitude / 320.0).exp()) as f32
}
fn descent_wash_factor(v: V3, right: V3, up: V3, forward: V3, motor: f32, strength: f32) -> f32 {
    if strength <= 0.0 || motor <= 0.25 {
        return 0.0;
    }
    let descent = (-dot(v, up)).max(0.0);
    if descent < 6.0 {
        return 0.0;
    }
    let trapped = 1.0 - clampd(dot(v, right).hypot(dot(v, forward)) / 18.0, 0.0, 1.0);
    if trapped <= 0.01 {
        return 0.0;
    }
    let descent = clampd((descent - 6.0) / 16.0, 0.0, 1.0);
    let recovery = clampd((f64::from(motor) - 0.45) / 0.55, 0.0, 1.0);
    (f64::from(strength) * descent * recovery * trapped) as f32
}
fn update_axis_rate(current: f32, desired: f32, response: f32, max_acceleration: f32, dt: f64) -> f32 {
    let target = current + (desired - current) * alpha(dt, response, 0.003);
    let max = max_acceleration * dt as f32;
    current + clamp(target - current, -max, max)
}

/// `DronePhysicsModel.step`: one 1/240 second.
pub fn step(s: &mut State, config: &DroneConfig, input: &Poll, world: &mut impl World, dt: f64) -> Crash {
    let no_collision = config.crash.crash_reset_mode == CrashResetMode::NoCollision;
    let armed = s.armed;
    let three_d = config.throttle.three_d_mode;
    let target = if armed {
        [input.throttle, input.yaw, input.pitch, input.roll]
    } else {
        [if three_d { 0.0 } else { -1.0 }, 0.0, 0.0, 0.0]
    };
    let smooth = alpha(dt, 0.050, 0.001);
    for (value, target) in s.filtered.iter_mut().zip(target) {
        *value += (target - *value) * smooth;
    }
    let [throttle, yaw, pitch, roll] = s.filtered;

    let craft = &config.craft;
    let hover = hover_rotor_speed(craft.thrust_to_weight);
    let rotor;
    if three_d {
        let target = if armed { signed_throttle_curve(throttle, &config.throttle, hover) } else { 0.0 };
        let current = clamp(s.motor_thrust, -1.0, 1.0);
        let response = if target.abs() >= current.abs() { craft.motor_spool_up_seconds } else { craft.motor_spool_down_seconds };
        rotor = clamp(current + (target - current) * alpha(dt, response, 0.003), -1.0, 1.0);
        s.motor_throttle = clamp(rotor.abs(), 0.0, 1.0);
    } else {
        let target = if armed { throttle_curve((throttle + 1.0) * 0.5, &config.throttle, hover) } else { 0.0 };
        let current = s.motor_throttle;
        let response = if target >= current { craft.motor_spool_up_seconds } else { craft.motor_spool_down_seconds };
        rotor = clamp(current + (target - current) * alpha(dt, response, 0.003), 0.0, 1.0);
        s.motor_throttle = rotor;
    }
    s.motor_thrust = rotor;
    let motor = s.motor_throttle;

    let realism = &config.realism;
    let angular_load = (f64::from(s.rates[0].abs() + s.rates[1].abs() + s.rates[2].abs()) / 2400.0).min(1.0);
    let load = clamp(motor * (0.65 + angular_load as f32 * 0.35), 0.0, 1.0);
    let target_loss = realism.battery_sag_strength * realism.battery_sag_max_loss * load;
    let response = if target_loss > s.battery_sag_loss { 0.45 } else { realism.sag_recovery_seconds };
    let sag = clamp(
        s.battery_sag_loss + (target_loss - s.battery_sag_loss) * alpha(dt, response, 0.005),
        0.0,
        realism.battery_sag_max_loss,
    );
    s.battery_sag_loss = clamp(sag, 0.0, 1.0);

    let r: &RateProfile = &config.rates;
    let desired = if armed {
        [
            axis_rate(roll, r.roll_rc_rate, r.roll_super_rate, r.roll_expo, 1200.0),
            axis_rate(-pitch, r.pitch_rc_rate, r.pitch_super_rate, r.pitch_expo, 1200.0),
            axis_rate(-yaw, r.yaw_rc_rate, r.yaw_super_rate, r.yaw_expo, 900.0),
        ]
    } else {
        [0.0; 3]
    };
    let inverse_mass = 1.0 / clamp(craft.mass_kg, 0.10, 3.0);
    let (right, up, forward) = (s.orientation.rotate(RIGHT), s.orientation.rotate(UP), s.orientation.rotate(FORWARD));
    let wash_factor = descent_wash_factor(s.velocity, right, up, forward, motor, realism.descent_wash_strength);
    let time = s.sim_time;
    let wash = if wash_factor <= 0.0 {
        [0.0; 3]
    } else {
        let lateral = (time * 37.0 + 0.8).sin() + 0.50 * (time * 73.0 + 2.3).sin();
        let along = (time * 31.0 + 1.9).cos() + 0.45 * (time * 61.0 + 0.2).cos();
        let strength = f64::from(wash_factor) * 1.8;
        add(scale(right, lateral * strength), scale(forward, along * strength * 0.70))
    };

    if armed {
        let error = (0..3).map(|i| (desired[i] - s.rates[i]).abs()).fold(0.0f32, |a, b| a + b);
        let error = (f64::from(error) / 1100.0).min(1.0) as f32;
        let dynamic = clamp(error * 0.90 + angular_load as f32 * 0.20 - 0.16, 0.0, 1.0);
        let imperfection = realism.load_imperfection_strength * dynamic * (0.35 + motor * 0.65);
        let wobble = wash_factor * (0.35 + realism.load_imperfection_strength * 0.65);
        let wave = |speed: f64, phase: f64| (time * speed + phase).sin() as f32;
        let wobbles = [
            wave(22.0, 0.8) * imperfection * 5.5 + wave(41.0, 0.6) * wobble * 10.0,
            wave(19.0, 1.7) * imperfection * 4.8 + wave(37.0, 1.4 + TAU / 4.0) * wobble * 9.5,
            wave(15.0, 2.1) * imperfection * 3.0 + wave(29.0, 2.0) * wobble * 5.5,
        ];
        let responses = [craft.roll_response_seconds, craft.pitch_response_seconds, craft.yaw_response_seconds];
        for i in 0..3 {
            let limit = [8500.0, 7800.0, 5000.0][i] * inverse_mass;
            s.rates[i] = update_axis_rate(s.rates[i], desired[i] + wobbles[i], responses[i], limit, dt);
        }
    }
    let turn = |rate: f32| (f64::from(rate) * dt).to_radians() as f32;
    s.previous_orientation = s.orientation;
    let turned = s
        .orientation
        .mul(Quat::axis([0.0, 1.0, 0.0], turn(s.rates[2])))
        .mul(Quat::axis([1.0, 0.0, 0.0], turn(s.rates[1])))
        .mul(Quat::axis([0.0, 0.0, 1.0], turn(s.rates[0])));
    s.orientation = turned.normalized();

    let density = air_density(s.position[1], realism);
    let gravity = f64::from(clamp(craft.gravity, 2.0, 25.0));
    let fraction = (rotor * rotor).copysign(rotor);
    let thrust = 9.81 * f64::from(craft.thrust_to_weight) * f64::from(fraction) * f64::from(1.0 - sag) * f64::from(density);
    let speed = length(s.velocity);
    let drag = |axis: V3, k: f32| scale(axis, -f64::from(k) * dot(s.velocity, axis) * speed);
    // `up` and the rest are from before this step's turn, as in the Java.
    let acceleration = [
        scale(up, thrust),
        [0.0, -gravity, 0.0],
        drag(right, craft.side_drag),
        drag(up, craft.vertical_drag),
        drag(forward, craft.forward_drag),
        scale(wash, f64::from(inverse_mass)),
    ]
    .into_iter()
    .fold([0.0; 3], add);
    let mut velocity = add(s.velocity, scale(acceleration, dt));

    let attempted = scale(velocity, dt);
    let current = around(s.position);
    if !corners(moved(current, attempted)).into_iter().all(|c| world.loaded(c)) {
        s.velocity = [0.0; 3];
        s.previous_position = s.position;
        s.sim_time += dt;
        return None;
    }
    let allowed = collide(attempted, current, world, &config.collision);
    s.previous_position = s.position;
    s.position = add(s.position, allowed);

    let here = around(s.position);
    let points = corners(here).into_iter().chain([s.position]);
    let wet = points.into_iter().any(|p| (config.collision.water && world.water(p)) || (config.collision.lava && world.lava(p)));
    if wet {
        s.velocity = [0.0; 3];
        s.sim_time += dt;
        return (!no_collision).then(|| length(velocity) as f32);
    }

    if (0..3).any(|i| (attempted[i] - allowed[i]).abs() > 1.0e-7) {
        let (crash, after) = classify(velocity, attempted, allowed, dt, &config.crash);
        velocity = after;
        s.velocity = velocity;
        s.sim_time += dt;
        if no_collision {
            return None;
        }
        if crash.is_some() {
            return crash;
        }
        s.consider_checkpoint(dt);
        return None;
    }
    s.velocity = velocity;
    s.consider_checkpoint(dt);
    s.sim_time += dt;
    None
}

/// `DroneCrashModel.classifyCollision`: a crash, or a glancing hit that slides on.
fn classify(velocity: V3, attempted: V3, allowed: V3, dt: f64, c: &CrashSettings) -> (Crash, V3) {
    let blocked = sub(attempted, allowed);
    if length(blocked) < 1.0e-7 || dt <= 0.0 {
        return (None, velocity);
    }
    let direction = normalize(blocked);
    let speed = dot(velocity, direction).max(0.0);
    let hard = speed >= f64::from(c.hard_impact_speed_threshold)
        || 0.5 * speed * speed >= f64::from(c.hard_impact_energy_threshold);
    if hard || speed > f64::from(c.low_speed_glance_threshold) {
        return (Some(speed as f32), [0.0; 3]);
    }
    let into = dot(velocity, direction);
    let slid = if into > 0.0 { sub(velocity, scale(direction, into)) } else { velocity };
    (None, scale(slid, 0.92))
}

/// `collideBoundingBox` and `Shapes.collide`: y first, then the longer of x and z.
fn collide(movement: V3, start: Aabb, world: &mut impl World, settings: &CollisionSettings) -> V3 {
    let swept = std::array::from_fn(|i| {
        let by = movement[i % 3];
        if i < 3 { start[i] + by.min(0.0) } else { start[i] + by.max(0.0) }
    });
    let boxes = world.boxes(swept, start, settings);
    let mut at = start;
    let mut out = [0.0; 3];
    let order = if movement[0].abs() < movement[2].abs() { [1, 2, 0] } else { [1, 0, 2] };
    for axis in order {
        let mut by = movement[axis];
        for b in &boxes {
            if by.abs() < 1.0e-7 {
                by = 0.0;
                break;
            }
            by = collide_axis(axis, &at, b, by);
        }
        out[axis] = by;
        at[axis] += by;
        at[axis + 3] += by;
    }
    out
}

fn collide_axis(axis: usize, at: &Aabb, b: &Aabb, by: f64) -> f64 {
    const EPS: f64 = 1.0e-7;
    let beside = (0..3).filter(|i| *i != axis).any(|i| at[i + 3] - EPS <= b[i] || at[i] + EPS >= b[i + 3]);
    if beside {
        by
    } else if by > 0.0 {
        let gap = b[axis] - at[axis + 3];
        if gap >= -EPS { by.min(gap) } else { by }
    } else {
        let gap = b[axis + 3] - at[axis];
        if gap <= EPS { by.max(gap) } else { by }
    }
}
