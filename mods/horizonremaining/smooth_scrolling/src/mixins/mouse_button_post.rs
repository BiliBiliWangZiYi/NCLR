// SPDX-License-Identifier: GPL-3.0-only
fn mouse_button_post(game: &mut Game<'_>, button: i32, pressed: bool) {
    crate::game::smooth_edit_box::after_mouse_button(game, button, pressed);
}
