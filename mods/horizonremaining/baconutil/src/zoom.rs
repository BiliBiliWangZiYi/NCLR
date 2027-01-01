use std::time::Instant;

pub const DEFAULT: f32 = 15.;

// Old builds saved scroll changes too
// Keep the quarter steps and drop the old 3x default
pub fn starting_zoom(value: f32, legacy: bool) -> f32 {
    if !value.is_finite() || (legacy && (value == 3. || (value * 4.).fract() != 0.)) {
        DEFAULT
    } else {
        value.max(1.25)
    }
}

#[derive(Default)]
pub struct Lens {
    held: bool,
    start: Option<Instant>,
    from: f64,
    target: f64,
    seconds: f64,
}

impl Lens {
    // Use log zoom so every doubling takes the same time
    fn log_zoom(&self, now: Instant) -> f64 {
        let Some(start) = self.start else { return 0. };
        let progress = (now.duration_since(start).as_secs_f64() / self.seconds).min(1.);
        if progress >= 1. {
            return self.target;
        }
        let delta = self.target - self.from;
        self.from + delta * progress * progress * (3. - 2. * progress)
    }

    fn animate(&mut self, now: Instant, target: f64, seconds: f64) {
        self.from = self.log_zoom(now);
        self.start = Some(now);
        self.target = target;
        self.seconds = seconds;
    }

    pub fn hold(&mut self, now: Instant, down: bool, preset: f32) {
        if down != self.held {
            self.held = down;
            self.animate(
                now,
                if down { (preset as f64).ln() } else { 0. },
                if down { 0.22 } else { 0.18 },
            );
        }
    }

    pub fn scroll(&mut self, now: Instant, steps: i32) -> bool {
        if !self.held {
            return false;
        }
        if steps != 0 {
            // Keep the projection matrix in range
            let next = (self.target + steps as f64 * 1.2f64.ln())
                .clamp(0., (f32::MAX as f64 / 1024.).ln());
            self.animate(now, next, 0.095);
        }
        true
    }

    pub fn sensitivity(&self, now: Instant) -> f64 {
        (-self.log_zoom(now)).exp()
    }

    pub fn fov(&self, now: Instant, base: f32) -> f32 {
        let ratio = self.sensitivity(now);
        if ratio == 1. {
            return base;
        }
        // Scale focal length so 2x actually looks twice as big
        (2. * (((base as f64).to_radians() * 0.5).tan() * ratio).atan()).to_degrees() as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn smooth_hold_scroll_release_and_reset() {
        let mut lens = Lens::default();
        let at = Instant::now();
        let t = |ms| at + Duration::from_millis(ms);
        lens.hold(at, true, 15.);
        assert_eq!(lens.fov(at, 70.), 70.);
        assert!(lens.fov(t(110), 70.) < 70. && lens.fov(t(110), 70.) > lens.fov(t(220), 70.));
        assert!((lens.sensitivity(t(220)) - 1. / 15.).abs() < 1e-9);
        assert!(lens.scroll(t(250), 20));
        lens.hold(t(260), true, 15.);
        assert!(lens.fov(t(350), 70.) < 1.);
        lens.hold(t(360), false, 15.);
        assert!(!lens.scroll(t(375), 1));
        assert!(lens.sensitivity(t(450)) < 1.);
        assert_eq!(lens.fov(t(550), 70.), 70.);
        lens.hold(t(560), true, 15.);
        assert!((lens.sensitivity(t(800)) - 1. / 15.).abs() < 1e-9);
    }

    #[test]
    fn custom_presets_and_numeric_extremes() {
        assert_eq!(starting_zoom(16.04899, true), 15.);
        assert_eq!(starting_zoom(3., false), 3.);
        assert_eq!(starting_zoom(7.5, true), 7.5);
        let mut lens = Lens::default();
        let now = Instant::now();
        lens.hold(now, true, 7.5);
        let later = now + Duration::from_secs(1);
        assert!((lens.sensitivity(later) - 1. / 7.5).abs() < 1e-9);
        lens.scroll(later, i32::MAX);
        let fov = lens.fov(later + Duration::from_secs(1), 70.);
        assert!(fov > 0. && fov.is_finite());
    }
}
