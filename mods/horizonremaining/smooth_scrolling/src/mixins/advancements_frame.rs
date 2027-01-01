// SPDX-License-Identifier: GPL-3.0-only
fn advancements_frame(game: &mut Game<'_>) {
    let owner = std::ptr::from_ref(&game.adv_ui).addr();
    let tab = game.adv_ui.tab.unwrap_or(0) as u32;
    let held = game.adv_ui.scrolling || game.adv_ui.drag.is_some();
    if let Some((sx, sy)) = game.adv_ui.scroll {
        let nx = crate::game::smooth_universal::pool_frame(
            smooth_scrolling_core::universal_scroll::ContainerKey::new(
                crate::game::smooth_universal::KIND_ADV_X,
                owner,
                tab,
            ),
            sx,
            -1.0e6,
            1.0e6,
            held,
            false,
            smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
        );
        let ny = crate::game::smooth_universal::pool_frame(
            smooth_scrolling_core::universal_scroll::ContainerKey::new(
                crate::game::smooth_universal::KIND_ADV_Y,
                owner,
                tab,
            ),
            sy,
            -1.0e6,
            1.0e6,
            held,
            false,
            smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
        );
        game.adv_ui.scroll = Some((nx, ny));
    }
}
