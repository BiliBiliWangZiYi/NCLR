// SPDX-License-Identifier: GPL-3.0-only
fn options_key_end(original: Result<()>, game: &mut Game<'_>) -> Result<()> {
    crate::game::smooth_universal::options_key_end(game);
    original
}
