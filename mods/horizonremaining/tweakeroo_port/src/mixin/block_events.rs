// disableClientBlockEvents: the server's block events (lids, pistons, notes) are not played.
fn tw_block_events(
    game: &mut Game<'_>,
    packet: ::horizon_protocol::packets::play::Clientbound,
    operation: impl FnOnce(&mut Game<'_>, ::horizon_protocol::packets::play::Clientbound) -> Result<()>,
) -> Result<()> {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    if disabled(dis::CLIENT_BLOCK_EVENTS) && matches!(packet, ::horizon_protocol::packets::play::Clientbound::BlockEvent(_)) {
        return Ok(());
    }
    operation(game, packet)
}
