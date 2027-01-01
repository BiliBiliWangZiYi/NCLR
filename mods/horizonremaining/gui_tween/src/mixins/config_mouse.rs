// SPDX-License-Identifier: MIT
fn config_mouse(game: &mut Game<'_>, pressed: bool, right: bool) -> core::ops::ControlFlow<Result<()>> {
    match crate::game::options::gui_tween_config::mouse(game, pressed, right) {
        Some(res) => core::ops::ControlFlow::Break(res),
        None => core::ops::ControlFlow::Continue(()),
    }
}
