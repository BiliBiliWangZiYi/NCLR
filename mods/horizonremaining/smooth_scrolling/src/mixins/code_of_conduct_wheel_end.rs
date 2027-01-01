// SPDX-License-Identifier: GPL-3.0-only
fn code_of_conduct_wheel_end(original: (), game: &mut Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    if let Some(prompt) = game.code_of_conduct.as_mut()
        && let Some(next) = crate::game::smooth_universal::pool_end_input(
            crate::game::smooth_universal::SLOT_PRIMARY,
            f64::from(prompt.scroll.amount),
            is_controller,
        )
    {
        prompt.scroll.amount = next as f32;
    }
    original
}
