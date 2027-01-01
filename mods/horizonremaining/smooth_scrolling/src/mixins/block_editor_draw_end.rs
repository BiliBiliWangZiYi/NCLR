// SPDX-License-Identifier: GPL-3.0-only
fn block_editor_draw_end(
    original: (),
    game: &mut Game<'_>,
    batch: &mut horizon_client::hud::HudBatch,
) {
    let () = original;
    crate::game::smooth_edit_box::end_block_editor_draw(game, batch);
}
