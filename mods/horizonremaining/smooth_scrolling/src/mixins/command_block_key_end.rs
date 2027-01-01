// SPDX-License-Identifier: GPL-3.0-only
fn command_block_key_end(original: (), game: &mut Game<'_>) {
    let () = original;
    crate::game::chat::smooth_suggestions::end_key(game);
}
