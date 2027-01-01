// SPDX-License-Identifier: MIT
fn config_draw(game: &mut Game<'_>, batch: &mut HudBatch) -> core::ops::ControlFlow<()> {
    match crate::game::options::gui_tween_config::draw(game, batch) {
        Some(()) => core::ops::ControlFlow::Break(()),
        None => core::ops::ControlFlow::Continue(()),
    }
}
