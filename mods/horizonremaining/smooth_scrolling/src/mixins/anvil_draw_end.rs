// SPDX-License-Identifier: GPL-3.0-only
fn anvil_draw_end(original: (), game: &mut Game<'_>, batch: &mut HudBatch) {
    crate::game::smooth_edit_box::end_anvil_draw(game, batch);
    original
}
