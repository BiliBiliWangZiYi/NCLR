//! `input/DroneInputMapper.java` and `input/InputBindings.java`: which controller, its buttons
//! (real ones, hats and axes used as buttons) and its calibrated axes.

use std::collections::HashSet;

use crate::config::{ControllerConfig, DroneConfig};

const HAT_BUTTON_BASE: i32 = 128;
const HAT_DIRECTIONS: i32 = 4;
const AXIS_BUTTON_BASE: i32 = 160;
const BUTTON_AXIS_THRESHOLD: f32 = 0.6;
const BUTTON_CAPTURE_DELTA: f32 = 0.45;
const AXIS_CAPTURE_DELTA: f32 = 0.35;

/// One controller as the game sees it this frame. A mapped gamepad uses SDL's layout with GLFW's
/// signs (stick up is -1, a trigger rests at -1), as the Fabric mod's config expects.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub guid: String,
    pub name: String,
    pub alternate_name: String,
    pub axes: Vec<f32>,
    pub buttons: Vec<bool>,
    /// GLFW hat masks: up 1, right 2, down 4, left 8.
    pub hats: Vec<u8>,
}

fn blank(s: &str) -> bool {
    s.trim().is_empty()
}

impl Device {
    pub fn display_name(&self) -> String {
        if !blank(&self.name) {
            self.name.clone()
        } else if !blank(&self.alternate_name) {
            self.alternate_name.clone()
        } else {
            "Joystick 1".to_owned()
        }
    }
    fn is_named(&self, name: &str) -> bool {
        !blank(name) && (name == self.name || name == self.display_name() || name == self.alternate_name)
    }
    pub fn axis(&self, axis: i32) -> Option<f32> {
        usize::try_from(axis).ok().and_then(|a| self.axes.get(a).copied())
    }
    pub fn pressed(&self, button: i32) -> bool {
        if button < 0 {
            false
        } else if button < HAT_BUTTON_BASE {
            self.buttons.get(button as usize).copied().unwrap_or(false)
        } else if button < AXIS_BUTTON_BASE {
            let hat = button - HAT_BUTTON_BASE;
            self.hats.get((hat / HAT_DIRECTIONS) as usize).is_some_and(|m| m & (1 << (hat % HAT_DIRECTIONS)) != 0)
        } else {
            let index = button - AXIS_BUTTON_BASE;
            self.axis(index / 2).is_some_and(|v| {
                if index % 2 == 1 { v >= BUTTON_AXIS_THRESHOLD } else { v <= -BUTTON_AXIS_THRESHOLD }
            })
        }
    }
    fn all_pressed(&self) -> HashSet<i32> {
        (0..self.buttons.len() as i32)
            .chain((0..self.hats.len() as i32 * HAT_DIRECTIONS).map(|b| b + HAT_BUTTON_BASE))
            .chain((0..self.axes.len() as i32 * 2).map(|b| b + AXIS_BUTTON_BASE))
            .filter(|b| self.pressed(*b))
            .collect()
    }
}

/// `resolveConfiguredController`: GUID and name, then GUID, then each kind of name.
pub fn resolve<'a>(c: &ControllerConfig, devices: &'a [Device]) -> Option<&'a Device> {
    let (guid, name) = (&c.controller_guid, &c.controller_name);
    let by_guid = |d: &&Device| !blank(guid) && *guid == d.guid;
    devices
        .iter()
        .find(|d| by_guid(d) && d.is_named(name))
        .or_else(|| devices.iter().find(by_guid))
        .or_else(|| devices.iter().find(|d| !blank(name) && *name == d.name))
        .or_else(|| devices.iter().find(|d| !blank(name) && *name == d.display_name()))
        .or_else(|| devices.iter().find(|d| !blank(name) && *name == d.alternate_name))
}

/// `getSelectableControllers`: sorted by name, one of each.
pub fn selectable(devices: &[Device]) -> Vec<Device> {
    let mut sorted = devices.to_vec();
    sorted.sort_by_key(|d| d.display_name().to_lowercase());
    let mut seen = HashSet::new();
    sorted.retain(|d| seen.insert((d.guid.clone(), d.display_name())));
    sorted
}

/// Buttons pressed since the last poll, and the four axes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Poll {
    pub controller: Option<String>,
    pub arm: bool,
    pub disarm: bool,
    pub reset: bool,
    pub throttle: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

pub fn poll(config: &DroneConfig, devices: &[Device], previous: &mut HashSet<i32>) -> Poll {
    let c = &config.controller;
    let Some(d) = resolve(c, devices) else {
        previous.clear();
        return Poll::default();
    };
    let edge = |b: i32| d.pressed(b) && !previous.contains(&b);
    let axis = |axis, min, max, invert| d.axis(axis).map_or(0.0, |v| map_axis(v, min, max, c.deadzone, invert));
    let out = Poll {
        controller: Some(d.display_name()),
        arm: edge(c.arm_button),
        disarm: edge(c.disarm_button),
        reset: edge(c.reset_button),
        throttle: axis(c.axis_throttle, c.axis_throttle_min, c.axis_throttle_max, c.invert_throttle),
        yaw: axis(c.axis_yaw, c.axis_yaw_min, c.axis_yaw_max, c.invert_yaw),
        pitch: axis(c.axis_pitch, c.axis_pitch_min, c.axis_pitch_max, c.invert_pitch),
        roll: axis(c.axis_roll, c.axis_roll_min, c.axis_roll_max, c.invert_roll),
    };
    *previous = d.all_pressed();
    out
}

/// `applyAxisMapping`.
pub fn map_axis(raw: f32, min: f32, max: f32, deadzone: f32, invert: bool) -> f32 {
    let value = if max <= min { raw } else { (raw.min(max).max(min) - min) / (max - min) * 2.0 - 1.0 };
    let magnitude = value.abs();
    if magnitude <= deadzone {
        return 0.0;
    }
    let value = ((magnitude - deadzone) / (1.0 - deadzone)).copysign(value);
    if invert { -value } else { value }
}

/// `detectPressedButton`: a button, a hat, or an axis moved away from `baseline`.
pub fn detect_pressed_button(d: &Device, baseline: Option<&[f32]>) -> Option<i32> {
    (0..d.buttons.len() as i32)
        .chain((0..d.hats.len() as i32 * HAT_DIRECTIONS).map(|b| b + HAT_BUTTON_BASE))
        .find(|b| d.pressed(*b))
        .or_else(|| {
            let baseline = baseline?;
            d.axes.iter().enumerate().find_map(|(axis, value)| {
                let delta = value - baseline.get(axis).copied().unwrap_or(0.0);
                (delta.abs() >= BUTTON_CAPTURE_DELTA)
                    .then(|| AXIS_BUTTON_BASE + axis as i32 * 2 + i32::from(delta > 0.0))
            })
        })
}

/// `detectMovedAxis`: the axis furthest from `baseline`.
pub fn detect_moved_axis(d: &Device, baseline: Option<&[f32]>) -> Option<i32> {
    let mut strongest = AXIS_CAPTURE_DELTA;
    let mut found = None;
    for (axis, value) in d.axes.iter().enumerate() {
        let delta = (value - baseline.and_then(|b| b.get(axis).copied()).unwrap_or(0.0)).abs();
        if delta > strongest {
            (strongest, found) = (delta, Some(axis as i32));
        }
    }
    found
}

pub fn axis_name(axis: i32) -> String {
    match axis {
        0 => "Left Stick X".into(),
        1 => "Left Stick Y".into(),
        2 => "Right Stick X".into(),
        3 => "Right Stick Y".into(),
        4 => "Left Trigger".into(),
        5 => "Right Trigger".into(),
        _ => format!("Axis {axis}"),
    }
}

pub fn button_name(button: i32) -> String {
    const NAMES: [&str; 15] = [
        "A", "B", "X", "Y", "LB", "RB", "Back", "Start", "Guide", "L3", "R3", "D-Pad Up", "D-Pad Right", "D-Pad Down",
        "D-Pad Left",
    ];
    if button < 0 {
        "Unbound".into()
    } else if button >= AXIS_BUTTON_BASE {
        let index = button - AXIS_BUTTON_BASE;
        format!("{} {}", axis_name(index / 2), if index % 2 == 1 { "+" } else { "-" })
    } else if button >= HAT_BUTTON_BASE {
        let hat = button - HAT_BUTTON_BASE;
        format!("Hat {} {}", hat / HAT_DIRECTIONS + 1, ["Up", "Right", "Down", "Left"][(hat % HAT_DIRECTIONS) as usize])
    } else {
        NAMES.get(button as usize).map_or_else(|| format!("Button {button}"), |n| (*n).to_owned())
    }
}
