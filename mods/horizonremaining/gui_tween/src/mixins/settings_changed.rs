// SPDX-License-Identifier: MIT
fn settings_changed(game: &mut Game<'_>, mod_id: &str, key: &str) {
    crate::game::options::gui_tween_host::settings_changed(game, mod_id, key);
}
