// blockEventThrottler: the server's block events beyond the tick's threshold are not played.
fn tm_block_events(
    game: &mut Game<'_>,
    packet: ::horizon_protocol::packets::play::Clientbound,
    operation: impl FnOnce(&mut Game<'_>, ::horizon_protocol::packets::play::Clientbound) -> Result<()>,
) -> Result<()> {
    if let ::horizon_protocol::packets::play::Clientbound::BlockEvent(event) = &packet
        && mod_tweakermore::flags::on("blockEventThrottler")
        && let Some(player) = game.player.as_ref()
    {
        let p = event.pos;
        let block = game.res.facts().get(game.world.block(p[0], p[1], p[2])).name.to_string();
        let at = player.position;
        let d = [f64::from(p[0]) + 0.5 - at.x, f64::from(p[1]) + 0.5 - at.y, f64::from(p[2]) + 0.5 - at.z];
        let time = game.visual_ticks() as i64;
        if mod_tweakermore::flags::throttle_block_event(&block, time, d.iter().map(|v| v * v).sum()) {
            return Ok(());
        }
    }
    operation(game, packet)
}
