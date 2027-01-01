// SPDX-License-Identifier: MIT
fn window_begin(game: &Game<'_>, batch: &HudBatch) {
    crate::game::options::gui_tween_host::window_begin(game, batch);
}
