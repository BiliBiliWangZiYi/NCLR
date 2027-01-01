// SPDX-License-Identifier: GPL-3.0-only
fn dialog_wheel_start(game: &mut Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    if let Some(open) = game.dialogs.open.as_mut() {
        let owner = std::ptr::from_ref(&*open).addr();
        if let Some(working) = crate::game::smooth_universal::pool_begin_input(
            crate::game::smooth_universal::SLOT_PRIMARY,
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
            is_controller,
        ) {
            open.scroll.amount = working as f32;
        }
        let mut slot_offset = 0usize;
        for (idx, field) in open.fields.iter_mut().enumerate() {
            if slot_offset >= 4 {
                break;
            }
            if let Some(Field::Multi(edit)) = field {
                let slot = crate::game::smooth_universal::SLOT_MULTI_0 + slot_offset;
                slot_offset += 1;
                if let Some(working) = crate::game::smooth_universal::pool_begin_input(
                    slot,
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
                    is_controller,
                ) {
                    edit.scroll.amount = working as f32;
                }
            }
        }
    }
}
