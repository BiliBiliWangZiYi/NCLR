// SPDX-License-Identifier: GPL-3.0-only
//! Hotbar motion in logical GUI pixels, separate from inventory selection.

use crate::frame_retention;

const SLOT_COUNT: i32 = 9;
const SLOT_WIDTH: i32 = 20;
const SLOT_SPAN: i32 = SLOT_COUNT * SLOT_WIDTH;
const CENTER_SLOT_X: f32 = (SLOT_COUNT / 2 * SLOT_WIDTH) as f32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HotbarSettings {
    pub smoothness_percent: f32,
    pub rollover: bool,
    pub static_selector: bool,
}

impl Default for HotbarSettings {
    fn default() -> Self {
        Self {
            smoothness_percent: 20.0,
            rollover: true,
            static_selector: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HotbarFrame {
    MovingSelector {
        selector_x: f32,
        wrapped_selector_x: Option<f32>,
    },
    StaticSelector {
        selector_x: f32,
        contents_offset_x: f32,
        wrapped_contents_offset_x: f32,
    },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HotbarMotion {
    position: f32,
    rollover: i32,
}

impl HotbarMotion {
    pub fn position(&self) -> f32 {
        self.position
    }

    pub fn rollover(&self) -> i32 {
        self.rollover
    }

    /// Observe a wheel event after the host has processed it. Positive
    /// vertical input is the direction that normally decreases the slot index.
    pub fn after_wheel(
        &mut self,
        previous_slot: u8,
        selected_slot: u8,
        vertical_delta: f64,
        settings: HotbarSettings,
    ) {
        if !settings.rollover || settings.smoothness_percent == 0.0 {
            return;
        }

        if vertical_delta > 0.0 && selected_slot > previous_slot {
            self.rollover += 1;
        } else if vertical_delta < 0.0 && selected_slot < previous_slot {
            self.rollover -= 1;
        }
    }

    /// Advance once per rendered hotbar using the elapsed game delta in ticks.
    /// `selected_slot` is the host's current zero-based slot index (0–8).
    pub fn frame(
        &mut self,
        selected_slot: u8,
        delta_ticks: f32,
        settings: HotbarSettings,
    ) -> HotbarFrame {
        let rollover_space = if settings.static_selector { 1 } else { 4 };
        let period = SLOT_SPAN + rollover_space;
        let target = (i32::from(selected_slot) * SLOT_WIDTH - self.rollover * period) as f32;
        let period = period as f32;
        self.position = (f64::from(self.position - target)
            * frame_retention(settings.smoothness_percent, delta_ticks)
            + f64::from(target)) as f32;

        if self.position < 0.0 {
            self.position += period;
            self.rollover -= 1;
        } else if self.position > (SLOT_SPAN + 2 * rollover_space) as f32 {
            self.position -= period;
            self.rollover += 1;
        }

        if settings.static_selector {
            let contents_offset_x = CENTER_SLOT_X - self.position;
            let wrap = if self.position > CENTER_SLOT_X {
                period
            } else {
                -period
            };
            HotbarFrame::StaticSelector {
                selector_x: CENTER_SLOT_X,
                contents_offset_x,
                wrapped_contents_offset_x: contents_offset_x + wrap,
            }
        } else {
            // Java uses Math.round for the mask threshold and a fractional
            // translation for the visible sprites.
            let last_slot_x = ((SLOT_COUNT - 1) * SLOT_WIDTH) as f32;
            let wrapped_selector_x =
                ((self.position + 0.5).floor() > last_slot_x).then_some(self.position - period);
            HotbarFrame::MovingSelector {
                selector_x: self.position,
                wrapped_selector_x,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selector_x(frame: HotbarFrame) -> f32 {
        match frame {
            HotbarFrame::MovingSelector { selector_x, .. } => selector_x,
            _ => panic!("expected moving selector"),
        }
    }

    fn near(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 0.0001, "{actual} != {expected}");
    }

    #[test]
    fn default_retains_twenty_percent_of_distance_per_tick() {
        let settings = HotbarSettings::default();
        let mut motion = HotbarMotion::default();
        near(selector_x(motion.frame(1, 1.0, settings)), 16.0);
        near(selector_x(motion.frame(1, 1.0, settings)), 19.2);
    }

    #[test]
    fn interrupted_motion_retargets_from_the_rendered_position() {
        let settings = HotbarSettings::default();
        let mut motion = HotbarMotion::default();
        near(selector_x(motion.frame(1, 1.0, settings)), 16.0);
        near(selector_x(motion.frame(4, 1.0, settings)), 67.2);
        near(selector_x(motion.frame(0, 1.0, settings)), 13.44);
    }

    #[test]
    fn equal_elapsed_time_has_equal_motion_across_frame_rates() {
        let settings = HotbarSettings::default();
        let mut three_frames = HotbarMotion::default();
        let mut twelve_frames = HotbarMotion::default();
        for _ in 0..3 {
            three_frames.frame(6, 1.0 / 3.0, settings);
        }
        for _ in 0..12 {
            twelve_frames.frame(6, 1.0 / 12.0, settings);
        }
        near(three_frames.position, twelve_frames.position);
    }

    #[test]
    fn wheel_rollover_has_wrapped_render_positions_in_both_directions() {
        let settings = HotbarSettings::default();
        let mut decreasing = HotbarMotion::default();
        decreasing.after_wheel(0, 8, 1.0, settings);
        let HotbarFrame::MovingSelector {
            selector_x,
            wrapped_selector_x: Some(wrapped),
        } = decreasing.frame(8, 1.0, settings)
        else {
            panic!("expected a wrap copy");
        };
        near(selector_x, 164.8);
        near(wrapped, -19.2);

        let mut increasing = HotbarMotion::default();
        increasing.frame(8, 10.0, settings);
        increasing.after_wheel(8, 0, -1.0, settings);
        let HotbarFrame::MovingSelector {
            selector_x,
            wrapped_selector_x: Some(wrapped),
        } = increasing.frame(0, 1.0, settings)
        else {
            panic!("expected a wrap copy");
        };
        near(selector_x, 179.2);
        near(wrapped, -4.8);
    }

    #[test]
    fn only_wheel_changes_in_the_wrap_direction_arm_rollover() {
        let settings = HotbarSettings::default();
        let mut motion = HotbarMotion::default();
        motion.after_wheel(0, 0, 1.0, settings);
        motion.after_wheel(0, 8, -1.0, settings);
        motion.after_wheel(0, 8, 0.0, settings);
        near(selector_x(motion.frame(8, 1.0, settings)), 128.0);
    }

    #[test]
    fn disabled_rollover_uses_the_direct_route() {
        let settings = HotbarSettings {
            rollover: false,
            ..HotbarSettings::default()
        };
        let mut motion = HotbarMotion::default();
        motion.after_wheel(0, 8, 1.0, settings);
        near(selector_x(motion.frame(8, 1.0, settings)), 128.0);
    }

    #[test]
    fn zero_and_full_smoothness_match_original_endpoints() {
        let instant = HotbarSettings {
            smoothness_percent: 0.0,
            ..HotbarSettings::default()
        };
        let frozen = HotbarSettings {
            smoothness_percent: 100.0,
            ..HotbarSettings::default()
        };
        let mut motion = HotbarMotion::default();
        near(selector_x(motion.frame(4, 1.0, instant)), 80.0);
        near(selector_x(motion.frame(8, 1.0, frozen)), 80.0);
    }

    #[test]
    fn static_selector_uses_a_different_seam_and_moves_contents() {
        let settings = HotbarSettings {
            static_selector: true,
            ..HotbarSettings::default()
        };
        let mut motion = HotbarMotion::default();
        assert_eq!(
            motion.frame(5, 1.0, settings),
            HotbarFrame::StaticSelector {
                selector_x: 80.0,
                contents_offset_x: 0.0,
                wrapped_contents_offset_x: -181.0,
            }
        );
        let HotbarFrame::StaticSelector {
            selector_x,
            contents_offset_x,
            wrapped_contents_offset_x,
        } = motion.frame(5, 1.0, settings)
        else {
            panic!("expected static selector");
        };
        near(selector_x, 80.0);
        near(contents_offset_x, -16.0);
        near(wrapped_contents_offset_x, 165.0);
    }

    #[test]
    fn moving_selector_mask_threshold_matches_java_round_160() {
        let frozen = HotbarSettings {
            smoothness_percent: 100.0,
            ..HotbarSettings::default()
        };
        let mut below = HotbarMotion {
            position: 160.4,
            rollover: 0,
        };
        assert!(matches!(
            below.frame(8, 1.0, frozen),
            HotbarFrame::MovingSelector { wrapped_selector_x: None, .. }
        ));
        let mut at_half = HotbarMotion {
            position: 160.5,
            rollover: 0,
        };
        assert!(matches!(
            at_half.frame(8, 1.0, frozen),
            HotbarFrame::MovingSelector { wrapped_selector_x: Some(w), .. } if (w + 23.5).abs() < 0.001
        ));
    }
}
