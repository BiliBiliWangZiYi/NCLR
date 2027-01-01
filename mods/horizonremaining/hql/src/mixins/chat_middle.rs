// A middle click on a message of the open chat copies its text, as Ctrl + click does. The game's own
// `chat_click` hears of the left button only, so the click is kept for the next time the chat is drawn.
fn hql_chat_middle(game: &mut Game<'_>) {
    use horizon_client::clipboard::Clipboard;
    if !::hql::chat_middle() {
        return;
    }
    let cursor = game.cursor.input();
    let (x, y) = (f64::from(cursor.0), f64::from(cursor.1));
    if game.ui.chat_screen.as_ref().is_none_or(|screen| screen.takes_click(x, y)) {
        return;
    }
    let height = game.gui_size().1 as i32;
    let Some(message) = game.ui.chat.message_at(height, x, y).map(::hql::chat_text) else { return };
    game.clipboard.set(&message);
    let copied = Text::translate_with_fallback("horizon.chat.copied", "Message copied", &[]);
    game.titles.set_overlay(copied, false);
}