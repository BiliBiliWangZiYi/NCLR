// SPDX-License-Identifier: GPL-3.0-only
fn command_block_key_start(game: &mut Game<'_>, key: KeyCode) {
    crate::game::chat::smooth_suggestions::begin_key(game, key);
}
