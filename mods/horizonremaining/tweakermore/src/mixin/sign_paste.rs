// signMultilinePasteSupport.
fn tm_sign_paste(game: &mut Game<'_>, shortcut: &horizon_client::clipboard::EditShortcut) -> ::core::ops::ControlFlow<()> {
    if *shortcut != horizon_client::clipboard::EditShortcut::Paste || !mod_tweakermore::flags::on("signMultilinePasteSupport") {
        return ::core::ops::ControlFlow::Continue(());
    }
    let raw = horizon_client::clipboard::Clipboard::get(&mut game.clipboard);
    let text = horizon_client::clipboard::helper_clipboard_contents(&raw);
    if !text.contains('\n') {
        return ::core::ops::ControlFlow::Continue(());
    }
    let lines: Vec<&str> = text.trim_end_matches('\n').split('\n').collect();
    for (i, line) in lines.iter().enumerate() {
        if game.sign_edit.as_ref().is_none_or(|e| e.line >= 3) {
            let rest = lines[i..].concat();
            game.sign_change(|edit| edit.insert_text(&rest));
            break;
        }
        game.sign_change(|edit| edit.insert_text(line));
        game.sign_move_line(1);
    }
    ::core::ops::ControlFlow::Break(())
}
