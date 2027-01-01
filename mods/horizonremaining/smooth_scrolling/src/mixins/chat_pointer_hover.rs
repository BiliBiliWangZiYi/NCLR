// SPDX-License-Identifier: GPL-3.0-only
fn chat_pointer_hover(game: &mut Game<'_>) {
    crate::game::chat::smooth_text::restore_frame(game);
    crate::game::chat::smooth_suggestions::restore_frame(game);
    crate::game::chat::smooth_chat::begin_pointer(game);
}
