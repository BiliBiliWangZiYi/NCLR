// SPDX-License-Identifier: GPL-3.0-only
fn advancements_wheel_end(original: (), game: &mut Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    if let Some((sx, sy)) = game.adv_ui.scroll {
        let nx = crate::game::smooth_universal::pool_end_input(
            crate::game::smooth_universal::SLOT_PRIMARY,
            sx,
            is_controller,
        )
        .unwrap_or(sx);
        let ny = crate::game::smooth_universal::pool_end_input(
            crate::game::smooth_universal::SLOT_SECONDARY,
            sy,
            is_controller,
        )
        .unwrap_or(sy);
        game.adv_ui.scroll = Some((nx, ny));
    }
    original
}
