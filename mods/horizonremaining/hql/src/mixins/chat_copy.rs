// A click on one of HQL's tabs over the text box is HQL's.
// Ctrl + click on a message of the open chat copies its whole text, as the game's own "Copy on click"
// option does, but on a message with a link or a command too: the click ends here.
fn hql_chat_copy(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    use ::core::ops::ControlFlow::{Break, Continue};
    use horizon_client::clipboard::Clipboard;
    let cursor = game.cursor.input();
    let (x, y) = (f64::from(cursor.0), f64::from(cursor.1));
    // The text box and its suggestions keep their clicks.
    if game.ui.chat_screen.as_ref().is_none_or(|screen| screen.takes_click(x, y)) {
        return Continue(());
    }
    if ::hql::chat_press(x, y, game.gui_size().1 as f32) {
        return Break(());
    }
    if !game.has_control_down_with_quirk() {
        return Continue(());
    }
    let height = game.gui_size().1 as i32;
    let Some(message) = game.ui.chat.message_at(height, x, y).map(::hql::chat_text) else {
        return Continue(());
    };
    game.clipboard.set(&message);
    let copied = Text::translate_with_fallback("horizon.chat.copied", "Message copied", &[]);
    game.titles.set_overlay(copied, false);
    Break(())
}