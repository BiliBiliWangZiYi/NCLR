// SPDX-License-Identifier: MIT
fn config_scroll(game: &mut Game<'_>, amount: f32) -> core::ops::ControlFlow<Result<()>> {
    match crate::game::options::gui_tween_config::scroll(game, amount) {
        Some(res) => core::ops::ControlFlow::Break(res),
        None => core::ops::ControlFlow::Continue(()),
    }
}
