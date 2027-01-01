// SPDX-License-Identifier: MIT
fn chat_message_begin(game: &mut Game<'_>, batch: &HudBatch, offset: [f32; 2]) {
    crate::game::options::gui_tween_overlay::message_begin(game, batch, offset);
}
