// SPDX-License-Identifier: MIT
fn mod_icon(original: (), game: &mut Game<'_>) {
    crate::game::options::gui_tween_host::attach_icon(game);
    original
}
