// SPDX-License-Identifier: GPL-3.0-only
fn options_mouse_start(game: &Game<'_>, pressed: bool, right: bool) {
    crate::game::smooth_edit_box::begin_options_mouse(game, pressed, right);
}
