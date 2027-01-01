// SPDX-License-Identifier: GPL-3.0-only
fn creative_highlight(game: &Game<'_>, batch: &HudBatch, x: f32, y: f32) -> std::ops::ControlFlow<()> {
    if crate::game::creative_screen::smooth_grid::suppress_highlight(game, batch, x, y) {
        std::ops::ControlFlow::Break(())
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
