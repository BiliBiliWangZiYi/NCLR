// SPDX-License-Identifier: GPL-3.0-only
fn chat_arrival_start(game: &mut Game<'_>, batch: &mut HudBatch, focused: bool, offset: [f32; 2], ticks: f32) -> std::ops::ControlFlow<()> {
    use std::ops::ControlFlow::{Break, Continue};
    use crate::game::chat::smooth_chat;
    smooth_chat::begin_opening(game, batch, ticks, focused, offset);
    if focused {
        if smooth_chat::paint(game, batch, ticks, offset) {
            smooth_chat::end_opening(game, batch);
            return Break(());
        }
        return Continue(());
    }
    smooth_chat::paint_unfocused(game, batch, ticks, offset);
    Break(())
}
