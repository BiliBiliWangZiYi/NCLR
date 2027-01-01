// SPDX-License-Identifier: GPL-3.0-only
fn options_mouse_end(original: Result<()>, game: &mut Game<'_>) -> Result<()> {
    crate::game::smooth_edit_box::end_options_mouse(game);
    original
}
