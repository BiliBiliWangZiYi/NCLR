// SPDX-License-Identifier: MIT
fn item_begin(game: &Game<'_>, batch: &mut HudBatch, stack: &ItemStack, x: f32, y: f32) {
    crate::game::options::gui_tween_host::item_begin(game, batch, stack, x, y);
}
