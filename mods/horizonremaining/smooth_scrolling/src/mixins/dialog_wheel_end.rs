// SPDX-License-Identifier: GPL-3.0-only
fn dialog_wheel_end(original: (), game: &mut Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    if let Some(open) = game.dialogs.open.as_mut() {
        if let Some(next) = crate::game::smooth_universal::pool_end_input(
            crate::game::smooth_universal::SLOT_PRIMARY,
            f64::from(open.scroll.amount),
            is_controller,
        ) {
            open.scroll.amount = next as f32;
        }
        let mut slot_offset = 0usize;
        for field in open.fields.iter_mut() {
            if slot_offset >= 4 {
                break;
            }
            if let Some(Field::Multi(edit)) = field {
                let slot = crate::game::smooth_universal::SLOT_MULTI_0 + slot_offset;
                slot_offset += 1;
                if let Some(next) = crate::game::smooth_universal::pool_end_input(
                    slot,
                    f64::from(edit.scroll.amount),
                    is_controller,
                ) {
                    edit.scroll.amount = next as f32;
                }
            }
        }
    }
    original
}
