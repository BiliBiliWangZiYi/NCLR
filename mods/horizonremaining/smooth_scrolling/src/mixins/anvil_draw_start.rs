// SPDX-License-Identifier: GPL-3.0-only
fn anvil_draw_start(game: &Game<'_>, batch: &HudBatch) {
    crate::game::smooth_edit_box::begin_anvil_draw(game, batch);
}
