// SPDX-License-Identifier: MIT
fn close_key(game: &Game<'_>, key: KeyCode) -> std::ops::ControlFlow<Result<()>> {
    if crate::game::options::gui_tween_host::close_key(game, key) {
        std::ops::ControlFlow::Break(Ok(()))
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
