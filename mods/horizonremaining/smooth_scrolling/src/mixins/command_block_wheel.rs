// SPDX-License-Identifier: GPL-3.0-only
fn command_block_wheel(game: &mut Game<'_>, amount: f32) -> std::ops::ControlFlow<()> {
    if crate::game::chat::smooth_suggestions::wheel(game, amount)
        || crate::game::chat::smooth_text::vertical_wheel(game, amount)
        || crate::game::smooth_edit_box::command_previous_wheel(game, amount)
    {
        std::ops::ControlFlow::Break(())
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
