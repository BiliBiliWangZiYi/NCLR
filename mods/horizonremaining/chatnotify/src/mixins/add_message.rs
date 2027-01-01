// `ChatComponentMixin.wrapAddMessage` and, for the PACKET detection mode, `ChatListenerMixin`:
// every line passes `Chat::push_message`.
fn add_message(chat: &mut Chat, message: &mut Message) -> ::core::ops::ControlFlow<()> {
    use mod_chatnotify::config::ChatDetectionMode;
    let handled = match mod_chatnotify::config::with(|c| c.detection_mode) {
        // No tag, or one of vanilla's system, not-secure and error tags.
        ChatDetectionMode::HudKnownTags => message.tag.as_deref().is_none_or(|tag| {
            *tag == Tag::system_single_player(SYSTEM_INDICATOR)
                || *tag == Tag::not_secure()
                || *tag == Tag::chat_error()
        }),
        ChatDetectionMode::Hud => true,
        ChatDetectionMode::Packet => message.source != ChatSource::Client,
    };
    if handled && !mod_chatnotify::effects::process_line(&mut message.content) {
        chat.next_key.take();
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
