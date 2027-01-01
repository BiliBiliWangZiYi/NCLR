// SPDX-License-Identifier: GPL-3.0-only
fn creative_search_click(game: &mut Game<'_>, ox: f32, oy: f32) -> std::ops::ControlFlow<bool> {
    if crate::game::smooth_edit_box::creative_click(game, ox, oy) {
        std::ops::ControlFlow::Break(true)
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
