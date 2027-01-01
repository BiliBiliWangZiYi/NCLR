// SPDX-License-Identifier: MIT
fn chat_close_visual(game: &Game<'_>, reason: ChatExit) {
    crate::game::options::gui_tween_overlay::close_chat(game, reason);
}
