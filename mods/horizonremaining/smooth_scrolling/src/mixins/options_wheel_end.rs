// SPDX-License-Identifier: GPL-3.0-only
fn options_wheel_end(original: Result<()>, game: &mut Game<'_>) -> Result<()> {
    crate::game::options::smooth_lists::classic_end(game);
    crate::game::smooth_universal::options_wheel_end(game);
    original
}
