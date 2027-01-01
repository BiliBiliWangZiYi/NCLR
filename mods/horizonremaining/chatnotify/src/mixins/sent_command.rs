// `ClientPacketListenerMixin.getCommand` (sendCommand and sendUnattendedCommand).
fn sent_command(command: &str) {
    mod_chatnotify::matching::sent(command, true);
}
