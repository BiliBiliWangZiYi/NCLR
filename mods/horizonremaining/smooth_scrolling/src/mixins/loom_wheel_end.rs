// SPDX-License-Identifier: GPL-3.0-only
fn loom_wheel_end(original: (), game: &mut Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    if let Some(s) = game.station.as_mut()
        && let Some(next) = crate::game::smooth_universal::pool_end_input(
            crate::game::smooth_universal::SLOT_SECONDARY,
            f64::from(s.loom.scroll),
            is_controller,
        )
    {
        s.loom.scroll = (next as f32).clamp(0.0, 1.0);
        s.loom.start_row = s.loom.row_for(s.loom.scroll);
    }
    original
}
