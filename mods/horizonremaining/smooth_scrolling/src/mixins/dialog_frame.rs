// SPDX-License-Identifier: GPL-3.0-only
fn dialog_frame(game: &mut Game<'_>) {
    if let Some(open) = game.dialogs.open.as_mut() {
        let owner = std::ptr::from_ref(&*open).addr();
        let next = crate::game::smooth_universal::pool_frame(
            smooth_scrolling_core::universal_scroll::ContainerKey::new(
                crate::game::smooth_universal::KIND_DIALOG_OUTER,
                owner,
                0,
            ),
            f64::from(open.scroll.amount),
            0.0,
            f64::from(f32::MAX),
            open.scroll.held(),
            true,
            smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
        );
        open.scroll.amount = next as f32;

        for (idx, field) in open.fields.iter_mut().enumerate() {
            if let Some(Field::Multi(edit)) = field {
                let next_m = crate::game::smooth_universal::pool_frame(
                    smooth_scrolling_core::universal_scroll::ContainerKey::new(
                        crate::game::smooth_universal::KIND_DIALOG_MULTI,
                        owner,
                        idx as u32,
                    ),
                    f64::from(edit.scroll.amount),
                    0.0,
                    f64::from(f32::MAX),
                    edit.scroll.held(),
                    true,
                    smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
                );
                edit.scroll.amount = next_m as f32;
            }
        }
    }
}
