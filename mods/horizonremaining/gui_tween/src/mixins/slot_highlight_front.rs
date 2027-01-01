// SPDX-License-Identifier: MIT
fn slot_highlight_front(game: &Game<'_>, front: bool) -> std::ops::ControlFlow<()> {
    if crate::game::options::gui_tween_host::slot_highlight_cancel(game, front) {
        std::ops::ControlFlow::Break(())
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
