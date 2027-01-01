// SPDX-License-Identifier: GPL-3.0-only
fn server_links_frame(game: &mut Game<'_>) {
    let owner = std::ptr::from_ref(&game.links_ui).addr();
    let next = crate::game::smooth_universal::pool_frame(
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
    );
    game.links_ui.scroll = next as f32;
}
