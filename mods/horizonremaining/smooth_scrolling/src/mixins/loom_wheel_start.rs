// SPDX-License-Identifier: GPL-3.0-only
fn loom_wheel_start(game: &mut Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    if let Some(s) = game.station.as_mut()
        && s.loom.display
        && s.loom.offscreen_rows() > 0
    {
        let owner = std::ptr::from_ref(&*s).addr();
        if let Some(working) = crate::game::smooth_universal::pool_begin_input(
            crate::game::smooth_universal::SLOT_SECONDARY,
            smooth_scrolling_core::universal_scroll::ContainerKey::new(
                crate::game::smooth_universal::KIND_LOOM,
                owner,
                0,
            ),
            f64::from(s.loom.scroll),
            0.0,
            1.0,
            s.loom.scrolling,
            false,
            smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
            is_controller,
        ) {
            s.loom.scroll = (working as f32).clamp(0.0, 1.0);
        }
    }
}
