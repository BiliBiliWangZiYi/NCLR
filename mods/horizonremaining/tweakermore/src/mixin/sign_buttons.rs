// The clicks on signEditScreenCancelButton's and signEditScreenClearAllButton's buttons.
fn tm_sign_buttons(game: &mut Game<'_>, size: [u32; 2]) -> ::core::ops::ControlFlow<()> {
    let b = HudBatch::new(size, game.settings.gui_scale_inputs());
    let (mx, my) = game.cursor.input();
    for (i, _, r) in crate::game::client_ambient::tweakermore_native::sign_buttons(b.width, b.height) {
        if mx < r[0] || mx >= r[0] + r[2] || my < r[1] || my >= r[1] + r[3] {
            continue;
        }
        game.audio.play_button_click();
        if i == 0 {
            mod_tweakermore::stash::put("sign_rollback", true);
            game.close_sign_editor();
        } else {
            for _ in 0..4 {
                game.sign_change(|edit| edit.set_value(""));
                game.sign_move_line(1);
            }
            let line = game.sign_edit.as_ref().map_or(0, |e| e.line);
            game.sign_move_line((4 - line) & 3);
        }
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
