//! The player's eyes as the editor turns and moves them: orbiting, dragging the world, zooming.
//! Flying with the keys is the game's own; [`flight`] says how.
use super::config::{self, Direction};
use crate::api::Ray;
use crate::tuning;
use std::f64::consts::{PI, TAU};
use glam::{DMat4, DVec3, DVec4, Mat4};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

/// What the last frame was drawn with, from the game's world pass: for the mouse's ray.
static DRAWN: Mutex<Option<(Mat4, DVec3)>> = Mutex::new(None);
/// `view_proj` takes positions relative to `camera`.
pub fn drawn(view_proj: [f32; 16], camera: [f64; 3]) {
    *DRAWN.lock().unwrap_or_else(|e| e.into_inner()) = Some((Mat4::from_cols_array(&view_proj), DVec3::from_array(camera)));
}
/// The ray under the mouse, `at` from 0 to 1 across the window.
pub fn mouse_ray(at: [f32; 2]) -> Option<Ray> {
    let (m, camera) = (*DRAWN.lock().unwrap_or_else(|e| e.into_inner()))?;
    let inverse = m.as_dmat4().inverse();
    // Reversed depth: 1 is near.
    let point = |z: f64| {
        let p = inverse * DVec4::new(f64::from(at[0]) * 2.0 - 1.0, 1.0 - f64::from(at[1]) * 2.0, z, 1.0);
        p.truncate() / p.w
    };
    let dir = (point(0.05) - point(1.0)).normalize();
    dir.is_finite().then(|| Ray { from: camera.to_array(), dir: dir.to_array() })
}
/// What the window shows of the world: to the left of its middle and up to its upper edge, one block
/// ahead. As it was drawn last, so it knows the field of view.
fn lens() -> [f64; 2] {
    let far = |at: [f32; 2]| Some(DVec3::from_array(mouse_ray([0.5; 2])?.dir).dot(DVec3::from_array(mouse_ray(at)?.dir)).clamp(0.01, 1.0));
    let tan = |c: f64| (1.0 / (c * c) - 1.0).sqrt();
    match (far([0.0, 0.5]), far([0.5, 0.0])) {
        (Some(x), Some(y)) if x < 1.0 && y < 1.0 => [tan(x), tan(y)],
        _ => [1.24, 0.7],
    }
}
/// How much of the world the window's height shows, one block ahead.
pub fn span() -> f64 {
    lens()[1] * 2.0
}
/// The window's height in pixels.
static HEIGHT: AtomicU32 = AtomicU32::new(900);
pub fn window(height: u32) {
    HEIGHT.store(height.max(1), Ordering::Relaxed);
}
/// Pixels in a point, of which the window is 900 high.
pub fn points() -> f64 {
    f64::from(HEIGHT.load(Ordering::Relaxed)) / 900.0
}
/// Where the camera that drew the last frame is, and where it looks: also without the editor.
pub fn view() -> Option<(DVec3, DVec3)> {
    mouse_ray([0.5; 2]).map(|r| (DVec3::from_array(r.from), DVec3::from_array(r.dir)))
}
/// Where a point of the world lies in the window, 0 to 1; None behind the camera.
pub fn on_screen(p: [f64; 3]) -> Option<[f32; 2]> {
    let (m, camera) = (*DRAWN.lock().unwrap_or_else(|e| e.into_inner()))?;
    let c: DMat4 = m.as_dmat4();
    let q = c * (DVec3::from_array(p) - camera).extend(1.0);
    (q.w > 0.0).then(|| [((q.x / q.w + 1.0) / 2.0) as f32, ((1.0 - q.y / q.w) / 2.0) as f32])
}

/// Held keys: forward, back, left, right, up, down, fast.
pub type Held = [bool; 7];

#[derive(Default, Clone)]
pub struct Camera {
    pub pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
}
/// How the player flies: percent of the game's speed, forward goes where they look, and how long
/// they glide on (None as in the game).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Flight {
    pub speed: f64,
    pub camera: bool,
    pub momentum: Option<f64>,
}
/// The share of the last tick's way that is kept: past 100 % ever more, but never all.
pub fn keeps(momentum: f64) -> f64 {
    if momentum <= 1.0 { momentum.max(0.0) * 0.98 } else { 1.0 - 0.02 / momentum }
}
/// The editor's, while it is open.
pub fn flight() -> Option<Flight> {
    super::is_open().then(|| config::with(|c| Flight { speed: c.fly_speed, camera: c.enhanced_flight && c.direction == Direction::Camera, momentum: c.enhanced_flight.then_some(c.momentum.max(0.0)) }))
}
/// Blocks a tick that the held keys ask for, `speed` for one direction. The game rises at about two
/// thirds of its speed ahead.
pub fn way(yaw: f32, pitch: f32, held: Held, camera: bool, speed: f64) -> DVec3 {
    let on = |a: usize, b: usize| f64::from(i8::from(held[a]) - i8::from(held[b]));
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    let forward = if camera { facing(yaw, pitch) } else { DVec3::new(-sin, 0.0, cos) };
    let to = (forward * on(0, 1) + DVec3::new(cos, 0.0, sin) * on(2, 3)).clamp_length_max(1.0);
    (to + DVec3::Y * on(4, 5) * 0.69) * speed * if held[6] { 2.0 } else { 1.0 }
}
/// Where the camera looks.
pub fn facing(yaw: f32, pitch: f32) -> DVec3 {
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    let (sp, cp) = f64::from(pitch).to_radians().sin_cos();
    DVec3::new(-sin * cp, -sp, cos * cp)
}
impl Camera {
    pub fn start(&mut self, pos: [f64; 3], yaw: f32, pitch: f32) {
        *self = Self { pos, yaw, pitch };
    }
    pub fn turn(&mut self, pixels: [f64; 2]) {
        self.yaw += (pixels[0] * tuning::TURN) as f32;
        self.pitch = (self.pitch + (pixels[1] * tuning::TURN) as f32).clamp(-90.0, 90.0);
    }
    /// The world is taken by the hand: what was under the mouse at `from` comes under `to`. `by`
    /// is 1, or -1 for the other way.
    pub fn drag(&mut self, from: [f32; 2], to: [f32; 2], by: f64) {
        let l = lens();
        let own = |at: [f32; 2]| DVec3::new((0.5 - f64::from(at[0])) * 2.0 * l[0], (0.5 - f64::from(at[1])) * 2.0 * l[1], 1.0).normalize();
        let (a, b) = (own(from), own(to));
        let p = f64::from(self.pitch).to_radians();
        let height = a.y * p.cos() - a.z * p.sin();
        let q = b.y.atan2(b.z) - (height / b.y.hypot(b.z)).clamp(-1.0, 1.0).asin();
        let side = |v: DVec3, p: f64| v.x.atan2(v.y * p.sin() + v.z * p.cos());
        // Straight below and above a small way would be a whole turn.
        let most = (b - a).length() * 2.5;
        let turn = ((side(b, q) - side(a, p) + PI).rem_euclid(TAU) - PI).clamp(-most, most);
        self.yaw += (turn.to_degrees() * by) as f32;
        self.pitch = (self.pitch + ((q - p).clamp(-most, most).to_degrees() * by) as f32).clamp(-90.0, 90.0);
    }
    /// Turns round `center`, which keeps its place in the window.
    pub fn orbit(&mut self, center: [f64; 3], pixels: [f64; 2]) {
        let (yaw, pitch) = (self.yaw, self.pitch);
        self.turn(pixels);
        self.keep(center, yaw, pitch);
    }
    /// Turned from `yaw`, `pitch`: moves so that `center` stays where it was in the window.
    fn keep(&mut self, center: [f64; 3], yaw: f32, pitch: f32) {
        let c = DVec3::from_array(center);
        let base = |yaw: f32, pitch: f32| {
            let f = facing(yaw, pitch);
            let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
            let left = DVec3::new(cos, 0.0, sin);
            [left, f.cross(left), f]
        };
        let off = c - DVec3::from_array(self.pos);
        let parts = base(yaw, pitch).map(|a| a.dot(off));
        let new = base(self.yaw, self.pitch);
        self.pos = (c - new.iter().zip(parts).map(|(a, p)| *a * p).sum::<DVec3>()).to_array();
    }
    /// To the nearest straight look along an axis, round `center`.
    pub fn snap(&mut self, center: [f64; 3]) {
        let (yaw, pitch) = (self.yaw, self.pitch);
        self.yaw = (yaw / 90.0).round() * 90.0;
        self.pitch = (pitch / 90.0).round() * 90.0;
        self.keep(center, yaw, pitch);
    }
    /// Moves so that `point` comes under the ray again: the world is dragged.
    pub fn pan(&mut self, point: [f64; 3], ray: Ray) {
        let (d, f) = (DVec3::from_array(ray.dir), facing(self.yaw, self.pitch));
        let off = DVec3::from_array(point) - DVec3::from_array(self.pos);
        let t = off.dot(f) / d.dot(f);
        if t.is_finite() && t > 0.0 {
            self.pos = (DVec3::from_array(point) - d * t).to_array();
        }
    }
    /// Nearer to what lies `far` ahead under the mouse, or away from it, by lines of the wheel:
    /// far off in long steps, close by in short ones. The point stays under the mouse.
    pub fn zoom(&mut self, dir: [f64; 3], far: f64, lines: f64) {
        let share = 1.0 - (1.0 - tuning::ZOOM).powf(lines.abs());
        let share = if lines < 0.0 { share / (1.0 - share) } else { share };
        let step = (far.min(tuning::ZOOM_FAR) * share).max(tuning::ZOOM_LEAST * lines.abs());
        self.pos = (DVec3::from_array(self.pos) + DVec3::from_array(dir) * step * lines.signum()).to_array();
    }
    pub fn look_at(&mut self, p: [f64; 3]) {
        let d = DVec3::from_array(p) - DVec3::from_array(self.pos);
        if d.length_squared() > 1e-6 {
            self.yaw = (-d.x).atan2(d.z).to_degrees() as f32;
            self.pitch = (-d.y).atan2(d.x.hypot(d.z)).to_degrees() as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn orbiting_keeps_the_middle() {
        let mut c = Camera::default();
        c.start([0.0; 3], 0.0, 0.0);
        c.orbit([0.0, 0.0, 10.0], [90.0 / tuning::TURN, 0.0]);
        assert!((DVec3::from_array(c.pos) - DVec3::new(10.0, 0.0, 10.0)).length() < 1e-3, "{:?}", c.pos);
        // Beside the middle too: as far off, and as far to the side.
        c.start([1.0, 2.0, 3.0], 20.0, 30.0);
        let (center, off) = ([5.0, -4.0, 9.0], |c: &Camera| DVec3::new(5.0, -4.0, 9.0) - DVec3::from_array(c.pos));
        let (d, f) = (off(&c).length(), off(&c).dot(facing(c.yaw, c.pitch)));
        c.orbit(center, [33.0, -21.0]);
        assert!((off(&c).length() - d).abs() < 1e-3 && (off(&c).dot(facing(c.yaw, c.pitch)) - f).abs() < 1e-3);
    }
    #[test]
    fn turning_takes_the_world_along() {
        let l = lens();
        let look = |c: &Camera, at: [f32; 2]| {
            let (sin, cos) = f64::from(c.yaw).to_radians().sin_cos();
            let (f, left) = (facing(c.yaw, c.pitch), DVec3::new(cos, 0.0, sin));
            (f + left * ((0.5 - f64::from(at[0])) * 2.0 * l[0]) + f.cross(left) * ((0.5 - f64::from(at[1])) * 2.0 * l[1])).normalize()
        };
        let mut c = Camera::default();
        for (pitch, from, to) in [(0.0, [0.5, 0.5], [0.7, 0.4]), (35.0, [0.2, 0.7], [0.3, 0.6]), (-40.0, [0.6, 0.3], [0.55, 0.5])] {
            c.start([0.0; 3], 30.0, pitch);
            let was = look(&c, from);
            c.drag(from, to, 1.0);
            assert!((look(&c, to) - was).length() < 1e-4, "at {pitch}");
        }
        // Down at one's feet it stays calm.
        c.start([0.0; 3], 0.0, 90.0);
        c.drag([0.5, 0.49], [0.5, 0.51], 1.0);
        assert!(c.yaw.abs() < 10.0 && c.pitch > 80.0, "{} {}", c.yaw, c.pitch);
    }
    #[test]
    fn dragging_keeps_the_point_under_the_mouse() {
        let mut c = Camera::default();
        c.start([0.0; 3], 0.0, 0.0);
        let dir = DVec3::new(0.3, -0.2, 1.0).normalize();
        c.pan([0.0, 0.0, 10.0], Ray { from: [0.0; 3], dir: dir.to_array() });
        let to = DVec3::new(0.0, 0.0, 10.0) - DVec3::from_array(c.pos);
        assert!((to.normalize() - dir).length() < 1e-9 && c.pos[2].abs() < 1e-9);
    }
    #[test]
    fn zooming_is_fast_far_off_and_can_be_undone() {
        let mut c = Camera::default();
        c.zoom([0.0, 0.0, 1.0], 100.0, 1.0);
        let one = 100.0 * tuning::ZOOM;
        assert!((c.pos[2] - one).abs() < 1e-9);
        c.zoom([0.0, 0.0, 1.0], 100.0 - one, -1.0);
        assert!(c.pos[2].abs() < 1e-9);
        // Many small turns of a trackpad go as far as one of a wheel.
        for _ in 0..10 {
            let far = 100.0 - c.pos[2];
            c.zoom([0.0, 0.0, 1.0], far, 0.1);
        }
        assert!((c.pos[2] - one).abs() < 1e-6);
        // Close by it still moves, and goes through.
        c.zoom([0.0, 0.0, 1.0], 0.0, 2.0);
        assert!((c.pos[2] - one - 2.0 * tuning::ZOOM_LEAST).abs() < 1e-6);
    }
    #[test]
    fn flying_level_or_where_it_looks() {
        let held = |i: usize| std::array::from_fn(|k| k == i);
        assert!((way(0.0, 90.0, held(0), false, 1.0) - DVec3::Z).length() < 1e-9);
        assert!((way(0.0, 90.0, held(0), true, 1.0) + DVec3::Y).length() < 1e-9);
        assert_eq!((way(0.0, 90.0, held(4), true, 1.0), way(0.0, 90.0, held(5), true, 1.0)), (DVec3::Y * 0.69, DVec3::Y * -0.69));
        assert!((way(0.0, 0.0, [true, false, true, false, false, false, true], true, 1.0).length() - 2.0).abs() < 1e-9);
        let mut c = Camera::default();
        c.look_at([-5.0, 0.0, 0.0]);
        assert!((c.yaw - 90.0).abs() < 1e-3 && c.pitch.abs() < 1e-3);
    }
}
