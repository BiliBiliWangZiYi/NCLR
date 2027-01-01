// SPDX-License-Identifier: GPL-3.0-only
fn debug_options_frame(game: &mut Game<'_>) {
    if let Some(s) = game.debug_options.as_mut() {
        let owner = std::ptr::from_ref(&*s).addr();
        let next = crate::game::smooth_universal::pool_frame(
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
        );
        s.scroll.amount = next as f32;
    }
}
