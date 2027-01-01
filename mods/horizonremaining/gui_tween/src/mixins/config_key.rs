// SPDX-License-Identifier: MIT
fn config_key(game: &mut Game<'_>, key: KeyCode) -> core::ops::ControlFlow<Result<()>> {
    match crate::game::options::gui_tween_config::key(game, key) {
        Some(res) => core::ops::ControlFlow::Break(res),
        None => core::ops::ControlFlow::Continue(()),
    }
}
