// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The menu's camera: flights between poses, the slow drift and the mouse parallax.
use super::fnr_dreams_mth::{self as mth, DEG, lerp};
use glam::{Mat4, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
}

impl Pose {
    pub fn look_at(eye: Vec3, target: Vec3, fov: f32) -> Self {
        let d = target - eye;
        // Mth.atan2 is table driven; the difference stays under a hundredth of a degree.
        let yaw = (d.z as f64).atan2(d.x as f64).to_degrees() as f32 - 90.0;
        let flat = (d.x * d.x + d.z * d.z).sqrt() as f64;
        let pitch = -((d.y as f64).atan2(flat).to_degrees()) as f32;
        Self { pos: eye, yaw, pitch, fov }
    }
}

pub struct Camera {
    from: Pose,
    to: Pose,
    progress: f32,
    duration: f32,
    arc: f32,
    parallax: [f32; 2],
    parallax_weight: f32,
    time: f32,
    now: Pose,
    pub roll: f32,
    pub far: f32,
}

impl Camera {
    pub fn new(pose: Pose) -> Self {
        Self {
            from: pose,
            to: pose,
            progress: 1.0,
            duration: 1.0,
            arc: 0.0,
            parallax: [0.0; 2],
            parallax_weight: 0.0,
            time: 0.0,
            now: pose,
            roll: 0.0,
            far: 100.0,
        }
    }
    pub fn snap_to(&mut self, pose: Pose) {
        (self.from, self.to, self.now) = (pose, pose, pose);
        self.progress = 1.0;
        self.roll = 0.0;
    }
    pub fn fly_to(&mut self, pose: Pose, seconds: f32, arc: f32) {
        self.from = self.now;
        self.to = pose;
        self.progress = 0.0;
        self.duration = seconds;
        self.arc = arc;
    }
    /// Moves the goal without restarting the flight.
    pub fn retarget(&mut self, pose: Pose) {
        self.to = pose;
        if self.arrived() {
            self.from = pose;
        }
    }
    pub fn progress(&self) -> f32 {
        self.progress
    }
    pub fn arrived(&self) -> bool {
        self.progress >= 1.0
    }
    pub fn pose(&self) -> Pose {
        self.now
    }
    /// `mouse` is -1 to 1 across the window.
    pub fn update(&mut self, dt: f32, mouse: [f32; 2], parallax: bool) {
        self.time += dt;
        self.progress = (self.progress + dt / self.duration).min(1.0);
        let t = ease(self.progress);
        let mut pos = self.from.pos + (self.to.pos - self.from.pos) * t;
        pos.y += self.arc * 4.0 * t * (1.0 - t);
        let yaw = self.from.yaw + mth::wrap_degrees(self.to.yaw - self.from.yaw) * t;
        let pitch = lerp(t, self.from.pitch, self.to.pitch);
        let follow = 1.0 - (-dt * 4.0).exp();
        let goal = if parallax && self.arrived() { 1.0 } else { 0.0 };
        self.parallax_weight += (goal - self.parallax_weight) * (1.0 - (-dt * 2.0).exp());
        for (p, m) in self.parallax.iter_mut().zip(mouse) {
            *p += (m - *p) * follow;
        }
        if !self.parallax.iter().all(|p| p.is_finite()) {
            self.parallax = [0.0; 2];
        }
        let ([px, py], w) = (self.parallax, self.parallax_weight);
        let drift_x = mth::sin(self.time * 0.35) * 0.04;
        let drift_y = mth::sin(self.time * 0.5 + 1.3) * 0.025;
        let right = Vec3::new(-mth::cos(yaw * DEG), 0.0, -mth::sin(yaw * DEG));
        pos += right * ((px * 0.18 + drift_x) * w);
        pos.y += (py * 0.1 + drift_y) * w;
        self.now = Pose {
            pos,
            yaw: yaw - px * 1.2 * w,
            pitch: pitch + py * 0.8 * w,
            fov: lerp(t, self.from.fov, self.to.fov),
        };
    }
    pub fn view(&self) -> Mat4 {
        Mat4::from_rotation_z(self.roll * DEG)
            * Mat4::from_rotation_x(self.now.pitch * DEG)
            * Mat4::from_rotation_y((self.now.yaw + 180.0) * DEG)
            * Mat4::from_translation(-self.now.pos)
    }
    /// OpenGL clip space (z from -1 to 1), as the original's own maths uses it.
    pub fn projection(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh_gl(self.now.fov * DEG, aspect, 0.05, self.far)
    }
    /// From the near plane into the scene through a point of the picture, -1 to 1 right and up.
    pub fn ray(&self, [x, y]: [f32; 2], aspect: f32) -> [Vec3; 2] {
        let back = (self.projection(aspect) * self.view()).inverse();
        let [near, far] = [-1.0, 1.0].map(|z| back.project_point3(Vec3::new(x, y, z)));
        [near, (far - near).normalize()]
    }
}

fn ease(t: f32) -> f32 {
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

/// An OpenGL projection as reversed depth from 1 (near) to 0 (far), what the GPU gets.
pub fn reversed(gl: Mat4) -> Mat4 {
    let mut m = gl.to_cols_array_2d();
    for c in &mut m {
        c[2] = 0.5 * c[3] - 0.5 * c[2];
    }
    Mat4::from_cols_array_2d(&m)
}
