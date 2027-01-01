// SPDX-License-Identifier: GPL-3.0-only
//! Scroll state and rendering geometry derived from Smooth Scrolling 3.0.2.

#![forbid(unsafe_code)]

pub mod chat;
pub mod config_ui;
pub mod creative;
pub mod entry_list;
pub mod horizon_chat;
pub mod horizon_hotbar;
pub mod horizon_lists;
pub mod hotbar;
pub mod setting_controls;
pub mod settings;
pub mod suggestions;
pub mod text_input;
pub mod touchpad;
pub mod universal_scroll;

pub(crate) fn retention_per_tick(smoothness_percent: f32) -> f64 {
    f64::from(smoothness_percent / 100.0)
}

pub(crate) fn frame_retention(smoothness_percent: f32, delta_ticks: f32) -> f64 {
    retention_per_tick(smoothness_percent).powf(f64::from(delta_ticks))
}
