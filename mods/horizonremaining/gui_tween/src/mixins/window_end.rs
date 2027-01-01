// SPDX-License-Identifier: MIT
fn window_end(game: &Game<'_>, batch: &mut HudBatch) {
    crate::game::options::gui_tween_host::window_end(game, batch);
}
