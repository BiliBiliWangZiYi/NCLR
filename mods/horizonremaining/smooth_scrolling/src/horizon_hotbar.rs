// SPDX-License-Identifier: GPL-3.0-only
//! Minimal bridge between Horizon's hotbar layout and the shared motion.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use crate::hotbar::{HotbarFrame, HotbarMotion, HotbarSettings};

#[derive(Default)]
struct ClientHotbar {
    motion: HotbarMotion,
    last_draw: Option<Instant>,
    wheel_start: Option<u8>,
    layer_start: Option<usize>,
    static_offsets: Option<[f32; 2]>,
    static_mode: bool,
}

thread_local! {
    static HOTBAR: RefCell<ClientHotbar> = RefCell::new(ClientHotbar::default());
}

const HOTBAR_MASK_WIDTH: f32 = 184.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectorBlit {
    pub x: f32,
    pub source_x: f32,
    pub width: f32,
}

/// Use the same source window on every frame. Crop only while the selector
/// crosses the seam, where Java applies its hotbar scissor.
pub fn selector_blits(
    position: f32,
    wrapped: Option<f32>,
    width: f32,
) -> [Option<SelectorBlit>; 2] {
    let clip = |x: f32| {
        let source_x = (-x).max(0.0);
        let end = (HOTBAR_MASK_WIDTH - x).min(width);
        (end > source_x).then_some(SelectorBlit {
            x: x + source_x,
            source_x,
            width: end - source_x,
        })
    };
    if let Some(wrapped) = wrapped {
        [clip(wrapped), clip(position)]
    } else {
        [
            Some(SelectorBlit {
                x: position,
                source_x: 0.0,
                width,
            }),
            None,
        ]
    }
}

impl ClientHotbar {
    fn frame(&mut self, selected: u8, now: Instant) -> HotbarFrame {
        let settings = crate::settings::current().hotbar;
        if self.static_mode != settings.static_selector {
            self.motion = HotbarMotion::default();
            self.last_draw = None;
            self.static_mode = settings.static_selector;
        }
        let elapsed = self.last_draw.replace(now).map(|last| now - last);
        match elapsed {
            Some(elapsed) if elapsed <= Duration::from_millis(500) => {
                self.motion
                    .frame(selected, elapsed.as_secs_f32() * 20.0, settings)
            }
            _ => {
                self.motion = HotbarMotion::default();
                self.motion.frame(
                    selected,
                    1.0,
                    HotbarSettings {
                        smoothness_percent: 0.0,
                        ..settings
                    },
                )
            }
        }
    }
}

pub fn wheel_start(selected: usize) {
    HOTBAR.with_borrow_mut(|hotbar| hotbar.wheel_start = u8::try_from(selected).ok());
}

pub fn wheel_end(selected: usize, wheel: i32) {
    HOTBAR.with_borrow_mut(|hotbar| {
        if let (Some(before), Ok(after)) = (hotbar.wheel_start.take(), u8::try_from(selected)) {
            hotbar
                .motion
                .after_wheel(before, after, f64::from(wheel), crate::settings::current().hotbar);
        }
    });
}

pub fn layer_start(start: Option<usize>, selected: usize) {
    HOTBAR.with_borrow_mut(|hotbar| {
        hotbar.layer_start = start;
        hotbar.static_offsets = if start.is_some() && crate::settings::current().hotbar.static_selector {
            match hotbar.frame(selected as u8, Instant::now()) {
                HotbarFrame::StaticSelector { contents_offset_x, wrapped_contents_offset_x, .. } => {
                    Some([contents_offset_x, wrapped_contents_offset_x])
                }
                _ => None,
            }
        } else { None };
    });
}

pub fn layer_end() -> Option<(usize, Option<[f32; 2]>)> {
    HOTBAR.with_borrow_mut(|hotbar| {
        let offsets = hotbar.static_offsets.take();
        hotbar.layer_start.take().map(|start| (start, offsets))
    })
}

pub fn static_offsets() -> Option<[f32; 2]> {
    HOTBAR.with_borrow(|hotbar| hotbar.static_offsets)
}

/// Returns selector blits together with `masked` matching Java's
/// `Math.round(smoothSelectorPos) > 160` scissor condition.
pub fn draw_selector(selected: i32, width: f32) -> ([Option<SelectorBlit>; 2], bool) {
    HOTBAR.with_borrow_mut(
        |hotbar| match hotbar.frame(selected as u8, Instant::now()) {
            HotbarFrame::MovingSelector {
                selector_x,
                wrapped_selector_x,
            } => (
                selector_blits(selector_x, wrapped_selector_x, width),
                wrapped_selector_x.is_some(),
            ),
            HotbarFrame::StaticSelector { selector_x, .. } => {
                (selector_blits(selector_x, None, width), false)
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_draw_keeps_the_full_sprite() {
        assert_eq!(
            selector_blits(15.2, None, 24.0),
            [
                Some(SelectorBlit {
                    x: 15.2,
                    source_x: 0.0,
                    width: 24.0
                }),
                None
            ]
        );
    }

    #[test]
    fn rollover_never_draws_outside_the_hotbar() {
        let [left, right] = selector_blits(176.5, Some(-7.5), 24.0);
        assert_eq!(
            left,
            Some(SelectorBlit {
                x: 0.0,
                source_x: 7.5,
                width: 16.5
            })
        );
        assert_eq!(
            right,
            Some(SelectorBlit {
                x: 176.5,
                source_x: 0.0,
                width: 7.5
            })
        );
    }

    #[test]
    fn first_draw_and_hidden_hud_resume_at_the_selected_slot() {
        let mut hotbar = ClientHotbar::default();
        let start = Instant::now();
        assert_eq!(
            hotbar.frame(4, start),
            HotbarFrame::MovingSelector {
                selector_x: 80.0,
                wrapped_selector_x: None,
            }
        );
        let HotbarFrame::MovingSelector { selector_x, .. } =
            hotbar.frame(5, start + Duration::from_millis(16))
        else {
            panic!("expected moving selector");
        };
        assert!(selector_x > 80.0 && selector_x < 100.0);
        assert_eq!(
            hotbar.frame(8, start + Duration::from_secs(1)),
            HotbarFrame::MovingSelector {
                selector_x: 160.0,
                wrapped_selector_x: None,
            }
        );
    }

    #[test]
    fn moving_selector_mask_matches_java_round_160_and_184_seam() {
        let settings = HotbarSettings {
            smoothness_percent: 100.0,
            ..HotbarSettings::default()
        };
        let mut at_160_4 = HotbarMotion::default();
        at_160_4.frame(8, 1.0, HotbarSettings { smoothness_percent: 0.0, ..settings });
        assert!(matches!(
            at_160_4.frame(8, 1.0, settings),
            HotbarFrame::MovingSelector { wrapped_selector_x: None, .. }
        ));

        let mut motion = HotbarMotion::default();
        motion.frame(8, 1.0, HotbarSettings { smoothness_percent: 0.0, ..settings });
        let wrap_settings = HotbarSettings {
            smoothness_percent: 20.0,
            ..HotbarSettings::default()
        };
        motion.after_wheel(8, 0, -1.0, wrap_settings);
        let HotbarFrame::MovingSelector { selector_x, wrapped_selector_x: Some(wrapped) } =
            motion.frame(0, 1.0, wrap_settings)
        else {
            panic!("expected wrap copy across 184 seam");
        };
        assert!((selector_x - 179.2).abs() < 0.001);
        let [left, right] = selector_blits(selector_x, Some(wrapped), 24.0);
        assert!(left.is_some() && right.is_some());

        let settled = motion.frame(0, 100.0, wrap_settings);
        assert!(matches!(
            settled,
            HotbarFrame::MovingSelector { selector_x, wrapped_selector_x: Some(w) }
            if (selector_x - 184.0).abs() < 0.001 && w.abs() < 0.001
        ));
    }

    #[test]
    fn disabled_rollover_takes_direct_path_in_both_directions() {
        let settings = HotbarSettings {
            rollover: false,
            ..HotbarSettings::default()
        };
        let mut left = HotbarMotion::default();
        left.after_wheel(0, 8, 1.0, settings);
        let HotbarFrame::MovingSelector { selector_x, wrapped_selector_x } = left.frame(8, 1.0, settings)
        else {
            panic!("expected moving selector");
        };
        assert!((selector_x - 128.0).abs() < 0.001 && wrapped_selector_x.is_none());

        let mut right = HotbarMotion::default();
        right.frame(8, 100.0, settings);
        right.after_wheel(8, 0, -1.0, settings);
        let HotbarFrame::MovingSelector { selector_x, wrapped_selector_x } = right.frame(0, 1.0, settings)
        else {
            panic!("expected moving selector");
        };
        assert!((selector_x - 32.0).abs() < 0.001 && wrapped_selector_x.is_none());
    }

    #[test]
    fn draw_selector_reports_masked_across_184_seam() {
        let ([first, second], masked) = draw_selector(0, 24.0);
        assert!(first.is_some() && second.is_none() && !masked);
        HOTBAR.with_borrow_mut(|hotbar| {
            hotbar.motion = HotbarMotion::default();
            hotbar.last_draw = Some(Instant::now() - Duration::from_millis(50));
            hotbar.motion.frame(8, 100.0, HotbarSettings::default());
            hotbar.motion.after_wheel(8, 0, -1.0, HotbarSettings::default());
        });
        let ([first, second], masked) = draw_selector(0, 24.0);
        assert!(first.is_some() && second.is_some() && masked);
        HOTBAR.with_borrow_mut(|hotbar| {
            hotbar.last_draw = Some(Instant::now() - Duration::from_millis(450));
        });
        let ([first, _], masked) = draw_selector(0, 24.0);
        assert!(first.is_some() && masked);
    }
}
