// SPDX-License-Identifier: GPL-3.0-only
fn chat_icons_start(game: &mut Game<'_>, batch: &HudBatch) {
    crate::game::chat::smooth_chat::restore_cursor(game);
    crate::game::chat::smooth_chat::icon_start(batch);
}
