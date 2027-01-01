// SPDX-License-Identifier: GPL-3.0-only
fn creative_edge_tooltip(game: &mut Game<'_>, batch: &mut HudBatch) {
    crate::game::smooth_edit_box::end_creative_frame(game, batch);
    crate::game::creative_screen::smooth_grid::partial_row_tooltip(game, batch);
}
