// SPDX-License-Identifier: GPL-3.0-only
fn station_frame(game: &mut Game<'_>) {
    if let Some(s) = game.station.as_mut() {
        let owner = std::ptr::from_ref(&*s).addr();
        if s.kind == Kind::Loom && s.loom.display && s.loom.offscreen_rows() > 0 {
            let next = crate::game::smooth_universal::pool_frame(
                smooth_scrolling_core::universal_scroll::ContainerKey::new(
                    crate::game::smooth_universal::KIND_LOOM,
                    owner,
                    0,
                ),
                f64::from(s.loom.scroll),
                0.0,
                1.0,
                s.loom.scrolling,
                false,
                smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
            );
            s.loom.scroll = (next as f32).clamp(0.0, 1.0);
            s.loom.start_row = s.loom.row_for(s.loom.scroll);
        } else if s.kind == Kind::Stonecutter && s.stonecutter_scrolls() {
            let next = crate::game::smooth_universal::pool_frame(
                smooth_scrolling_core::universal_scroll::ContainerKey::new(
                    crate::game::smooth_universal::KIND_STONECUTTER,
                    owner,
                    0,
                ),
                f64::from(s.scroll),
                0.0,
                1.0,
                s.scrolling,
                false,
                smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
            );
            s.stonecutter_scroll_to(next as f32);
        } else if s.kind == Kind::Merchant
            && let Some(m) = s.merchant.as_mut()
            && m.session.offers.len() > 7
        {
            let max = m.session.offers.len() - 7;
            let next = crate::game::smooth_universal::pool_frame(
                smooth_scrolling_core::universal_scroll::ContainerKey::new(
                    crate::game::smooth_universal::KIND_MERCHANT,
                    owner,
                    0,
                ),
                m.scroll as f64,
                0.0,
                max as f64,
                m.dragging,
                true,
                smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
            );
            m.scroll = (next.round().clamp(0.0, max as f64)) as usize;
        }
    }
}
