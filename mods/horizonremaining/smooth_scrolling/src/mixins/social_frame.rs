// SPDX-License-Identifier: GPL-3.0-only
fn social_frame(game: &mut Game<'_>) {
    let owner = std::ptr::from_ref(&game.social).addr();
    let next = crate::game::smooth_universal::pool_frame(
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
    );
    game.social.scroll = next as f32;
}
