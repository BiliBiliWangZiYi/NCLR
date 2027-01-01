// SPDX-License-Identifier: GPL-3.0-only
fn touchpad_capture(game: &Game<'_>, event: &WindowEvent) {
    crate::game::smooth_touchpad::capture(game, event);
}
