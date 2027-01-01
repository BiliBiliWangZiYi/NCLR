fn hide_indicator(game: &mut Game<'_>) {
    // injectIndicator (`GuiMessage.Line.tag` HEAD gives null): no indicator bar.
    if mod_chatanimation::mixin::gui_message_line_mixin::inject_indicator() {
        game.ui.chat.hide_indicator = true;
    }
}
