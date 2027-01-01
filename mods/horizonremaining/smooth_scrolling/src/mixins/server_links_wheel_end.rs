// SPDX-License-Identifier: GPL-3.0-only
fn server_links_wheel_end(original: (), game: &mut Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    if let Some(next) = crate::game::smooth_universal::pool_end_input(
        crate::game::smooth_universal::SLOT_PRIMARY,
        f64::from(game.links_ui.scroll),
        is_controller,
    ) {
        game.links_ui.scroll = next as f32;
    }
    original
}
