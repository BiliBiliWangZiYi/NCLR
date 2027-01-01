// `ClientPacketListenerMixin.wrapSetOverlayMessage`, `wrapSetTitle`, `wrapSetSubtitle`, and
// `HudMixin` for a system message shown in the action bar.
fn packet_text(
    game: &mut Game<'_>,
    mut packet: ::horizon_protocol::packets::play::Clientbound,
    operation: impl FnOnce(&mut Game<'_>, ::horizon_protocol::packets::play::Clientbound) -> Result<()>,
) -> Result<()> {
    use crate::game::chat::chatnotify_game::{Line, hud_line};
    use ::horizon_protocol::packets::play::Clientbound as Packet;
    let shown = match &mut packet {
        Packet::SetActionBarText(p) => (Some(&mut p.text), Line::ActionBar, true),
        Packet::SetTitleText(p) => (Some(&mut p.text), Line::Title, true),
        Packet::SetSubtitleText(p) => (Some(&mut p.text), Line::Subtitle, true),
        Packet::SystemChat(p) if p.overlay => (Some(&mut p.content), Line::ActionBar, false),
        _ => (None, Line::ActionBar, false),
    };
    if let (Some(tag), line, from_packet) = shown {
        let text = remote_text(tag);
        match hud_line(line, from_packet, text.clone()) {
            Some(changed) => {
                if changed != text {
                    *tag = horizon_client::lan::data::component_nbt(&changed.component());
                }
            }
            None => return Ok(()),
        }
    }
    let result = operation(game, packet);
    // Handled here: the tick's look for the client's own messages must not take them again.
    crate::game::chat::chatnotify_game::seen(game);
    result
}
