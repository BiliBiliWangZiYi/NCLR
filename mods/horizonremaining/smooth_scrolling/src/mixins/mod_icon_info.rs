// SPDX-License-Identifier: GPL-3.0-only
fn mod_icon_info(original: (), game: &mut Game<'_>) {
    crate::game::options::smooth_settings::attach_mod_icon(game);
    original
}
