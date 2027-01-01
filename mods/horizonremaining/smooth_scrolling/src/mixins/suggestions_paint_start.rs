// SPDX-License-Identifier: GPL-3.0-only
fn suggestions_paint_start(batch: &HudBatch) {
    crate::game::chat::smooth_text::mark_paint(batch);
    crate::game::chat::smooth_suggestions::begin_paint(batch);
}
