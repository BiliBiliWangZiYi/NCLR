fn chat_lines_before(game: &Game<'_>, batch: &HudBatch, now: &f32) {
    use mod_chatanimation::mixin::chat_component_mixin as mixin;
    let chat = &game.ui.chat;
    let options = &chat.options;
    let height = batch.height as i32;
    let mut lines = Vec::new();
    for draw in chat.layout(height, *now, game.screen == Screen::Chat) {
        if let horizon_client::hud_layout::GuiDraw::Text { text, y, color, .. } = draw {
            lines.push((y, f32::from((color >> 24) as u8) / 255.0, text.plain()));
        }
    }
    mixin::before_draw(
        &mixin::Layout {
            screen_height: height,
            scale: options.scale as f32,
            line_height: options.line_height(),
            line_spacing: options.line_spacing,
            text_opacity: options.opacity as f32 * 0.9 + 0.1,
        },
        &lines,
        batch.vertices.len(),
    );
}
