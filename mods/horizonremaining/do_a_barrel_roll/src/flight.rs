//! `flight/RotationModifiers.java`, `ModConfig.configureRotation`, the elytra look rotation of
//! `ClientPlayerEntityMixin`, the momentum mouse and the two HUD widgets.
use crate::config::{Config, Sensitivity};
use crate::expr::{Expression, Vars};
use std::f64::consts::PI;

pub const TORAD: f64 = PI / 180.0;
pub const TODEG: f64 = 1.0 / TORAD;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rotation {
    pub pitch: f64,
    pub yaw: f64,
    pub roll: f64,
}

/// `net.minecraft.util.SmoothDouble`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SmoothDouble {
    target: f64,
    remaining: f64,
    last: f64,
}

impl SmoothDouble {
    pub const ZERO: SmoothDouble = SmoothDouble { target: 0.0, remaining: 0.0, last: 0.0 };

    pub fn next(&mut self, value: f64, time: f64) -> f64 {
        self.target += value;
        let mut delta = self.target - self.remaining;
        let amount = self.last + 0.5 * (delta - self.last);
        let sign = if delta == 0.0 { 0.0 } else { delta.signum() };
        if sign * delta > sign * self.last {
            delta = amount;
        }
        self.last = amount;
        self.remaining += delta * time;
        delta * time
    }
}

/// The keys held for `buttonControls`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Keys {
    pub pitch_up: bool,
    pub pitch_down: bool,
    pub yaw_left: bool,
    pub yaw_right: bool,
    pub roll_left: bool,
    pub roll_right: bool,
}

pub struct Context {
    /// `getXRot`, `getYRot`, roll, in degrees.
    pub current: Rotation,
    /// Seconds since the last frame.
    pub delta: f64,
    pub keys: Keys,
    pub velocity: [f64; 3],
    pub look: [f64; 3],
}

impl Context {
    fn vars(&self) -> Vars {
        let [vx, vy, vz] = self.velocity;
        Vars::from([
            ("pitch", self.current.pitch),
            ("yaw", self.current.yaw),
            ("roll", self.current.roll),
            ("velocity_length", (vx * vx + vy * vy + vz * vz).sqrt()),
            ("velocity_x", vx),
            ("velocity_y", vy),
            ("velocity_z", vz),
            ("look_x", self.look[0]),
            ("look_y", self.look[1]),
            ("look_z", self.look[2]),
        ])
    }
}

/// The five compiled formulas, `None` where one does not parse.
pub struct Formulas {
    source: [String; 5],
    compiled: [Option<Expression>; 5],
}

impl Formulas {
    pub fn new(source: &[String; 5]) -> Self {
        Formulas {
            source: source.clone(),
            compiled: std::array::from_fn(|i| crate::expr::parse(&source[i]).ok()),
        }
    }
    pub fn source(&self) -> &[String; 5] {
        &self.source
    }
    fn eval(&self, i: usize, default: f64, vars: &Vars) -> f64 {
        self.compiled[i].as_ref().map_or(default, |f| f(vars))
    }
}

fn fix_nan(mut r: Rotation, stage: &str) -> Rotation {
    for (value, axis) in [(&mut r.pitch, "pitch"), (&mut r.yaw, "yaw"), (&mut r.roll, "roll")] {
        if value.is_nan() {
            *value = 0.0;
            eprintln!("[{}] WARN NaN found in {axis} for {stage}, setting to 0 as fallback", crate::MOD_ID);
        }
    }
    r
}

/// `doABarrelRoll$changeElytraLook` up to the vector math: the early modifiers, sensitivity and
/// the late modifiers. `track` sees the rotation last, with the current roll (the Star Fox
/// listener, priority 999999).
pub fn modify(
    config: &Config,
    formulas: &Formulas,
    smoothers: &mut [SmoothDouble; 3],
    sensitivity: &Sensitivity,
    ctx: &Context,
    input: Rotation,
    track: impl FnOnce(f64, f64),
) -> Rotation {
    let mut r = fix_nan(input, "INPUT");
    // `configureRotation` (priority 1000).
    if !config.switch_roll_and_yaw {
        std::mem::swap(&mut r.yaw, &mut r.roll);
    }
    if config.invert_pitch {
        r.pitch = -r.pitch;
    }
    // `buttonControls(1800)` (priority 2000).
    let step = 1800.0 * ctx.delta;
    let axis = |negative: bool, positive: bool| {
        (if negative { -step } else { 0.0 }) + if positive { step } else { 0.0 }
    };
    r.pitch += axis(ctx.keys.pitch_up, ctx.keys.pitch_down);
    r.yaw += axis(ctx.keys.yaw_left, ctx.keys.yaw_right);
    r.roll += axis(ctx.keys.roll_left, ctx.keys.roll_right);
    r = fix_nan(r, "EARLY_CAMERA_MODIFIERS");
    r = Rotation {
        pitch: r.pitch * sensitivity.pitch,
        yaw: r.yaw * sensitivity.yaw,
        roll: r.roll * sensitivity.roll,
    };
    r = fix_nan(r, "SENSITIVITY");
    if config.simulate_control_surface_efficacy {
        let vars = ctx.vars();
        r.pitch *= formulas.eval(2, 1.0, &vars);
        r.yaw *= formulas.eval(4, 1.0, &vars);
        r.roll *= formulas.eval(3, 1.0, &vars);
    }
    let smooth = &config.camera_smoothing;
    for ((value, smoother), amount) in [&mut r.pitch, &mut r.yaw, &mut r.roll]
        .into_iter()
        .zip(smoothers.iter_mut())
        .zip([smooth.pitch, smooth.yaw, smooth.roll])
    {
        if amount != 0.0 {
            *value = smoother.next(*value, 1.0 / amount * ctx.delta);
        }
    }
    let roll = ctx.current.roll * TORAD;
    if config.enable_banking {
        let mut vars = ctx.vars();
        vars.insert("banking_strength", config.banking_strength);
        let number = |x: f64| if x.is_nan() { 0.0 } else { x };
        let x = number(formulas.eval(0, 0.0, &vars)) * ctx.delta;
        let y = number(formulas.eval(1, 0.0, &vars)) * ctx.delta;
        // `addAbsolute`.
        let (sin, cos) = roll.sin_cos();
        r.pitch = r.pitch - y * cos - x * sin;
        r.yaw = r.yaw - y * sin + x * cos;
    }
    if config.automatic_righting {
        let cutoff = (10.0f64 / 3.0).sqrt();
        if -cutoff < roll && roll < cutoff {
            let amount = -roll.powf(3.0) / 3.0 + roll;
            r.roll -= amount * 10.0 * config.righting_strength * ctx.delta;
        }
    }
    track(ctx.current.roll, r.roll);
    fix_nan(r, "LATE_CAMERA_MODIFIERS")
}

type V = [f64; 3];

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn rotate_x(v: V, a: f64) -> V {
    let (s, c) = a.sin_cos();
    [v[0], v[1] * c - v[2] * s, v[1] * s + v[2] * c]
}
fn rotate_y(v: V, a: f64) -> V {
    let (s, c) = a.sin_cos();
    [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
}
fn rotate_z(v: V, a: f64) -> V {
    let (s, c) = a.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
}
/// JOML `rotateAxis` for a unit axis.
fn rotate_axis(v: V, angle: f64, k: V) -> V {
    let (s, c) = angle.sin_cos();
    let kxv = cross(k, v);
    let along = dot(k, v) * (1.0 - c);
    std::array::from_fn(|i| v[i] * c + kxv[i] * s + k[i] * along)
}

/// What `changeElytraLook(pitch, yaw, roll)` does with the view: the two `turn` arguments and
/// the change in roll. `forward` is `getForward()`.
pub fn elytra_look(current: Rotation, forward: [f32; 3], delta: Rotation) -> (f64, f64, f32) {
    let mut facing: V = forward.map(f64::from);
    let mut left: V = [1.0, 0.0, 0.0];
    left = rotate_z(left, -current.roll * TORAD);
    left = rotate_x(left, -current.pitch * TORAD);
    left = rotate_y(left, -(current.yaw + 180.0) * TORAD);
    // The arguments reach this as floats.
    let (pitch, yaw, roll) = (delta.pitch as f32 as f64, delta.yaw as f32 as f64, delta.roll as f32 as f64);
    facing = rotate_axis(facing, -0.15 * pitch * TORAD, left);
    let up = cross(facing, left);
    facing = rotate_axis(facing, 0.15 * yaw * TORAD, up);
    left = rotate_axis(left, 0.15 * yaw * TORAD, up);
    left = rotate_axis(left, 0.15 * roll * TORAD, facing);
    let new_pitch = -facing[1].asin() * TODEG;
    let new_yaw = -facing[0].atan2(facing[2]) * TODEG;
    let normal_left = rotate_y([1.0, 0.0, 0.0], -(new_yaw + 180.0) * TORAD);
    let new_roll = -dot(cross(left, normal_left), facing).atan2(dot(left, normal_left)) * TODEG;
    let delta_y = new_pitch - current.pitch;
    let delta_x = new_yaw - current.yaw;
    (delta_x / 0.15, delta_y / 0.15, (new_roll - current.roll) as f32)
}

/// The momentum mouse: adds the movement to the stick and returns what it turns this frame.
pub fn momentum(stick: &mut [f64; 2], movement: [f64; 2], deadzone: f64, delta: f64) -> [f64; 2] {
    let scale = f64::from(1.0f32 / 300.0);
    stick[0] += movement[0] * scale;
    stick[1] += movement[1] * scale;
    let length = stick[0] * stick[0] + stick[1] * stick[1];
    if length > 1.0 {
        let l = length.sqrt();
        stick[0] /= l;
        stick[1] /= l;
    }
    if stick[0] * stick[0] + stick[1] * stick[1] < deadzone * deadzone {
        return [0.0, 0.0];
    }
    let gain = f64::from(1200.0 * delta as f32);
    [stick[0] * gain, stick[1] * gain]
}

/// `ModMath.forBresenhamLine`.
pub fn bresenham(mut x0: i32, mut y0: i32, x1: i32, y1: i32, out: &mut Vec<[i32; 2]>) {
    let (dx, dy) = ((x1 - x0).abs(), (y1 - y0).abs());
    let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
    let mut err = dx - dy;
    loop {
        out.push([x0, y0]);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 > -dy {
            err -= dy;
            x0 += sx;
        }
        if e2 < dx {
            err += dx;
            y0 += sy;
        }
    }
}

/// `HorizonLineWidget.render`: the pixels to invert.
pub fn horizon_line(width: i32, height: i32, roll: f64, pitch: f64, out: &mut Vec<[i32; 2]>) {
    let (mut x, mut y) = (width / 2 - 1, height / 2 - 1);
    let roll = roll * -TORAD;
    let mut v = [roll.cos(), roll.sin()];
    let shift = pitch * f64::from(height) * 0.007;
    // `perpendicular()` is (y, -x); `Math.round` is half up.
    x += (v[1] * shift + 0.5).floor() as i32;
    y += (-v[0] * shift + 0.5).floor() as i32;
    for _ in 0..2 {
        v = [-v[0], -v[1]];
        bresenham(
            x + (v[0] * 10.0) as i32,
            y + (v[1] * 10.0) as i32,
            x + (v[0] * 50.0) as i32,
            y + (v[1] * 50.0) as i32,
            out,
        );
    }
}

/// `MomentumCrosshairWidget.render`: its line's pixels, and where the crosshair moves.
pub fn momentum_widget(width: i32, height: i32, stick: [f64; 2], out: &mut Vec<[i32; 2]>) -> [i32; 2] {
    let (x, y) = (width / 2, height / 2 - 1);
    let v = [stick[0] * 50.0, stick[1] * 50.0];
    let length = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if length * length > 100.0 {
        let shorten = length.min(10.0) / length;
        let line = [v[0] - v[0] * shorten, v[1] - v[1] * shorten];
        bresenham(x, y, x + line[0] as i32, y + line[1] as i32, out);
    }
    [v[0] as i32, v[1] as i32]
}

/// Vanilla's `updateFallFlyingMovement`: the glide step thrust is added after.
pub fn glide(v: [f64; 3], look: [f64; 3], pitch: f32, gravity: f64) -> [f64; 3] {
    let lean = f64::from(pitch) * TORAD;
    let look_h = (look[0] * look[0] + look[2] * look[2]).sqrt();
    let move_h = (v[0] * v[0] + v[2] * v[2]).sqrt();
    let lift = lean.cos().powi(2);
    let mut m = [v[0], v[1] + gravity * (-1.0 + lift * 0.75), v[2]];
    if m[1] < 0.0 && look_h > 0.0 {
        let convert = m[1] * -0.1 * lift;
        m = [m[0] + look[0] * convert / look_h, m[1] + convert, m[2] + look[2] * convert / look_h];
    }
    if lean < 0.0 && look_h > 0.0 {
        let convert = move_h * -lean.sin() * 0.04;
        m = [m[0] - look[0] * convert / look_h, m[1] + convert * 3.2, m[2] - look[2] * convert / look_h];
    }
    if look_h > 0.0 {
        m[0] += (look[0] / look_h * move_h - m[0]) * 0.1;
        m[2] += (look[2] / look_h * move_h - m[2]) * 0.1;
    }
    [m[0] * f64::from(0.99_f32), m[1] * f64::from(0.98_f32), m[2] * f64::from(0.99_f32)]
}

/// The velocity whose glide step comes out `push` faster than `v`'s.
pub fn before_glide(v: [f64; 3], push: [f64; 3], look: [f64; 3], pitch: f32, gravity: f64) -> [f64; 3] {
    let now = glide(v, look, pitch, gravity);
    let mut u = v;
    for _ in 0..32 {
        let out = glide(u, look, pitch, gravity);
        u = std::array::from_fn(|i| u[i] + now[i] + push[i] - out[i]);
    }
    u
}

/// The horizontal velocity `[x, z]` turned so that its angle from the look grows by `roll`
/// degrees.
pub fn turn_flight(v: [f64; 2], roll: f32) -> [f64; 2] {
    let (sin, cos) = (f64::from(roll) * TORAD).sin_cos();
    [v[0] * cos + v[1] * sin, -v[0] * sin + v[1] * cos]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forward(pitch: f64, yaw: f64) -> [f32; 3] {
        let (p, y) = (pitch * TORAD, -yaw * TORAD);
        [(y.sin() * p.cos()) as f32, (-p.sin()) as f32, (y.cos() * p.cos()) as f32]
    }

    #[test]
    fn roll_alone_only_rolls() {
        let at = Rotation { pitch: 20.0, yaw: 40.0, roll: 0.0 };
        let (x, y, roll) = elytra_look(at, forward(20.0, 40.0), Rotation { pitch: 0.0, yaw: 0.0, roll: 100.0 });
        assert!(x.abs() < 1e-4 && y.abs() < 1e-4, "{x} {y}");
        assert!((f64::from(roll).abs() - 15.0).abs() < 1e-4, "{roll}");
    }

    #[test]
    fn pitch_follows_the_roll() {
        // Banked a quarter turn, pulling the nose turns the heading instead.
        let at = Rotation { pitch: 0.0, yaw: 0.0, roll: 90.0 };
        let (x, y, _) = elytra_look(at, forward(0.0, 0.0), Rotation { pitch: 100.0, yaw: 0.0, roll: 0.0 });
        assert!((x.abs() * 0.15 - 15.0).abs() < 1e-3, "{x}");
        assert!(y.abs() < 1e-3, "{y}");
    }

    #[test]
    fn level_and_unrolled_mouse_y_is_pitch() {
        let at = Rotation::default();
        let (x, y, roll) = elytra_look(at, forward(0.0, 0.0), Rotation { pitch: 40.0, yaw: 0.0, roll: 0.0 });
        assert!(x.abs() < 1e-4 && (y * 0.15 - 6.0).abs() < 1e-4 && roll.abs() < 1e-4, "{x} {y} {roll}");
    }

    #[test]
    fn default_controls_bank_and_yaw() {
        let config = Config { camera_smoothing: Sensitivity { pitch: 0.0, yaw: 0.0, roll: 0.0 }, enable_banking: false, ..Config::default() };
        let formulas = Formulas::new(&config.formulas);
        let ctx = Context {
            current: Rotation::default(),
            delta: 0.01,
            keys: Keys { yaw_right: true, ..Keys::default() },
            velocity: [0.0; 3],
            look: [0.0, 0.0, 1.0],
        };
        let out = modify(&config, &formulas, &mut Default::default(), &config.desktop, &ctx, Rotation { pitch: 3.0, yaw: 5.0, roll: 0.0 }, |_, _| {});
        // Mouse x rolls; the yaw key yaws (1800 a second, sensitivity 0.4).
        assert_eq!(out, Rotation { pitch: 3.0, yaw: 7.2, roll: 5.0 });
    }

    #[test]
    fn thrust_comes_out_of_the_glide() {
        for (pitch, v) in [(10.0_f32, [0.3, -0.2, 1.1]), (-30.0, [0.0, 0.1, 0.8]), (60.0, [0.5, -1.0, 0.5])] {
            let p = f64::from(pitch) * TORAD;
            let look = [0.0, -p.sin(), p.cos()];
            let push = look.map(|l| l * 0.1);
            let want = glide(v, look, pitch, 0.08);
            let got = glide(before_glide(v, push, look, pitch, 0.08), look, pitch, 0.08);
            for i in 0..3 {
                assert!((got[i] - want[i] - push[i]).abs() < 1e-9, "{pitch}: {got:?} {want:?}");
            }
        }
    }

    #[test]
    fn model_turns_from_the_look() {
        // Looking south (+z), flying south: a roll of 90 reads as flight 90 degrees toward +x.
        let turned = turn_flight([0.0, 1.0], 90.0);
        assert!((turned[0] - 1.0).abs() < 1e-9 && turned[1].abs() < 1e-9);
    }
}
