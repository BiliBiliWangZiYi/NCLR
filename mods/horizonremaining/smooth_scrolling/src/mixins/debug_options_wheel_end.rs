// SPDX-License-Identifier: GPL-3.0-only
fn debug_options_wheel_end(original: (), game: &mut Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    if let Some(s) = game.debug_options.as_mut()
        && let Some(next) = crate::game::smooth_universal::pool_end_input(
            crate::game::smooth_universal::SLOT_PRIMARY,
            f64::from(s.scroll.amount),
            is_controller,
        )
    {
        s.scroll.amount = next as f32;
    }
    original
}
