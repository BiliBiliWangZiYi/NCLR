// SPDX-License-Identifier: MIT
fn chat_panel_end(game: &Game<'_>, batch: &mut HudBatch) {
    crate::game::options::gui_tween_overlay::panel_end(game, batch);
}
