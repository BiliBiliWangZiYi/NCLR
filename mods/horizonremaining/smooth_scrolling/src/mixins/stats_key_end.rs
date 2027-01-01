// SPDX-License-Identifier: GPL-3.0-only
fn stats_key_end(original: (), game: &mut Game<'_>) {
    let owner = std::ptr::from_ref(&game.stats_ui).addr();
    let is_controller = game.pad_synthetic_input();
    if let Some(next) = crate::game::smooth_universal::stats_key_end(
        owner,
        f64::from(game.stats_ui.scroll.amount),
        game.stats_ui.scroll.held(),
        is_controller,
    ) {
        game.stats_ui.scroll.amount = next as f32;
    }
    original
}
