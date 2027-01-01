// SPDX-License-Identifier: GPL-3.0-only
//! Animation state for one instance of a scrollable entry list.

use crate::frame_retention;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntryListSettings {
    pub smoothness_percent: f32,
    /// Zero lets the host widget choose its normal wheel step.
    pub pixels_per_notch: f64,
}

impl Default for EntryListSettings {
    fn default() -> Self {
        Self {
            smoothness_percent: 50.0,
            pixels_per_notch: 30.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelResult {
    pub offset: f64,
    pub handled: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EntryListMotion {
    position: f64,
    target: f64,
}

impl EntryListMotion {
    pub fn target(&self) -> f64 {
        self.target
    }

    /// Mirror the host's accepted offset after a drag, selection, or reset.
    pub fn sync(&mut self, offset: f64) {
        self.position = offset;
        self.target = offset;
    }

    /// Calculate the offset to use for both drawing and hit-testing.
    /// With smoothing disabled, leave the host's current offset alone.
    pub fn frame(
        &mut self,
        delta_ticks: f32,
        max_offset: f64,
        settings: EntryListSettings,
    ) -> Option<f64> {
        if settings.smoothness_percent == 0.0 {
            return None;
        }

        self.position = (self.position - self.target)
            * frame_retention(settings.smoothness_percent, delta_ticks)
            + self.target;
        Some((self.position + 0.5).floor().clamp(0.0, max_offset))
    }

    /// Dispatch the original widget's wheel handler once at the working offset.
    /// `run_widget` must return the offset actually accepted by the widget.
    pub fn wheel(
        &mut self,
        current_offset: f64,
        max_offset: f64,
        vertical_delta: f64,
        is_touchpad: bool,
        settings: EntryListSettings,
        run_widget: impl FnOnce(f64) -> WheelResult,
    ) -> WheelResult {
        let animated = settings.smoothness_percent != 0.0;
        let working_offset = if animated {
            self.target.clamp(0.0, max_offset)
        } else {
            current_offset
        };
        let result = run_widget(working_offset);
        self.target = if result.handled && settings.pixels_per_notch != 0.0 {
            (self.target - settings.pixels_per_notch * vertical_delta).clamp(0.0, max_offset)
        } else {
            result.offset
        };
        if is_touchpad {
            self.position = self.target;
        }
        WheelResult {
            offset: if animated {
                current_offset.clamp(0.0, max_offset)
            } else {
                self.target
            },
            handled: result.handled,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_wheel_events_accumulate_at_the_target() {
        let mut list = EntryListMotion::default();
        let settings = EntryListSettings::default();
        for start in [0.0, 30.0] {
            let result = list.wheel(0.0, 100.0, -1.0, false, settings, |offset| {
                assert_eq!(offset, start);
                WheelResult {
                    offset: offset + 8.0,
                    handled: true,
                }
            });
            assert_eq!(result.offset, 0.0);
        }
        assert_eq!(list.frame(1.0, 100.0, settings), Some(30.0));
        assert_eq!(list.frame(1.0, 100.0, settings), Some(45.0));
    }

    #[test]
    fn fractional_touchpad_scroll_bypasses_easing_and_clamps() {
        let mut list = EntryListMotion::default();
        let settings = EntryListSettings::default();
        list.wheel(0.0, 100.0, -0.15, true, settings, |_| WheelResult {
            offset: 0.0,
            handled: true,
        });
        assert_eq!(list.frame(1.0, 100.0, settings), Some(5.0));
        list.wheel(5.0, 100.0, -100.0, true, settings, |_| WheelResult {
            offset: 100.0,
            handled: true,
        });
        assert_eq!(list.frame(1.0, 100.0, settings), Some(100.0));
    }

    #[test]
    fn auto_speed_accepts_the_host_result_and_drag_cancels_motion() {
        let mut list = EntryListMotion::default();
        let settings = EntryListSettings {
            pixels_per_notch: 0.0,
            ..Default::default()
        };
        list.wheel(0.0, 100.0, -1.0, false, settings, |_| WheelResult {
            offset: 8.0,
            handled: true,
        });
        assert_eq!(list.frame(1.0, 100.0, settings), Some(4.0));
        list.sync(51.0);
        assert_eq!(list.frame(1.0, 100.0, settings), Some(51.0));
    }

    #[test]
    fn unhandled_input_keeps_the_hosts_result() {
        let mut list = EntryListMotion::default();
        let settings = EntryListSettings::default();
        let result = list.wheel(0.0, 100.0, -1.0, false, settings, |offset| WheelResult {
            offset,
            handled: false,
        });
        assert!(!result.handled);
        assert_eq!(list.frame(1.0, 100.0, settings), Some(0.0));
    }

    #[test]
    fn disabled_animation_still_applies_custom_wheel_distance() {
        let mut list = EntryListMotion::default();
        list.sync(35.0);
        let settings = EntryListSettings {
            smoothness_percent: 0.0,
            ..Default::default()
        };
        let result = list.wheel(35.0, 100.0, 1.0, false, settings, |offset| {
            assert_eq!(offset, 35.0);
            WheelResult {
                offset: 27.0,
                handled: true,
            }
        });
        assert_eq!(result.offset, 5.0);
        assert_eq!(list.frame(1.0, 100.0, settings), None);
    }
}
