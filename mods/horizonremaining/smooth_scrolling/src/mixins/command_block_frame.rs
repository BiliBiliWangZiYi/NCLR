// SPDX-License-Identifier: GPL-3.0-only
fn command_block_frame(game: &mut Game<'_>) {
    crate::game::chat::smooth_text::begin_frame(game);
    crate::game::chat::smooth_suggestions::begin_frame(game);
}
