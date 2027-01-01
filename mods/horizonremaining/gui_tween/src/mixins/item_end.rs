// SPDX-License-Identifier: MIT
fn item_end(original: (), batch: &mut HudBatch, x: f32, y: f32) {
    crate::game::options::gui_tween_host::item_end(batch, x, y);
    let _ = original;
}
