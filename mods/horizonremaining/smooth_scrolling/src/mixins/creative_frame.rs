// SPDX-License-Identifier: GPL-3.0-only
fn creative_frame(game: &mut Game<'_>) {
    crate::game::smooth_edit_box::begin_creative_frame(game);
    crate::game::creative_screen::smooth_grid::frame(game);
}
