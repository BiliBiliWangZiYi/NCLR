// SPDX-License-Identifier: GPL-3.0-only
fn chat_arrival_end(original: (), game: &mut Game<'_>, batch: &mut HudBatch) {
    let () = original;
    crate::game::chat::smooth_chat::end_opening(game, batch);
}
