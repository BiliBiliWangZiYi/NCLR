// SPDX-License-Identifier: GPL-3.0-only
fn server_links_wheel_start(game: &mut Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    let owner = std::ptr::from_ref(&game.links_ui).addr();
    if let Some(working) = crate::game::smooth_universal::pool_begin_input(
        crate::game::smooth_universal::SLOT_PRIMARY,
        smooth_scrolling_core::universal_scroll::ContainerKey::new(
            crate::game::smooth_universal::KIND_SERVER_LINKS,
            owner,
            0,
        ),
        f64::from(game.links_ui.scroll),
        0.0,
        f64::from(f32::MAX),
        false,
        true,
        smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
        is_controller,
    ) {
        game.links_ui.scroll = working as f32;
    }
}
