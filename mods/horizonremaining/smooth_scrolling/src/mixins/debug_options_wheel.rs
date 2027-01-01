// SPDX-License-Identifier: GPL-3.0-only
fn debug_options_wheel(game: &mut Game<'_>, delta: f32) -> std::ops::ControlFlow<()> {
    if crate::game::smooth_edit_box::debug_options_wheel(game, delta) {
        return std::ops::ControlFlow::Break(());
    }
    let is_controller = game.pad_stick_scroll();
    if let Some(s) = game.debug_options.as_mut() {
        let owner = std::ptr::from_ref(&*s).addr();
        if let Some(working) = crate::game::smooth_universal::pool_begin_input(
            crate::game::smooth_universal::SLOT_PRIMARY,
            smooth_scrolling_core::universal_scroll::ContainerKey::new(
                crate::game::smooth_universal::KIND_DEBUG_OPTIONS,
                owner,
                0,
            ),
            f64::from(s.scroll.amount),
            0.0,
            f64::from(f32::MAX),
            s.scroll.held(),
            true,
            smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
            is_controller,
        ) {
            s.scroll.amount = working as f32;
        }
    }
    std::ops::ControlFlow::Continue(())
}
