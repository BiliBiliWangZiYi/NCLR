// SPDX-License-Identifier: GPL-3.0-only
fn touchpad_idle(game: &mut Game<'_>, event_loop: &dyn EventLoopCtl) {
    crate::game::smooth_edit_box::end_screen_frame(game);
    crate::game::smooth_touchpad::idle(game, event_loop);
}
