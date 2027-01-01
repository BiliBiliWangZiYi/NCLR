// SPDX-License-Identifier: MIT
fn chat_message_end(_original: (), game: &Game<'_>, batch: &mut HudBatch) {
    crate::game::options::gui_tween_overlay::message_end(game, batch);
}
