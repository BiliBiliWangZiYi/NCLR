// SPDX-License-Identifier: GPL-3.0-only
fn code_of_conduct_wheel_start(game: &mut Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    if let Some(prompt) = game.code_of_conduct.as_mut() {
        let owner = std::ptr::from_ref(&*prompt).addr();
        if let Some(working) = crate::game::smooth_universal::pool_begin_input(
            crate::game::smooth_universal::SLOT_PRIMARY,
            smooth_scrolling_core::universal_scroll::ContainerKey::new(
                crate::game::smooth_universal::KIND_CODE_OF_CONDUCT,
                owner,
                0,
            ),
            f64::from(prompt.scroll.amount),
            0.0,
            f64::from(f32::MAX),
            prompt.scroll.held(),
            true,
            smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
            is_controller,
        ) {
            prompt.scroll.amount = working as f32;
        }
    }
}
