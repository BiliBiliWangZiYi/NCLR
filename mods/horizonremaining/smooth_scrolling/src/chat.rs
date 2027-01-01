// SPDX-License-Identifier: GPL-3.0-only
//! Chat viewport state in line units, with sub-line rendering offsets.

use crate::frame_retention;

const SNAP_PX: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChatSettings {
    pub smoothness_percent: f32,
    pub opening_smoothness_percent: f32,
    /// Zero preserves the input's normal line amount.
    pub pixels_per_notch: f32,
}

impl Default for ChatSettings {
    fn default() -> Self {
        Self {
            smoothness_percent: 50.0,
            opening_smoothness_percent: 50.0,
            pixels_per_notch: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChatLayout {
    pub line_height: u32,
    pub bottom: i32,
    pub scale: f32,
    /// Number of visible, unexpired lines, or all visible lines in focused chat.
    pub visible_lines: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChatFrame {
    pub first_line: usize,
    pub first_line_offset_px: f64,
    pub bottom_offset_px: f32,
    pub mask_height_px: i32,
    pub lines_to_draw: usize,
    mask_lines: f64,
    mask_at_target: bool,
}

impl ChatFrame {
    pub fn needs_mask(self) -> bool {
        !self.mask_at_target || self.bottom_offset_px.abs() > 0.05
    }

    pub fn rows_with_offset(self, offset_px: f64, line_height: u32) -> usize {
        (self.mask_lines + offset_px / f64::from(line_height)).ceil() as usize
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ChatMotion {
    position: f64,
    target: f64,
    mask_lines: f64,
    bottom_lines: Option<f64>,
}

/// ChatScreen applies the Shift multiplier to the full vertical wheel amount.
pub fn history_wheel_lines(amount: f32, shift: bool) -> f64 {
    f64::from(amount) * if shift { 1.0 } else { 7.0 }
}

impl ChatMotion {
    /// The input is in host chat-line units, including any host modifiers.
    pub fn scroll(
        &mut self,
        line_delta: f64,
        max_history_lines: usize,
        line_height: u32,
        is_touchpad: bool,
        settings: ChatSettings,
    ) {
        let lines_per_notch = if settings.pixels_per_notch == 0.0 {
            7.0
        } else {
            settings.pixels_per_notch / line_height as f32
        };
        self.target = (self.target + line_delta / 7.0 * f64::from(lines_per_notch))
            .clamp(0.0, max_history_lines as f64);
        if is_touchpad {
            self.position = self.target;
        }
    }

    /// Apply the new line count before the next draw. Refreshes replay old
    /// messages and must not advance the animation.
    pub fn new_message(
        &mut self,
        wrapped_lines: usize,
        max_history_lines: usize,
        refreshing: bool,
    ) {
        if refreshing {
            return;
        }
        let wrapped_lines = wrapped_lines as f64;
        if self.target > 0.0 {
            self.target = (self.target + wrapped_lines).min(max_history_lines as f64);
        }
        self.position += wrapped_lines;
    }

    /// Use the host's offset after resetting chat scroll.
    pub fn reset_target(&mut self, offset: usize) {
        self.target = offset as f64;
    }

    pub fn fractional_target(&self) -> f64 { self.target }

    pub fn set_fractional_target(&mut self, position: f64) { self.target = position; }

    /// A native viewport must not retain rows removed by a clear or resize.
    pub fn clamp_history(&mut self, max_history_lines: usize) {
        self.position = self.position.clamp(0.0, max_history_lines as f64);
        self.target = self.target.clamp(0.0, max_history_lines as f64);
    }

    pub fn frame(
        &mut self,
        delta_ticks: f32,
        layout: ChatLayout,
        settings: ChatSettings,
    ) -> ChatFrame {
        let line_height = f64::from(layout.line_height);
        let opening = frame_retention(settings.opening_smoothness_percent, delta_ticks);
        self.position = lerp_and_snap(
            self.position,
            self.target,
            frame_retention(settings.smoothness_percent, delta_ticks),
            line_height,
        );
        self.mask_lines = lerp_and_snap(
            self.mask_lines,
            layout.visible_lines as f64,
            opening,
            line_height,
        );
        let bottom = f64::from(layout.bottom) / line_height;
        let smooth_bottom = (self.bottom_lines.unwrap_or(bottom) - bottom) * opening + bottom;
        self.bottom_lines = Some(smooth_bottom);
        let first_line = self.position.floor();
        let fractional_lines = self.position - first_line;
        ChatFrame {
            first_line: first_line as usize,
            first_line_offset_px: fractional_lines * line_height,
            bottom_offset_px: smooth_bottom as f32 * layout.line_height as f32 * layout.scale
                - layout.bottom as f32 * layout.scale,
            mask_height_px: -(-self.mask_lines * line_height + 0.5).floor() as i32,
            mask_lines: self.mask_lines,
            mask_at_target: self.mask_lines == layout.visible_lines as f64,
            lines_to_draw: (self.mask_lines + fractional_lines).ceil() as usize,
        }
    }
}

fn lerp_and_snap(position: f64, target: f64, retention: f64, line_height: f64) -> f64 {
    let position = (position - target) * retention + target;
    if (position - target).abs() * line_height < SNAP_PX {
        target
    } else {
        position
    }
}

/// Per-view history cursor. The host can rewrap or replace old rows without
/// receiving a message, including while its history is at the 100-row limit.
#[derive(Default)]
pub struct ChatArrivals {
    last: Option<(usize, u64, std::time::Instant)>,
    motion: ChatMotion,
}

impl ChatArrivals {
    pub fn frame(
        &mut self,
        view: usize,
        received: u64,
        now: std::time::Instant,
        layout: ChatLayout,
        added_rows: impl FnOnce(usize) -> usize,
    ) -> Option<ChatFrame> {
        let previous = self.last.replace((view, received, now));
        let Some((previous_view, previous_count, last_draw)) = previous else {
            return None;
        };
        let elapsed = now.duration_since(last_draw);
        if view != previous_view || received < previous_count || elapsed.as_millis() > 500 {
            self.motion = ChatMotion::default();
            return None;
        }
        if received > previous_count {
            let count = usize::try_from(received - previous_count).unwrap_or(usize::MAX);
            self.motion.new_message(added_rows(count), 0, false);
        }
        if self.motion.position == 0.0 {
            return None;
        }
        let frame = self.motion.frame(elapsed.as_secs_f32() * 20.0, layout, crate::settings::current().chat);
        (self.motion.position > 0.0).then_some(frame)
    }
}

/// Undo Horizon's floor-based scrollbar thumb placement and apply Java 3.0.2's
/// `Math.round(smoothScrollPos * chatHeight / total - chatBottom)` offset.
pub fn rounded_thumb_shift(
    logical: usize,
    position: f32,
    track: f32,
    total: f32,
    scale: f32,
) -> f32 {
    if total <= 0.0 || !position.is_finite() {
        return 0.0;
    }
    let native_y = (logical as f32 * track / total).floor();
    let smooth_y = (position * track / total + 0.5).floor();
    (native_y - smooth_y) * scale
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expiry_keeps_clipping_after_the_mask_rounds_to_its_target() {
        let settings = ChatSettings::default();
        for remaining in [0, 1] {
            let layout = ChatLayout { line_height: 9, bottom: 500, scale: 1.0, visible_lines: remaining };
            let mut motion = ChatMotion::default();
            motion.frame(20.0, ChatLayout { visible_lines: remaining + 1, ..layout }, settings);

            // After five ticks the disappearing row is still selected by ceil,
            // but its remaining 9/32 pixels round to zero for the scissor.
            let rounded = motion.frame(5.0, layout, settings);
            assert_eq!(rounded.mask_height_px, remaining as i32 * 9);
            assert_eq!(rounded.lines_to_draw, remaining + 1);
            assert!(rounded.needs_mask());

            let settled = motion.frame(2.0, layout, settings);
            assert_eq!(settled.mask_height_px, rounded.mask_height_px);
            assert_eq!(settled.lines_to_draw, remaining);
            assert!(!settled.needs_mask());
        }
    }

    const LAYOUT: ChatLayout = ChatLayout {
        line_height: 9,
        bottom: 240,
        scale: 1.0,
        visible_lines: 8,
    };

    #[test]
    fn arrival_uses_wrapped_rows_and_ignores_a_reflow_without_new_messages() {
        use std::time::{Duration, Instant};
        let mut arrivals = ChatArrivals::default();
        let start = Instant::now();
        assert!(arrivals.frame(1, 100, start, LAYOUT, |_| unreachable!()).is_none());
        let next = arrivals.frame(1, 102, start + Duration::from_millis(50), LAYOUT, |count| {
            assert_eq!(count, 2);
            3
        }).unwrap();
        assert_eq!((next.first_line, next.first_line_offset_px), (1, 4.5));
        let next = arrivals.frame(1, 102, start + Duration::from_millis(100), LAYOUT, |_| unreachable!()).unwrap();
        assert_eq!((next.first_line, next.first_line_offset_px), (0, 6.75));
    }

    #[test]
    fn arrival_state_resets_between_views_and_after_a_hidden_interval() {
        use std::time::{Duration, Instant};
        let mut arrivals = ChatArrivals::default();
        let start = Instant::now();
        arrivals.frame(1, 4, start, LAYOUT, |_| unreachable!());
        assert!(arrivals.frame(1, 5, start, LAYOUT, |_| 1).is_some());
        assert!(arrivals.frame(2, 6, start, LAYOUT, |_| unreachable!()).is_none());
        assert!(arrivals.frame(2, 7, start + Duration::from_secs(1), LAYOUT, |_| unreachable!()).is_none());
        assert!(arrivals.frame(2, 0, start + Duration::from_secs(1), LAYOUT, |_| unreachable!()).is_none());
    }

    #[test]
    fn coalesced_history_input_matches_separate_notches_with_and_without_shift() {
        for shift in [false, true] {
            let mut single = ChatMotion::default();
            let mut split = ChatMotion::default();
            for amount in [2.5, -1.25] {
                single.scroll(history_wheel_lines(amount, shift), 100, 9, false, ChatSettings::default());
                for _ in 0..5 {
                    split.scroll(history_wheel_lines(amount / 5.0, shift), 100, 9, false, ChatSettings::default());
                }
                assert_eq!(single.fractional_target(), split.fractional_target());
            }
            assert_eq!(single.fractional_target(), if shift { 1.25 } else { 8.75 });
        }
    }

    #[test]
    fn wheel_scroll_keeps_fractional_lines_and_rounds_the_mask() {
        let mut chat = ChatMotion::default();
        let settings = ChatSettings::default();
        chat.scroll(7.0, 100, LAYOUT.line_height, false, settings);
        let frame = chat.frame(1.0, LAYOUT, settings);
        assert_eq!(frame.first_line, 3);
        assert_eq!(frame.first_line_offset_px, 4.5);
        assert_eq!(frame.mask_height_px, 36);
        assert_eq!(frame.lines_to_draw, 5);
    }

    #[test]
    fn touchpad_tracks_fractional_custom_distance_and_clamps() {
        let mut chat = ChatMotion::default();
        let settings = ChatSettings {
            pixels_per_notch: 27.0,
            ..Default::default()
        };
        chat.scroll(3.5, 100, LAYOUT.line_height, true, settings);
        let frame = chat.frame(1.0, LAYOUT, settings);
        assert_eq!(frame.first_line_offset_px, 4.5);
        chat.scroll(35.0, 4, LAYOUT.line_height, true, settings);
        assert_eq!(chat.frame(1.0, LAYOUT, settings).first_line, 4);
    }

    #[test]
    fn new_messages_preserve_scrolled_history_but_animate_at_bottom() {
        let mut chat = ChatMotion::default();
        let settings = ChatSettings::default();
        chat.scroll(7.0, 100, LAYOUT.line_height, true, settings);
        chat.new_message(2, 102, false);
        chat.new_message(42, 102, true);
        assert_eq!(chat.frame(1.0, LAYOUT, settings).first_line, 9);
        chat.reset_target(0);
        chat.frame(20.0, LAYOUT, settings);
        chat.new_message(3, 105, false);
        let frame = chat.frame(1.0, LAYOUT, settings);
        assert_eq!(frame.first_line, 1);
        assert_eq!(frame.first_line_offset_px, 4.5);
    }

    #[test]
    fn opening_moves_the_bottom_independently_of_history() {
        let mut chat = ChatMotion::default();
        let settings = ChatSettings::default();
        chat.frame(1.0, LAYOUT, settings);
        let moved = ChatLayout {
            bottom: 222,
            ..LAYOUT
        };
        assert_eq!(chat.frame(1.0, moved, settings).bottom_offset_px, 9.0);
        assert_eq!(chat.frame(1.0, moved, settings).bottom_offset_px, 4.5);
    }

    #[test]
    fn rounded_thumb_shift_matches_java_math_round() {
        // track=180, total=55: logical=7 -> floor(22.909)=22.
        // At fractional position=3.5 -> 3.5*180/55=11.454 -> Java Math.round=11 -> shift=(22-11)*1=11.0.
        assert_eq!(rounded_thumb_shift(7, 3.5, 180.0, 55.0, 1.0), 11.0);
        // At position=3.55 -> 3.55*180/55=11.618 -> Java Math.round=12 -> shift=(22-12)*1=10.0.
        assert_eq!(rounded_thumb_shift(7, 3.55, 180.0, 55.0, 1.0), 10.0);
        // Scale multiplier propagates cleanly.
        assert_eq!(rounded_thumb_shift(7, 3.55, 180.0, 55.0, 2.0), 20.0);
        // Settled frames (position == logical) keep Java's Math.round placement
        // so the thumb never snaps down by 1 px when motion stops.
        assert_eq!(rounded_thumb_shift(0, 0.0, 180.0, 55.0, 1.0), 0.0);
        assert_eq!(rounded_thumb_shift(7, 7.0, 180.0, 55.0, 1.0), -1.0);
        assert_eq!(rounded_thumb_shift(14, 14.0, 180.0, 55.0, 1.0), -1.0);
        // Zero total returns 0 safely.
        assert_eq!(rounded_thumb_shift(7, 3.5, 180.0, 0.0, 1.0), 0.0);
    }
}
