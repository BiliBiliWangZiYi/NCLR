// SPDX-License-Identifier: GPL-3.0-only
//! Fractional row scrolling for the command suggestion window.

use crate::frame_retention;

const ROW_PX: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SuggestionSettings {
    pub smoothness_percent: f32,
    /// Zero delegates the wheel operation to the host.
    pub pixels_per_notch: f32,
}

impl Default for SuggestionSettings {
    fn default() -> Self {
        Self {
            smoothness_percent: 50.0,
            pixels_per_notch: 30.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SuggestionFrame {
    pub first_row: u32,
    pub row_offset_y: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SuggestionMotion {
    position: f32,
    target: f32,
}

impl SuggestionMotion {
    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn position(&self) -> f32 {
        self.position
    }

    pub fn new(first_row: u32) -> Self {
        let row = first_row as f32;
        Self {
            position: row,
            target: row,
        }
    }

    /// Return the tentative first row for the host to check using zero wheel
    /// displacement. A missing proposal means normal host scrolling.
    pub fn wheel_proposal(&self, delta_y: f64, settings: SuggestionSettings) -> Option<f64> {
        (settings.pixels_per_notch != 0.0).then(|| {
            // CommandSuggestionsMixin removes the host's unit clamp before
            // the popup computes its target.
            f64::from(self.target) - delta_y * f64::from(settings.pixels_per_notch / ROW_PX)
        })
    }

    /// Commit a custom wheel proposal if the host handled it. The host's
    /// clamped offset comes from its handling of the proposal rounded up.
    pub fn commit_wheel(&mut self, proposal: f64, host_row: u32, is_touchpad: bool) {
        self.target = proposal.clamp(0.0, f64::from(host_row)) as f32;
        if is_touchpad {
            self.position = self.target;
        }
    }

    pub fn keyboard_start_row(&self) -> u32 {
        self.target.floor() as u32
    }

    pub fn after_keyboard(&mut self, host_row: u32) {
        self.target = host_row as f32;
    }

    pub fn frame(&mut self, delta_ticks: f32, settings: SuggestionSettings) -> SuggestionFrame {
        let retention = frame_retention(settings.smoothness_percent, delta_ticks) as f32;
        self.position = (self.position - self.target) * retention + self.target;
        if (self.position - self.target).abs() < 1.0 / ROW_PX / 2.0 {
            self.position = self.target;
        }
        let row = self.position.floor();
        SuggestionFrame {
            first_row: row as u32,
            row_offset_y: ((row - self.position) * ROW_PX + 0.5).floor() as i32,
        }
    }
}

/// In Auto, vanilla updates the displayed row until the next extraction.
/// The Java mixin keeps its animation target unchanged in this branch.
pub fn auto_wheel_row(displayed: usize, delta_y: f64, max: usize) -> usize {
    ((displayed as f64 - delta_y) as usize).min(max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_keeps_merged_wheel_amplitude() {
        let window = SuggestionMotion::default();
        let settings = SuggestionSettings::default();
        assert_eq!(window.wheel_proposal(-2.5, settings), Some(6.25));
        assert_eq!(window.wheel_proposal(2.5, settings), Some(-6.25));
        assert_eq!(window.wheel_proposal(-0.5, settings), Some(1.25));
    }

    #[test]
    fn auto_wheel_uses_java_truncation_without_retargeting() {
        let mut window = SuggestionMotion::new(2);
        let settings = SuggestionSettings { pixels_per_notch: 0.0, ..Default::default() };
        assert!(window.wheel_proposal(0.25, settings).is_none());
        assert_eq!(auto_wheel_row(2, 0.25, 8), 1);
        assert_eq!(auto_wheel_row(2, -20.0, 8), 8);
        assert_eq!(window.frame(1.0, settings).first_row, 2);
    }

    #[test]
    fn custom_scroll_animates_fractional_rows() {
        let mut window = SuggestionMotion::default();
        let settings = SuggestionSettings::default();
        let proposal = window.wheel_proposal(-1.0, settings).unwrap();
        assert_eq!(proposal, 2.5);
        window.commit_wheel(proposal, 3, false);
        assert_eq!(
            window.frame(1.0, settings),
            SuggestionFrame {
                first_row: 1,
                row_offset_y: -3
            }
        );
    }

    #[test]
    fn keyboard_uses_pending_target_and_touchpad_is_immediate() {
        let mut window = SuggestionMotion::default();
        let settings = SuggestionSettings::default();
        window.commit_wheel(7.5, 6, true);
        assert_eq!(window.keyboard_start_row(), 6);
        assert_eq!(window.frame(1.0, settings).first_row, 6);
        window.after_keyboard(4);
        assert_eq!(window.frame(1.0, settings).first_row, 5);
    }

    #[test]
    fn auto_mode_uses_the_host_wheel_handler() {
        let window = SuggestionMotion::new(4);
        let settings = SuggestionSettings {
            pixels_per_notch: 0.0,
            ..Default::default()
        };
        assert_eq!(window.wheel_proposal(-1.0, settings), None);
        assert_eq!(window.keyboard_start_row(), 4);
    }
}
