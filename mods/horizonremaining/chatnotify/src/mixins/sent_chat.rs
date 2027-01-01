// `ClientPacketListenerMixin.getMessage` (sendChat). A slash line goes on to `send_command`.
fn sent_chat(message: &str) {
    if !message.starts_with('/') {
        mod_chatnotify::matching::sent(message, false);
    }
}
