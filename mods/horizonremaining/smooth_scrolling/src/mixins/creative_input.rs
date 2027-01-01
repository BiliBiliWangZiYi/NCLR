// SPDX-License-Identifier: GPL-3.0-only
fn creative_input(consumed: bool, game: &Game<'_>, horizontal: f64, amount: f64) -> bool {
    consumed
        || crate::game::smooth_edit_box::creative_wheel(game, horizontal, amount)
        || crate::game::smooth_edit_box::anvil_wheel(game, horizontal, amount)
        || crate::game::smooth_edit_box::recipe_wheel(game, horizontal, amount)
        || crate::game::creative_screen::smooth_grid::wheel(game, amount as f32)
}
