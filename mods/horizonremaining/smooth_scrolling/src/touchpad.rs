// SPDX-License-Identifier: GPL-3.0-only
//! Classify vertical wheel input and advance touchpad momentum.

use crate::frame_retention;
use std::cell::Cell;

thread_local! {
    static EVENT_TOUCHPAD: Cell<bool> = const { Cell::new(false) };
    static WHEEL_ACCEPTED: Cell<bool> = const { Cell::new(false) };
}

pub fn event_is_touchpad() -> bool { EVENT_TOUCHPAD.get() }

pub fn set_event_touchpad(value: bool) { EVENT_TOUCHPAD.set(value); }

pub fn wheel_accepted() -> bool { WHEEL_ACCEPTED.get() }

pub fn set_wheel_accepted(value: bool) { WHEEL_ACCEPTED.set(value); }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchpadSettings {
    pub deceleration_percent: f32,
    pub stop_threshold: f32,
    pub start_threshold: f32,
    pub wheel_threshold: f32,
    pub time_threshold_seconds: f32,
    pub expect_merged: bool,
}

impl Default for TouchpadSettings {
    fn default() -> Self {
        Self {
            deceleration_percent: if cfg!(target_os = "windows") {
                0.0
            } else {
                90.0
            },
            stop_threshold: 0.005,
            start_threshold: 0.05,
            wheel_threshold: 0.25,
            time_threshold_seconds: 0.02,
            expect_merged: cfg!(target_os = "windows"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TouchpadMotion {
    last_wheel: Option<(u64, f32)>,
    touchpad: bool,
    inertia: f64,
}

impl TouchpadMotion {
    /// Classify a real wheel event before forwarding it to the host.
    /// Generated momentum events must bypass this method.
    pub fn wheel(&mut self, vertical_delta: f32, time_ns: u64, settings: TouchpadSettings) -> bool {
        let magnitude = vertical_delta.abs();
        let quick_followup = self.last_wheel.is_some_and(|(last_ns, last_delta)| {
            let elapsed_ns = time_ns.saturating_sub(last_ns) as f32;
            let threshold_ns = settings.time_threshold_seconds * 1e9;
            elapsed_ns < threshold_ns
                && (self.touchpad || (!settings.expect_merged && last_delta.abs() != magnitude))
        });
        self.touchpad = magnitude < settings.wheel_threshold || quick_followup;
        self.inertia = if self.touchpad && magnitude > settings.start_threshold {
            f64::from(vertical_delta)
        } else {
            0.0
        };
        self.last_wheel = Some((time_ns, vertical_delta));
        self.touchpad
    }

    /// Advance inertia after the host polls real events. A true result means
    /// the host should queue a wheel callback, including when its delta is zero.
    pub fn after_poll(
        &mut self,
        time_ns: u64,
        delta_ticks: f32,
        settings: TouchpadSettings,
    ) -> bool {
        let (last_ns, _) = self.last_wheel.unwrap_or_default();
        if time_ns == last_ns || self.inertia.abs() < f64::from(settings.stop_threshold) {
            return false;
        }

        self.inertia *= frame_retention(settings.deceleration_percent, delta_ticks);
        true
    }

    /// Read the current inertia and frame duration at callback execution time.
    pub fn queued_wheel_delta(&self, delta_ticks: f32) -> f64 {
        self.inertia * f64::from(delta_ticks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_inherits_touchpad_but_does_not_infer_it_from_merged_steps() {
        let settings = TouchpadSettings {
            expect_merged: true,
            ..Default::default()
        };
        let mut motion = TouchpadMotion::default();
        assert!(!motion.wheel(1.0, 100_000_000, settings));
        assert!(!motion.wheel(2.0, 101_000_000, settings));
        assert!(motion.wheel(0.2, 102_000_000, settings));
        assert!(motion.wheel(0.5, 103_000_000, settings));
        assert!(!motion.wheel(1.0, 200_000_000, settings));
        assert!(!motion.after_poll(201_000_000, 1.0, settings));
    }

    #[test]
    fn strict_start_threshold_and_real_events_replace_old_momentum() {
        let settings = TouchpadSettings {
            deceleration_percent: 90.0,
            ..Default::default()
        };
        let mut motion = TouchpadMotion::default();
        assert!(motion.wheel(0.05, 100_000_000, settings));
        assert!(!motion.after_poll(101_000_000, 1.0, settings));
        assert!(motion.wheel(-0.2, 102_000_000, settings));
        assert!(motion.after_poll(103_000_000, 1.0, settings));
        let amount = motion.queued_wheel_delta(1.0);
        assert!((amount - (-0.2f32 as f64 * 0.9f32 as f64)).abs() < 1e-9);
        assert!(motion.wheel(0.1, 104_000_000, settings));
        assert!(motion.after_poll(105_000_000, 1.0, settings));
        assert!(motion.queued_wheel_delta(1.0) > 0.0);
    }

    #[test]
    fn short_frames_emit_the_decayed_velocity_times_dispatch_duration() {
        let settings = TouchpadSettings {
            deceleration_percent: 90.0,
            ..Default::default()
        };
        let mut motion = TouchpadMotion::default();
        motion.wheel(0.2, 100_000_000, settings);
        assert!(!motion.after_poll(100_000_000, 0.25, settings));
        assert!(motion.after_poll(101_000_000, 0.25, settings));
        assert!((motion.queued_wheel_delta(0.25) - 0.048700187727238).abs() < 1e-9);
        assert!((motion.queued_wheel_delta(0.5) - 0.097400375454476).abs() < 1e-9);
    }

    #[test]
    fn threshold_is_checked_before_decay_and_includes_equality() {
        let settings = TouchpadSettings {
            start_threshold: 0.0,
            stop_threshold: 0.125,
            deceleration_percent: 50.0,
            ..Default::default()
        };
        let mut motion = TouchpadMotion::default();
        motion.wheel(-0.125, 100_000_000, settings);
        assert!(motion.after_poll(101_000_000, 1.0, settings));
        assert_eq!(motion.queued_wheel_delta(1.0), -0.0625);
        assert!(!motion.after_poll(102_000_000, 1.0, settings));
    }

    #[test]
    fn zero_retention_queues_the_original_zero_delta_event_once() {
        let settings = TouchpadSettings {
            deceleration_percent: 0.0,
            ..Default::default()
        };
        let mut motion = TouchpadMotion::default();
        assert!(motion.wheel(0.2, 100_000_000, settings));
        assert!(motion.after_poll(101_000_000, 1.0, settings));
        assert_eq!(motion.queued_wheel_delta(1.0), 0.0);
        assert!(!motion.after_poll(102_000_000, 1.0, settings));
    }
}
