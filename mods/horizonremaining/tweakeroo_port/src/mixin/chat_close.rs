// `MixinChatScreen.removed`: `tweakChatPersistentText` keeps the box's text (none once sent).
fn tw_chat_close(game: &Game<'_>, reason: ChatExit) {
    let text = match reason {
        ChatExit::Done => String::new(),
        _ => game.ui.chat_screen.as_ref().map_or_else(String::new, |s| s.value().to_owned()),
    };
    mod_tweakeroo_port::flags::keep_chat_text(text);
}
