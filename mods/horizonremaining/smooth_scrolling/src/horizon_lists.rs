// SPDX-License-Identifier: GPL-3.0-only
//! Native list ownership and external-change detection around the shared engine.
use crate::entry_list::{EntryListMotion, WheelResult};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct NativeList {
    motion: EntryListMotion,
    owner: Option<usize>,
    emitted: f64,
    last_frame: Option<Instant>,
}

impl NativeList {
    pub fn working_offset(&mut self, owner: usize, current: f64, max: f64) -> f64 {
        self.observe(owner, current);
        self.motion.target().clamp(0.0, max)
    }

    fn observe(&mut self, owner: usize, current: f64) {
        if self.owner != Some(owner) || current != self.emitted {
            // Native dragging, keyboard selection, filtering and rebuilding
            // are authoritative and cancel the pending wheel animation.
            self.motion.sync(current);
            self.owner = Some(owner);
            self.emitted = current;
            self.last_frame = None;
        }
    }

    pub fn frame(&mut self, owner: usize, current: f64, max: f64, now: Instant) -> f64 {
        self.observe(owner, current);
        let elapsed = self.last_frame.replace(now).map(|t| now.saturating_duration_since(t));
        if elapsed.is_some_and(|d| d > Duration::from_millis(500)) {
            self.motion.sync(current);
        }
        let dt = elapsed.unwrap_or_default().as_secs_f32() * 20.0;
        let settings = crate::settings::current().entry_list;
        if settings.smoothness_percent == 0.0 { self.motion.sync(current); }
        self.emitted = self.motion.frame(dt, max, settings).unwrap_or(current);
        self.emitted
    }

    pub fn accept_native_target(&mut self, owner: usize, current: f64, target: f64, touchpad: bool) -> f64 {
        self.observe(owner, current);
        let mut settings = crate::settings::current().entry_list;
        settings.pixels_per_notch = 0.0;
        let accepted = self.motion.wheel(current, current.max(target), 0.0, touchpad, settings,
            |_| WheelResult { offset: target, handled: true });
        self.emitted = accepted.offset;
        crate::touchpad::set_wheel_accepted(true);
        self.emitted
    }

    pub fn wheel(&mut self, owner: usize, current: f64, max: f64, delta: f64,
        run_widget: impl FnOnce(f64) -> WheelResult) -> WheelResult {
        self.wheel_for_device(owner, current, max, delta, crate::touchpad::event_is_touchpad(), run_widget)
    }

    pub fn wheel_for_device(&mut self, owner: usize, current: f64, max: f64, delta: f64,
        touchpad: bool, run_widget: impl FnOnce(f64) -> WheelResult) -> WheelResult {
        self.observe(owner, current);
        let settings = crate::settings::current().entry_list;
        if settings.smoothness_percent == 0.0 { self.motion.sync(current); }
        let result = self.motion.wheel(current, max, delta, touchpad, settings, run_widget);
        if result.handled && max > 0.0 { crate::touchpad::set_wheel_accepted(true); }
        self.emitted = result.offset;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheel_calls_host_once_at_accumulated_target_and_shares_draw_hit_test_offset() {
        let now = Instant::now();
        let mut list = NativeList::default();
        list.frame(1, 0.0, 200.0, now);
        for target in [0.0, 30.0] {
            let mut calls = 0;
            let r = list.wheel(1, 0.0, 200.0, -1.0, |at| {
                calls += 1;
                assert_eq!(at, target);
                WheelResult { offset: at + 18.0, handled: true }
            });
            assert_eq!(calls, 1);
            assert_eq!(r.offset, 0.0);
        }
        assert_eq!(list.frame(1, 0.0, 200.0, now + Duration::from_millis(50)), 30.0);
        assert_eq!(list.frame(1, 30.0, 200.0, now + Duration::from_millis(100)), 45.0);
    }

    #[test]
    fn drag_new_instance_and_hidden_view_cancel_pending_motion() {
        let now = Instant::now();
        for (owner, value, delay) in [(1, 80.0, 50), (2, 0.0, 50), (1, 0.0, 501)] {
            let mut list = NativeList::default();
            list.frame(1, 0.0, 200.0, now);
            list.wheel(1, 0.0, 200.0, -1.0, |at| WheelResult { offset: at + 18.0, handled: true });
            assert_eq!(list.frame(owner, value, 200.0, now + Duration::from_millis(delay)), value);
        }
    }

    #[test]
    fn separate_lists_do_not_share_targets_and_shrinking_content_clamps() {
        let now = Instant::now();
        let mut left = NativeList::default();
        let mut right = NativeList::default();
        left.frame(1, 0.0, 200.0, now);
        right.frame(2, 0.0, 200.0, now);
        left.wheel(1, 0.0, 200.0, -3.0, |at| WheelResult { offset: at + 54.0, handled: true });
        assert_eq!(left.frame(1, 0.0, 10.0, now + Duration::from_millis(50)), 10.0);
        assert_eq!(right.frame(2, 0.0, 200.0, now + Duration::from_millis(50)), 0.0);
    }

    #[test]
    fn classic_options_accumulate_reverse_and_snap_on_touchpad() {
        let now = Instant::now();
        let mut list = NativeList::default();
        assert_eq!(list.frame(1, 0.0, f64::from(f32::MAX), now), 0.0);
        assert_eq!(list.working_offset(1, 0.0, f64::from(f32::MAX)), 0.0);
        assert_eq!(list.accept_native_target(1, 0.0, 30.0, false), 0.0);
        assert_eq!(list.working_offset(1, 0.0, f64::from(f32::MAX)), 30.0);
        assert_eq!(list.accept_native_target(1, 0.0, 60.0, false), 0.0);
        assert_eq!(list.working_offset(1, 0.0, f64::from(f32::MAX)), 60.0);
        assert_eq!(list.accept_native_target(1, 0.0, 30.0, false), 0.0);
        assert_eq!(list.working_offset(1, 0.0, f64::from(f32::MAX)), 30.0);
        assert_eq!(list.frame(1, 0.0, f64::from(f32::MAX), now + Duration::from_millis(50)), 15.0);
        assert_eq!(list.accept_native_target(1, 15.0, 42.5, true), 15.0);
        assert_eq!(list.frame(1, 15.0, f64::from(f32::MAX), now + Duration::from_millis(100)), 43.0);
    }
}
