// SPDX-License-Identifier: MIT
fn event_begin(game: &mut Game<'_>, event: &WindowEvent) {
    crate::game::options::gui_tween_host::event_begin(game, event);
}
