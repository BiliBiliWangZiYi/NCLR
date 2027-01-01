// SPDX-License-Identifier: GPL-3.0-only
fn settings_page(game: &Game<'_>, i: usize) {
    crate::game::options::smooth_settings::open_page(game, i);
}
