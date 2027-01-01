// SPDX-License-Identifier: MIT
fn boss_draw_tween(game: &Game<'_>, batch: &mut HudBatch) -> std::ops::ControlFlow<()> {
    if crate::game::options::gui_tween_overlay::draw_boss_bars(game, batch) {
        std::ops::ControlFlow::Break(())
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
