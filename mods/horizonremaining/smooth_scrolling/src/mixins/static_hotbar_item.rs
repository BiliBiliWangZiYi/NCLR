// SPDX-License-Identifier: GPL-3.0-only
fn static_hotbar_item(game: &Game<'_>, batch: &mut HudBatch, stack: &ItemStack, x: f32, y: f32) -> std::ops::ControlFlow<()> {
    use std::ops::ControlFlow::{Break, Continue};
    let Some(offsets) = smooth_scrolling_core::horizon_hotbar::static_offsets() else { return Continue(()) };
    let center = (batch.width as i32 / 2) as f32;
    let top = (batch.height as i32 - 23) as f32;
    let first_item = center - 88.0;
    if y != top + 4.0 || !(0.0..=160.0).contains(&(x - first_item)) || (x - first_item) % 20.0 != 0.0 {
        return Continue(());
    }
    let (left, right) = (center - 91.0, center + 91.0);
    let start = batch.vertices.len();
    for dx in offsets {
        let x = x + dx;
        if x + 18.0 > left && x - 2.0 < right {
            game.draw_item_model(batch, stack, x, y);
            game.draw_item_decorations(batch, stack, x, y, None);
        }
    }
    batch.clip_since(start, left, top, right, top + 24.0);
    Break(())
}
