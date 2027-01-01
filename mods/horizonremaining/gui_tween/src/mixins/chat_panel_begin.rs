// SPDX-License-Identifier: MIT
fn chat_panel_begin(game: &Game<'_>, batch: &HudBatch) {
    crate::game::options::gui_tween_overlay::panel_begin(game, batch);
}
