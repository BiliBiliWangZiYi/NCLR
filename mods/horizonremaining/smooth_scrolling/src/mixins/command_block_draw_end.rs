// SPDX-License-Identifier: GPL-3.0-only
fn command_block_draw_end(original: (), game: &mut Game<'_>) {
    let () = original;
    crate::game::chat::smooth_text::restore_frame(game);
    crate::game::chat::smooth_suggestions::restore_frame(game);
    crate::game::smooth_edit_box::end_screen_frame(game);
}
