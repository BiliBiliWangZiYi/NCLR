#[derive(Default)]
pub struct Camera {
    pub position: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub input: [f64; 3],
    pub fast: bool,
    pub speed_step: i32,
    pub velocity: [f64; 3],
}
const MAX_FRAME_SECONDS: f64 = 0.1;
const BASE_SPEED: f64 = 8.;
const BOOST: f64 = 3.;

impl Camera {
    pub fn scroll(&mut self, steps: i32) {
        self.speed_step = self.speed_step.saturating_add(steps).clamp(-16, 12);
    }

    pub fn speed(&self) -> f64 {
        BASE_SPEED * 2f64.powf(self.speed_step as f64 / 4.0)
    }

    pub fn turn(&mut self, x: f64, y: f64) {
        self.yaw += (x * 0.15) as f32;
        self.pitch = (self.pitch + (y * 0.15) as f32).clamp(-90., 90.);
    }

    pub fn glide(&mut self, seconds: f64) {
        let seconds = seconds.min(MAX_FRAME_SECONDS);
        if seconds <= 0. {
            return;
        }
        let previous = self.position;
        self.advance(seconds);
        for axis in 0..3 {
            let target = (self.position[axis] - previous[axis]) / seconds;
            self.velocity[axis] += (target - self.velocity[axis]) * (1. - (-12. * seconds).exp());
            self.position[axis] = previous[axis] + self.velocity[axis] * seconds;
        }
    }

    pub fn advance(&mut self, seconds: f64) {
        let [left, up, forward] = self.input;
        let (sin, cos) = (self.yaw as f64).to_radians().sin_cos();
        let distance =
            seconds.min(MAX_FRAME_SECONDS) * self.speed() * if self.fast { BOOST } else { 1. }
                / left.hypot(forward).hypot(up).max(1.);
        for (position, direction) in self.position.iter_mut().zip([
            left * cos - forward * sin,
            up,
            forward * cos + left * sin,
        ]) {
            *position += direction * distance;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_is_bounded_and_reversible() {
        let mut c = Camera::default();
        c.scroll(4);
        assert_eq!(c.speed(), 16.);
        c.scroll(-4);
        assert_eq!(c.speed(), 8.);
        c.scroll(i32::MIN);
        assert_eq!(c.speed(), 0.5);
        c.scroll(i32::MAX);
        assert_eq!(c.speed(), 64.);
    }

    #[test]
    fn diagonal_speed_is_capped() {
        let mut cam = Camera {
            input: [1., 1., 1.],
            ..Default::default()
        };
        cam.advance(0.05);
        let [x, y, z] = cam.position;
        assert!((x.hypot(y).hypot(z) - 0.4).abs() < 1e-6);
    }

    #[test]
    fn yaw_rotates_forward_and_pitch_clamps() {
        let mut cam = Camera {
            input: [0., 0., 1.],
            ..Default::default()
        };
        cam.turn(600., 1000.);
        cam.advance(0.1);
        assert_eq!(cam.pitch, 90.);
        assert!((cam.position[0] + 0.8).abs() < 1e-6);
        assert!(cam.position[2].abs() < 1e-6);
    }

    #[test]
    fn boost_and_frame_stall_limit() {
        let mut cam = Camera {
            input: [0., -1., 0.],
            fast: true,
            ..Default::default()
        };
        cam.advance(3.);
        assert!((cam.position[1] + 2.4).abs() < 1e-6);
    }
}

#[cfg(test)]
mod glide_tests {
    use super::*;

    #[test]
    fn smoothing_eases_in_and_stops_without_reversing() {
        let mut camera = Camera {
            input: [0., 0., 1.],
            ..Default::default()
        };
        camera.glide(0.05);
        assert!(camera.position[2] > 0. && camera.position[2] < 0.4);
        camera.input = [0.; 3];
        let start = camera.position[2];
        for _ in 0..100 {
            camera.glide(0.05);
        }
        assert!(camera.position[2] > start && camera.position[2] < 0.41);
        assert!(camera.velocity[2].abs() < 1e-6);
    }
}
