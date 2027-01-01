// SPDX-License-Identifier: GPL-3.0-only
fn suggestions_paint_end(game: &Game<'_>, batch: &mut HudBatch) {
    crate::game::chat::smooth_text::end_paint(batch, &game.gui.atlas);
    crate::game::chat::smooth_suggestions::end_paint(batch);
    if smooth_scrolling_core::settings::current().mask_debug {
        let screen = match game.screen {
            Screen::Chat => game.ui.chat_screen.as_ref(),
            Screen::CommandBlock => game.command_block_screen.as_ref().map(|s| &s.command),
            _ => None,
        };
        if let Some(screen) = screen {
            let field = &screen.input;
            let width = crate::game::chat::smooth_text::original_width(field);
            if field.bordered {
                let ty = field.y + (field.height - 8) / 2;
                batch.fill(
                    &game.gui.atlas,
                    (field.x + 4) as f32,
                    (ty - 10) as f32,
                    (width - 8).max(0) as f32,
                    20.0,
                    0x32ff_ff00,
                );
            } else {
                batch.fill(
                    &game.gui.atlas,
                    field.x as f32,
                    (field.y - 10) as f32,
                    width as f32,
                    20.0,
                    0x32ff_ff00,
                );
            }
            if let Some(list) = &screen.suggestions {
                let [_, y, _, h] = list.rect;
                batch.fill(&game.gui.atlas, 0.0, y as f32, batch.width, h as f32, 0x3200_ffff);
            }
        }
    }
}
