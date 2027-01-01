// SPDX-License-Identifier: GPL-3.0-only
fn advancements_wheel_start(game: &mut Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    let owner = std::ptr::from_ref(&game.adv_ui).addr();
    let tab = game.adv_ui.tab.unwrap_or(0) as u32;
    let held = game.adv_ui.scrolling || game.adv_ui.drag.is_some();
    if let Some((sx, sy)) = game.adv_ui.scroll {
        let wx = crate::game::smooth_universal::pool_begin_input(
            crate::game::smooth_universal::SLOT_PRIMARY,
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
            is_controller,
        );
        let wy = crate::game::smooth_universal::pool_begin_input(
            crate::game::smooth_universal::SLOT_SECONDARY,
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
            is_controller,
        );
        if wx.is_some() || wy.is_some() {
            game.adv_ui.scroll = Some((wx.unwrap_or(sx), wy.unwrap_or(sy)));
        }
    }
}
