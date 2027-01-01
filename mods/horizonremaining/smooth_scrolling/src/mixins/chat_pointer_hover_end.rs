// SPDX-License-Identifier: GPL-3.0-only
fn chat_pointer_hover_end(original: (), game: &mut Game<'_>) {
    let () = original;
    crate::game::chat::smooth_text::restore_frame(game);
    crate::game::chat::smooth_suggestions::restore_frame(game);
    crate::game::chat::smooth_chat::end_pointer(game);
}
