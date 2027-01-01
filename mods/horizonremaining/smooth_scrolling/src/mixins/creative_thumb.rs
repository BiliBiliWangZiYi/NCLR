// SPDX-License-Identifier: GPL-3.0-only
fn creative_thumb(game: &Game<'_>, batch: &mut HudBatch) {
    crate::game::creative_screen::smooth_grid::position_thumb(game, batch);
}
