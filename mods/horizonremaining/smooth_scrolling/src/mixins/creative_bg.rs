// SPDX-License-Identifier: GPL-3.0-only
fn creative_bg(game: &Game<'_>, batch: &mut HudBatch, phase: horizon_client::screen_draw::RenderPhase) {
    match phase {
        horizon_client::screen_draw::RenderPhase::Background => {
            crate::game::creative_screen::smooth_grid::paint_background(game, batch);
            crate::game::smooth_edit_box::mark_creative_background(game, batch);
            if game.screen == Screen::CommandBlock {
                crate::game::chat::smooth_suggestions::begin_paint(batch);
            }
        }
        horizon_client::screen_draw::RenderPhase::Foreground => {
            crate::game::smooth_edit_box::paint_screen_foreground(game, batch);
            if game.screen == Screen::CommandBlock {
                crate::game::chat::smooth_text::end_paint(batch, &game.gui.atlas);
                crate::game::chat::smooth_suggestions::end_paint(batch);
                if smooth_scrolling_core::settings::current().mask_debug
                    && let Some(screen) = game.command_block_screen.as_ref().map(|s| &s.command)
                {
                    let field = &screen.input;
                    let width = crate::game::chat::smooth_text::original_width(field);
                    let ty = field.y + (field.height - 8) / 2;
                    batch.fill(
                        &game.gui.atlas,
                        (field.x + 4) as f32,
                        (ty - 10) as f32,
                        (width - 8).max(0) as f32,
                        20.0,
                        0x32ff_ff00,
                    );
                    if let Some(list) = &screen.suggestions {
                        let [_, y, _, h] = list.rect;
                        batch.fill(
                            &game.gui.atlas,
                            0.0,
                            y as f32,
                            batch.width,
                            h as f32,
                            0x3200_ffff,
                        );
                    }
                }
            }
        }
    }
}
