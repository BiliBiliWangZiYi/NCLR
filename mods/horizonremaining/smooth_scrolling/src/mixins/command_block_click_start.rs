// SPDX-License-Identifier: GPL-3.0-only
fn command_block_click_start(game: &mut Game<'_>) {
    crate::game::chat::smooth_text::begin_click(game);
    crate::game::chat::smooth_suggestions::begin_click(game);
}
