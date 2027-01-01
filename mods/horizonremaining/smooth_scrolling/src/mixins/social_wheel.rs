// SPDX-License-Identifier: GPL-3.0-only
fn social_wheel(game: &mut Game<'_>, delta: f32) -> std::ops::ControlFlow<()> {
    if crate::game::smooth_edit_box::social_wheel(game, delta) {
        return std::ops::ControlFlow::Break(());
    }
    let is_controller = game.pad_stick_scroll();
    let owner = std::ptr::from_ref(&game.social).addr();
    if let Some(working) = crate::game::smooth_universal::pool_begin_input(
        crate::game::smooth_universal::SLOT_PRIMARY,
        smooth_scrolling_core::universal_scroll::ContainerKey::new(
            crate::game::smooth_universal::KIND_SOCIAL,
            owner,
            0,
        ),
        f64::from(game.social.scroll),
        0.0,
        f64::from(f32::MAX),
        false,
        true,
        smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
        is_controller,
    ) {
        game.social.scroll = working as f32;
    }
    std::ops::ControlFlow::Continue(())
}
