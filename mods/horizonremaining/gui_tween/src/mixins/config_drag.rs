// SPDX-License-Identifier: MIT
fn config_drag(game: &mut Game<'_>) -> core::ops::ControlFlow<Result<()>> {
    match crate::game::options::gui_tween_config::drag(game) {
        Some(res) => core::ops::ControlFlow::Break(res),
        None => core::ops::ControlFlow::Continue(()),
    }
}
