// SPDX-License-Identifier: GPL-3.0-only
//! Horizontal scrolling for a single-line edit box.

use crate::frame_retention;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextInputSettings {
    pub smoothness_percent: f32,
    pub pixels_per_notch: f32,
    pub cursor_margin_percent: f32,
    pub custom_cursor_update: bool,
}

impl Default for TextInputSettings {
    fn default() -> Self {
        Self {
            smoothness_percent: 50.0,
            pixels_per_notch: 100.0,
            cursor_margin_percent: 10.0,
            custom_cursor_update: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TextInputMotion {
    position: f32,
    target: f32,
    previous_cursor_x: f32,
}

impl TextInputMotion {
    pub fn snap_to(&mut self, prefix_width: u32) {
        self.position = prefix_width as f32;
        self.target = self.position;
        self.previous_cursor_x = self.position;
    }

    /// Call when the host's existing hit test says that the field is hovered.
    pub fn scroll(
        &mut self,
        wheel_x: f64,
        wheel_y: f64,
        text_width: u32,
        is_touchpad: bool,
        settings: TextInputSettings,
    ) {
        let delta = (wheel_y - wheel_x) * f64::from(settings.pixels_per_notch);
        self.target = (f64::from(self.target) - delta).clamp(0.0, f64::from(text_width)) as f32;
        if is_touchpad {
            self.position = self.target;
        }
    }

    /// Move the viewport in response to a host cursor update. The host
    /// measures the cursor's prefix with the same font used for rendering.
    pub fn cursor_moved(
        &mut self,
        cursor_x: u32,
        inner_width: u32,
        text_width: u32,
        settings: TextInputSettings,
    ) {
        let cursor = cursor_x as f32;
        let width = inner_width as f32;
        let margin = settings.cursor_margin_percent / 100.0 * width;
        let directional = settings.cursor_margin_percent > 50.0;
        if (!directional || cursor < self.previous_cursor_x) && cursor < self.target + margin {
            self.target = cursor - margin;
        } else if (!directional || cursor > self.previous_cursor_x)
            && cursor > self.target + width - margin
        {
            self.target = (cursor_x as i64 - inner_width as i64) as f32 + margin;
        }
        if directional {
            self.target = self.target.clamp(cursor - width, cursor);
        }
        self.target = self.target.clamp(0.0, text_width as f32);
        self.previous_cursor_x = cursor;
    }

    /// When custom cursor updates are disabled, the host runs its normal
    /// update and provides the measured width before its new display index.
    pub fn sync_host_display(&mut self, prefix_width: u32) {
        self.target = prefix_width as f32;
    }

    /// Advance motion and return the width limit for selecting whole glyphs
    /// before the visible prefix. Use the host font and its text boundaries.
    pub fn frame(&mut self, delta_ticks: f32, settings: TextInputSettings) -> u32 {
        let retention = frame_retention(settings.smoothness_percent, delta_ticks) as f32;
        self.position = (self.position - self.target) * retention + self.target;
        (self.position + 0.5).floor() as u32
    }

    /// Render using this residual translation. Subtract it from the mouse
    /// position when the host maps a click back to a text cursor.
    pub fn draw_offset(&self, whole_glyph_prefix_width: u32) -> f32 {
        whole_glyph_prefix_width as f32 - self.position
    }

    pub fn is_at_origin(&self) -> bool {
        self.position.abs() < 0.01 && self.target == 0.0
    }

    pub fn position(&self) -> f32 {
        self.position
    }

    pub fn target(&self) -> f32 {
        self.target
    }
}

/// Convert a GUI click coordinate into available text width from the start
/// of the currently visible prefix, matching `EditBoxMixin.findClickedPositionInTextWrap`.
pub fn clicked_room(cursor_x: f32, draw_offset: f32, text_x: f32) -> f32 {
    ((cursor_x - draw_offset).floor() - text_x).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_axes_oppositely_affect_text_scroll() {
        let settings = TextInputSettings::default();
        let mut field = TextInputMotion::default();
        field.scroll(0.5, 0.0, 200, false, settings);
        assert_eq!(field.frame(1.0, settings), 25);
        assert_eq!(field.draw_offset(23), -2.0);
        field.scroll(0.0, 0.25, 200, true, settings);
        assert_eq!(field.frame(1.0, settings), 25);
    }

    #[test]
    fn cursor_margin_relaxes_when_moving_inside_the_visible_area() {
        let settings = TextInputSettings::default();
        let mut field = TextInputMotion::default();
        field.cursor_moved(100, 100, 300, settings);
        assert_eq!(field.target, 10.0);
        field.cursor_moved(90, 100, 300, settings);
        assert_eq!(field.target, 10.0);
        field.cursor_moved(0, 100, 300, settings);
        assert_eq!(field.target, 0.0);
    }

    #[test]
    fn wide_margins_follow_direction_without_hiding_the_cursor() {
        let settings = TextInputSettings {
            cursor_margin_percent: 75.0,
            ..Default::default()
        };
        let mut field = TextInputMotion::default();
        field.cursor_moved(110, 100, 300, settings);
        assert_eq!(field.target, 85.0);
        field.cursor_moved(100, 100, 300, settings);
        assert_eq!(field.target, 25.0);
        field.cursor_moved(100, 100, 300, settings);
        assert_eq!(field.target, 25.0);
    }

    #[test]
    fn clicked_room_accounts_for_fractional_draw_offset() {
        assert_eq!(clicked_room(86.2, -3.5, 82.0), 7.0);
        assert_eq!(clicked_room(84.4, 2.5, 82.0), 0.0);
        assert_eq!(clicked_room(80.0, 0.0, 82.0), 0.0);
    }

    #[test]
    fn scrolling_to_full_text_width_settles_without_residual_offset() {
        let settings = TextInputSettings {
            smoothness_percent: 0.0,
            ..Default::default()
        };
        let mut field = TextInputMotion::default();
        assert!(field.is_at_origin());
        field.scroll(0.0, -3.0, 200, false, settings);
        assert_eq!(field.frame(1.0, settings), 200);
        assert_eq!(field.draw_offset(200), 0.0);
        assert!(!field.is_at_origin());
    }

    #[test]
    fn sync_host_display_eases_toward_host_prefix_when_custom_update_disabled() {
        let settings = TextInputSettings {
            smoothness_percent: 50.0,
            custom_cursor_update: false,
            ..Default::default()
        };
        let mut field = TextInputMotion::default();
        field.sync_host_display(80);
        assert_eq!(field.frame(1.0, settings), 40);
        assert_eq!(field.draw_offset(38), -2.0);
    }

    #[test]
    fn frame_retention_matches_java_editbox_easing_curve() {
        let settings = TextInputSettings::default();
        let mut field = TextInputMotion::default();
        field.scroll(0.0, -1.0, 400, false, settings);
        let dt = 20.0_f32 / 60.0;
        let mut expected = 0.0_f32;
        for _ in 0..10 {
            let rendered = field.frame(dt, settings);
            expected = (expected - 100.0) * 0.5_f32.powf(dt) + 100.0;
            assert_eq!(rendered, (expected + 0.5).floor() as u32);
        }
    }

    #[test]
    fn clicked_room_inverts_nonzero_fractional_offset_across_signs() {
        assert_eq!(clicked_room(390.0, 2.75, 386.0), 1.0);
        assert_eq!(clicked_room(390.0, -3.25, 386.0), 7.0);
    }
}
