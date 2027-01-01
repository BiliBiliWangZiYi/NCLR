// SPDX-License-Identifier: GPL-3.0-only
fn chat_pointer_click_end(original: (), game: &mut Game<'_>) {
    let () = original;
    crate::game::chat::smooth_text::end_click(game);
    crate::game::chat::smooth_suggestions::end_click(game);
    crate::game::chat::smooth_chat::end_pointer(game);
}
