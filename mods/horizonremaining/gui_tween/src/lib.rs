// SPDX-License-Identifier: MIT
//! GUI Tween core: easing curves, frame-rate independent tweens and effect state.

#![forbid(unsafe_code)]

pub mod config_schema;
pub mod drag;
pub mod ease;
pub mod hotbar;
pub mod settings;
pub mod slots;
pub mod tween;
pub mod window;

pub use ease::{Ease, punch, shake, tween as lerp_eased, tween_timed};
pub use tween::{Tween, ticks_from_seconds};
