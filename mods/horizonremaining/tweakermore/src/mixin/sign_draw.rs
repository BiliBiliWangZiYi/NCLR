// The buttons of signEditScreenCancelButton and signEditScreenClearAllButton, and
// disableSignTextLengthLimit's mark before a line too long for the sign.
fn tm_sign_draw(game: &Game<'_>, batch: &mut HudBatch) {
    crate::game::client_ambient::tweakermore_native::draw_sign_buttons(game, batch);
    if !mod_tweakermore::flags::on("disableSignTextLengthLimit") {
        return;
    }
    let Some((cx, top, line_height, max, lines)) = game.sign_lines(batch.width) else { return };
    for (i, line) in lines.iter().enumerate() {
        let w = HudBatch::text_width(&game.gui.atlas, line);
        if w > max {
            let x = cx - (w as i32 / 2) as f32 - 10.0;
            batch.text(&game.gui.atlas, "!", x, top + i as f32 * line_height, rgba(255, 85, 85, 255), false);
        }
    }
}
