//! `ui/ControllerBindingSession.java`: choosing the controller and binding its buttons and sticks
//! by moving them.

use std::time::{Duration, Instant};

use crate::config::{ControllerConfig, DroneConfig};
use crate::flight;
use crate::input::{self, Device};

const CAPTURE_GRACE: Duration = Duration::from_millis(200);
const AXIS_CALIBRATION: Duration = Duration::from_millis(2500);
const AXIS_CALIBRATION_RANGE_MIN: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Arm,
    Disarm,
    Reset,
    Throttle,
    Yaw,
    Pitch,
    Roll,
}

impl Target {
    fn is_axis(self) -> bool {
        !matches!(self, Self::Arm | Self::Disarm | Self::Reset)
    }
    fn button(self, c: &mut ControllerConfig) -> Option<&mut i32> {
        match self {
            Self::Arm => Some(&mut c.arm_button),
            Self::Disarm => Some(&mut c.disarm_button),
            Self::Reset => Some(&mut c.reset_button),
            _ => None,
        }
    }
    /// Axis, least, most, inverted.
    fn axis(self, c: &ControllerConfig) -> (i32, f32, f32, bool) {
        match self {
            Self::Throttle => (c.axis_throttle, c.axis_throttle_min, c.axis_throttle_max, c.invert_throttle),
            Self::Yaw => (c.axis_yaw, c.axis_yaw_min, c.axis_yaw_max, c.invert_yaw),
            Self::Pitch => (c.axis_pitch, c.axis_pitch_min, c.axis_pitch_max, c.invert_pitch),
            Self::Roll => (c.axis_roll, c.axis_roll_min, c.axis_roll_max, c.invert_roll),
            _ => (-1, -1.0, 1.0, false),
        }
    }
    fn set_axis(self, c: &mut ControllerConfig, axis: i32, min: f32, max: f32) {
        let (a, lo, hi) = match self {
            Self::Throttle => (&mut c.axis_throttle, &mut c.axis_throttle_min, &mut c.axis_throttle_max),
            Self::Yaw => (&mut c.axis_yaw, &mut c.axis_yaw_min, &mut c.axis_yaw_max),
            Self::Pitch => (&mut c.axis_pitch, &mut c.axis_pitch_min, &mut c.axis_pitch_max),
            Self::Roll => (&mut c.axis_roll, &mut c.axis_roll_min, &mut c.axis_roll_max),
            _ => return,
        };
        (*a, *lo, *hi) = (axis, min, max);
    }
}

/// The stick's travel so far. One stray sample at either end is ignored.
struct Calibration {
    axis: i32,
    start: Instant,
    top: [f32; 2],
    bottom: [f32; 2],
    samples: u32,
}

impl Calibration {
    fn new(axis: i32, start: Instant, value: f32) -> Self {
        let mut c = Self { axis, start, top: [f32::MIN; 2], bottom: [f32::MAX; 2], samples: 0 };
        c.include(value);
        c
    }
    fn include(&mut self, value: f32) {
        self.samples += 1;
        if value > self.top[0] {
            self.top = [value, self.top[0]];
        } else if value > self.top[1] {
            self.top[1] = value;
        }
        if value < self.bottom[0] {
            self.bottom = [value, self.bottom[0]];
        } else if value < self.bottom[1] {
            self.bottom[1] = value;
        }
    }
    fn max(&self) -> f32 {
        self.top[usize::from(self.samples > 1)]
    }
    fn min(&self) -> f32 {
        self.bottom[usize::from(self.samples > 1)]
    }
}

struct Capture {
    target: Target,
    start: Instant,
    /// Where the axes stood when it began.
    baseline: Option<Vec<f32>>,
    calibration: Option<Calibration>,
}

#[derive(Default)]
pub struct Session {
    capture: Option<Capture>,
    config_changed: bool,
    devices: Vec<Device>,
}

impl Session {
    pub fn capturing(&self) -> bool {
        self.capture.is_some()
    }
    pub fn cancel(&mut self) {
        self.capture = None;
    }
    pub fn take_config_changed(&mut self) -> bool {
        std::mem::take(&mut self.config_changed)
    }

    /// Each tick of the screen.
    pub fn tick(&mut self, config: &mut DroneConfig) {
        self.devices = flight::devices();
        let now = Instant::now();
        let Some(capture) = self.capture.as_mut().filter(|c| now - c.start >= CAPTURE_GRACE) else { return };
        let device = input::resolve(&config.controller, &self.devices);
        let baseline = capture.baseline.as_deref();
        if !capture.target.is_axis() {
            let Some(button) = device.and_then(|d| input::detect_pressed_button(d, baseline)) else { return };
            if let Some(bound) = capture.target.button(&mut config.controller) {
                *bound = button;
                self.config_changed = true;
            }
            self.capture = None;
            return;
        }
        let Some(device) = device else {
            self.capture = None;
            return;
        };
        let Some(calibration) = capture.calibration.as_mut() else {
            if let Some(axis) = input::detect_moved_axis(device, baseline) {
                capture.calibration = Some(Calibration::new(axis, now, device.axis(axis).unwrap_or(0.0)));
            }
            return;
        };
        calibration.include(device.axis(calibration.axis).unwrap_or(0.0));
        let (min, max) = (calibration.min(), calibration.max());
        if now - calibration.start < AXIS_CALIBRATION || max - min < AXIS_CALIBRATION_RANGE_MIN {
            return;
        }
        capture.target.set_axis(&mut config.controller, calibration.axis, min, max);
        self.config_changed = true;
        self.capture = None;
    }

    pub fn start(&mut self, target: Target, config: &mut DroneConfig) {
        if !self.ensure_selected(config) {
            return;
        }
        let baseline = input::resolve(&config.controller, &self.devices).map(|d| d.axes.clone());
        self.capture = Some(Capture { target, start: Instant::now(), baseline, calibration: None });
    }

    fn selected(config: &DroneConfig, controllers: &[Device]) -> Option<usize> {
        let found = input::resolve(&config.controller, controllers)?;
        controllers.iter().position(|d| d.guid == found.guid && d.display_name() == found.display_name())
    }

    fn select(&mut self, config: &mut DroneConfig, device: Option<&Device>) {
        match device {
            Some(d) => {
                config.set_controller(&d.guid, &d.display_name());
                self.config_changed = true;
            }
            None => {
                let c = &config.controller;
                self.config_changed |= !c.controller_guid.trim().is_empty() || !c.controller_name.trim().is_empty();
                config.clear_controller_selection();
            }
        }
    }

    /// The next controller; None after the last.
    pub fn cycle(&mut self, config: &mut DroneConfig) {
        self.cancel();
        self.devices = flight::devices();
        let controllers = input::selectable(&self.devices);
        let next = Self::selected(config, &controllers).map_or(0, |i| i + 1);
        self.select(config, controllers.get(next));
    }

    fn ensure_selected(&mut self, config: &mut DroneConfig) -> bool {
        self.devices = flight::devices();
        let controllers = input::selectable(&self.devices);
        if Self::selected(config, &controllers).is_some() {
            return true;
        }
        self.select(config, controllers.first());
        if controllers.is_empty() {
            self.cancel();
        }
        !controllers.is_empty()
    }

    pub fn controller_label(&self, config: &DroneConfig) -> String {
        let controllers = input::selectable(&self.devices);
        match Self::selected(config, &controllers) {
            Some(i) => format!("{} ({}/{})", controllers[i].display_name(), i + 1, controllers.len()),
            None => "None".to_owned(),
        }
    }

    pub fn binding_label(&self, target: Target, config: &DroneConfig) -> String {
        let device = input::resolve(&config.controller, &self.devices);
        let deadzone = config.controller.deadzone;
        let (axis, min, max, invert) = target.axis(&config.controller);
        let reading = |axis: i32, min, max| {
            let value = device.and_then(|d| d.axis(axis)).map_or(0.0, |v| input::map_axis(v, min, max, deadzone, invert));
            format!("{:+.2}", if value.abs() < 0.005 { 0.0 } else { value })
        };
        if let Some(capture) = self.capture.as_ref().filter(|c| c.target == target) {
            return match &capture.calibration {
                Some(c) => format!("Calibrating {}", reading(c.axis, c.min(), c.max())),
                None => format!("Waiting... ({:.1}s)", capture.start.elapsed().as_secs_f32()),
            };
        }
        if target.is_axis() {
            return if axis < 0 { "Unbound".to_owned() } else { reading(axis, min, max) };
        }
        input::button_name(target.button(&mut config.controller.clone()).map_or(-1, |b| *b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stray_sample_is_ignored() {
        let mut c = Calibration::new(0, Instant::now(), 0.0);
        for v in [-0.9, -0.8, 0.7, 0.95, 1.0, -1.0] {
            c.include(v);
        }
        assert_eq!((c.min(), c.max()), (-0.9, 0.95));
    }
}
