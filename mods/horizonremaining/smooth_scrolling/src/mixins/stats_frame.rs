// SPDX-License-Identifier: GPL-3.0-only
fn stats_frame(game: &mut Game<'_>) {
    let owner = std::ptr::from_ref(&game.stats_ui).addr();
    let next = crate::game::smooth_universal::pool_frame(
        smooth_scrolling_core::universal_scroll::ContainerKey::new(
            crate::game::smooth_universal::KIND_STATS,
            owner,
            0,
        ),
        f64::from(game.stats_ui.scroll.amount),
        0.0,
        f64::from(f32::MAX),
        game.stats_ui.scroll.held(),
        true,
        smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
    );
    game.stats_ui.scroll.amount = next as f32;
}
