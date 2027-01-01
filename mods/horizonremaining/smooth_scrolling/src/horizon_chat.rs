// SPDX-License-Identifier: GPL-3.0-only
//! Scratch state for an unfocused chat draw. The game thread owns both hooks.
use crate::chat::{ChatArrivals, ChatFrame};
use std::cell::RefCell;
use std::time::Instant;
use crate::chat::{ChatLayout, ChatMotion, ChatSettings};

thread_local! {
    pub static ARRIVALS: RefCell<ChatArrivals> = RefCell::default();
    pub static FOCUSED: RefCell<FocusedHistory> = RefCell::default();
}

#[derive(Default)]
pub struct ChatOpening {
    motion: ChatMotion,
    previous: Option<(usize, Instant)>,
}

impl ChatOpening {
    pub fn frame(&mut self, id: usize, now: Instant, layout: ChatLayout, settings: ChatSettings) -> ChatFrame {
        let elapsed = self.previous.replace((id, now))
            .filter(|(old, _)| *old == id)
            .map(|(_, time)| now.saturating_duration_since(time));
        let elapsed = elapsed.filter(|elapsed| elapsed.as_millis() < 500);
        if elapsed.is_none() { self.motion = ChatMotion::default(); }
        self.motion.frame(elapsed.map_or(1.0, |dt| dt.as_secs_f32() * 20.0), layout, settings)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct HistoryView {
    pub first: usize,
    pub shift: f32,
    pub top: f32,
    pub bottom: f32,
    pub right: f32,
}

impl HistoryView {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= 0.0 && x < self.right && y >= self.top && y < self.bottom
    }
}

#[derive(Default)]
pub struct FocusedHistory {
    previous: Option<(HistorySnapshot, Instant)>,
    motion: ChatMotion,
    pub visible: Option<HistoryView>,
    wheel_target: Option<(usize, usize, f64)>,
}

#[derive(Clone, Copy)]
pub struct HistorySnapshot {
    pub id: usize,
    pub received: u64,
    pub total: usize,
    pub target: usize,
    pub layout: ChatLayout,
    pub right: f32,
}

impl FocusedHistory {
    /// Keep the host's integer offset for flags and native consumers, while
    /// retaining the exact target for wheel deltas smaller than one row.
    pub fn wheel(&mut self, id: usize, logical: usize, delta: f64, max: usize, line_height: u32, touchpad: bool) -> usize {
        let target = self.wheel_target.filter(|(owner, old, _)| *owner == id && *old == logical)
            .map_or(logical as f64, |(_, _, target)| target);
        self.motion.set_fractional_target(target);
        self.motion.scroll(delta, max, line_height, touchpad, crate::settings::current().chat);
        let target = self.motion.fractional_target();
        let display_target = target.ceil().min(max as f64) as usize;
        self.wheel_target = Some((id, display_target, target));
        display_target
    }

    pub fn frame(&mut self, snapshot: HistorySnapshot, now: Instant, added_rows: impl FnOnce(usize) -> usize) -> Option<HistoryView> {
        let HistorySnapshot { target, layout, right, .. } = snapshot;
        let previous = self.previous.replace((snapshot, now))
            .filter(|(old, time)| old.id == snapshot.id
                && old.layout == layout && old.right == right
                && old.received <= snapshot.received && old.total <= snapshot.total
                && now.saturating_duration_since(*time).as_millis() <= 500);
        let max = snapshot.total.saturating_sub(layout.visible_lines);
        if let Some((old, _)) = previous {
            if snapshot.received > old.received {
                let count = usize::try_from(snapshot.received - old.received).unwrap_or(usize::MAX);
                // The host has already advanced its logical cursor. Move the
                // rendered cursor by the same wrapped rows before retargeting.
                let rows = added_rows(count);
                self.motion.new_message(rows, max, false);
                if let Some((id, logical, exact)) = self.wheel_target {
                    if id == snapshot.id && logical == old.target
                        && logical.saturating_add(rows).min(max) == target && exact > 0.0
                    {
                        self.wheel_target = Some((id, target, (exact + rows as f64).min(max as f64)));
                    }
                }
            }
        } else {
            self.motion = ChatMotion::default();
        }
        self.wheel_target = self.wheel_target.filter(|(id, logical, _)| *id == snapshot.id && *logical == target);
        self.motion.set_fractional_target(self.wheel_target.map_or(target as f64, |(_, _, exact)| exact));
        self.motion.clamp_history(max);
        let dt = previous.map(|(_, time)| now.saturating_duration_since(time));
        let settings = crate::settings::current().chat;
        let settings = if dt.is_some() { settings } else { ChatSettings { smoothness_percent: 0.0, ..settings } };
        let frame = self.motion.frame(dt.map_or(1.0, |d| d.as_secs_f32() * 20.0), layout, settings);
        let bottom = layout.bottom as f32 * layout.scale;
        let height = layout.visible_lines as f32 * layout.line_height as f32 * layout.scale;
        self.visible = (frame.first_line != target || frame.first_line_offset_px != 0.0)
            .then_some(HistoryView {
                first: frame.first_line,
                shift: frame.first_line_offset_px as f32 * layout.scale,
                top: bottom - height,
                bottom,
                right,
            });
        self.visible
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_history_motion_keeps_the_same_visual_and_pointer_window() {
        let now = Instant::now();
        let layout = ChatLayout { line_height: 9, bottom: 100, scale: 1.5, visible_lines: 4 };
        let mut history = FocusedHistory::default();
        let snapshot = HistorySnapshot { id: 5, target: 0, received: 100, total: 100, layout, right: 200.0 };
        assert!(history.frame(snapshot, now, |_| unreachable!()).is_none());
        let tick = std::time::Duration::from_millis(50);
        let v = history.frame(HistorySnapshot { target: 7, ..snapshot }, now + tick, |_| unreachable!()).unwrap();
        assert_eq!((v.first, v.shift), (3, 6.75));
        assert!(v.contains(25.0, 96.0));
        assert!(!v.contains(25.0, 150.0));
        let v = history.frame(snapshot, now + tick * 2, |_| unreachable!()).unwrap();
        assert_eq!((v.first, v.shift), (1, 10.125));
        assert!(history.frame(HistorySnapshot { id: 6, target: 7, ..snapshot }, now + tick * 3, |_| unreachable!()).is_none());
    }

    fn snapshot(target: usize) -> HistorySnapshot {
        HistorySnapshot { id: 1, received: 100, total: 100, target,
            layout: ChatLayout { line_height: 9, bottom: 500, scale: 1.0, visible_lines: 20 }, right: 328.0 }
    }

    #[test]
    fn incoming_wrapped_message_preserves_the_readers_position_at_history_limit() {
        let now = Instant::now();
        let mut history = FocusedHistory::default();
        history.frame(snapshot(7), now, |_| unreachable!());
        // Two new wrapped rows displace the same two old rows at the limit.
        assert!(history.frame(HistorySnapshot { target: 9, received: 101, ..snapshot(7) },
            now + std::time::Duration::from_millis(50), |count| { assert_eq!(count, 1); 2 }).is_none());
    }

    #[test]
    fn arrival_during_wheel_motion_keeps_the_existing_distance_to_target() {
        let now = Instant::now();
        let tick = std::time::Duration::from_millis(50);
        let mut history = FocusedHistory::default();
        history.frame(snapshot(0), now, |_| unreachable!());
        history.frame(snapshot(7), now + tick, |_| unreachable!());
        let v = history.frame(HistorySnapshot { target: 9, received: 101, ..snapshot(7) },
            now + tick * 2, |_| 2).unwrap();
        assert_eq!((v.first, v.shift), (7, 2.25)); // 3.5 + 2 -> 9, half a tick's retention.
    }

    #[test]
    fn reflow_clear_and_hidden_interval_discard_old_geometry() {
        let now = Instant::now();
        let tick = std::time::Duration::from_millis(50);
        for changed in [HistorySnapshot { total: 3, ..snapshot(0) },
            HistorySnapshot { right: 200.0, ..snapshot(0) },
            HistorySnapshot { received: 0, ..snapshot(0) }] {
            let mut history = FocusedHistory::default();
            history.frame(snapshot(60), now, |_| unreachable!());
            assert!(history.frame(changed, now + tick, |_| unreachable!()).is_none());
        }
        let mut history = FocusedHistory::default();
        history.frame(snapshot(60), now, |_| unreachable!());
        assert!(history.frame(snapshot(0), now + tick * 11, |_| unreachable!()).is_none());
    }

    #[test]
    fn history_motion_is_independent_of_frame_rate() {
        let now = Instant::now();
        let run = |frames: u32| {
            let mut history = FocusedHistory::default();
            history.frame(snapshot(0), now, |_| unreachable!());
            let mut view = None;
            for i in 1..=frames {
                view = history.frame(snapshot(14), now + std::time::Duration::from_secs_f64(0.2 * f64::from(i) / f64::from(frames)), |_| unreachable!());
            }
            let v = view.unwrap();
            v.first as f32 + v.shift / 9.0
        };
        assert!((run(12) - run(48)).abs() < 0.00001);
    }

    #[test]
    fn focused_wheel_retains_the_fraction_beneath_the_hosts_integer_cursor() {
        let now = Instant::now();
        let mut history = FocusedHistory::default();
        history.frame(snapshot(0), now, |_| unreachable!());
        let logical = history.wheel(1, 0, 0.5, 80, 9, true);
        assert_eq!(logical, 1);
        let view = history.frame(snapshot(logical), now + std::time::Duration::from_millis(16), |_| unreachable!()).unwrap();
        assert_eq!((view.first, view.shift), (0, 4.5));
        let logical = history.wheel(1, logical, 0.5, 80, 9, true);
        assert!(history.frame(snapshot(logical), now + std::time::Duration::from_millis(32), |_| unreachable!()).is_none());
    }
}
