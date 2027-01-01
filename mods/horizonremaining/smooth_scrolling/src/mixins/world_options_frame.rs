// SPDX-License-Identifier: GPL-3.0-only
fn world_options_frame(game: &mut Game<'_>) {
    if let Some(o) = game.world_options.as_mut() {
        let owner = std::ptr::from_ref(&*o).addr();
        if o.view == View::Options {
            let next = crate::game::smooth_universal::pool_frame(
                smooth_scrolling_core::universal_scroll::ContainerKey::new(
                    crate::game::smooth_universal::KIND_WORLD_OPTIONS,
                    owner,
                    0,
                ),
                f64::from(o.scroll),
                0.0,
                f64::from(f32::MAX),
                false,
                true,
                smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
            );
            o.scroll = next as f32;
        } else if let Some(rules) = o.rules.as_mut() {
            let r_owner = std::ptr::from_ref(&*rules).addr();
            let next = crate::game::smooth_universal::pool_frame(
                smooth_scrolling_core::universal_scroll::ContainerKey::new(
                    crate::game::smooth_universal::KIND_WORLD_OPTIONS_RULES,
                    r_owner,
                    0,
                ),
                f64::from(rules.scroll.amount),
                0.0,
                f64::from(f32::MAX),
                rules.scroll.held(),
                true,
                smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
            );
            rules.scroll.amount = next as f32;
        }
    }
}
