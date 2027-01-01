// SPDX-License-Identifier: MIT
fn slot_begin(
    game: &Game<'_>,
    batch: &mut HudBatch,
    slot: usize,
    stack: &Option<ItemStack>,
    x: f32,
    y: f32,
    drag: Option<&DragView>,
) -> std::ops::ControlFlow<()> {
    let drag_preview = drag.is_some_and(|d| matches!(d.slots.get(&slot), Some(Some(_))));
    if crate::game::options::gui_tween_host::slot_begin(
        game,
        batch,
        slot,
        stack,
        x,
        y,
        drag_preview,
    ) {
        std::ops::ControlFlow::Break(())
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
