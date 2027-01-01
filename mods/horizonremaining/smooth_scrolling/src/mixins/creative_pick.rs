// SPDX-License-Identifier: GPL-3.0-only
fn creative_pick(game: &Game<'_>, batch: &HudBatch, x: f32, y: f32) -> std::ops::ControlFlow<Option<usize>> {
    crate::game::smooth_edit_box::mark_creative_slots(game, batch);
    if let Some(slot) = crate::game::creative_screen::smooth_grid::pick(game, batch, x, y) {
        std::ops::ControlFlow::Break(Some(slot))
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
