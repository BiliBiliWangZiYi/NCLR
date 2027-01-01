// SPDX-License-Identifier: GPL-3.0-only
fn world_options_wheel_end(original: (), game: &mut Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    if let Some(o) = game.world_options.as_mut() {
        if o.view == View::Options {
            if let Some(next) = crate::game::smooth_universal::pool_end_input(
                crate::game::smooth_universal::SLOT_PRIMARY,
                f64::from(o.scroll),
                is_controller,
            ) {
                o.scroll = next as f32;
            }
        } else if let Some(rules) = o.rules.as_mut()
            && let Some(next) = crate::game::smooth_universal::pool_end_input(
                crate::game::smooth_universal::SLOT_SECONDARY,
                f64::from(rules.scroll.amount),
                is_controller,
            )
        {
            rules.scroll.amount = next as f32;
        }
    }
    original
}
