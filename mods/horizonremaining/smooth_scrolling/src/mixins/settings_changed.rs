// SPDX-License-Identifier: GPL-3.0-only
fn settings_changed(game: &Game<'_>, mod_id: &str, key: &str) {
    crate::game::options::smooth_settings::changed(game, mod_id, key);
}
