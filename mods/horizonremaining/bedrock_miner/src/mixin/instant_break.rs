// `ServerPlayerGameMode.handleBlockBreakAction` breaks a block dug in one hit as its packet is
// handled. Horizon's own server keeps the dig for the end of the tick, one at a time, so of the
// torch and the piston broken in one tick only the last went, and too late. Done before the
// player's next packet, it is in vanilla's order.
fn bedrock_miner_instant_break(game: &mut Game<'_>, conn: u32) {
    let Some(play) = game.lan.as_mut().and_then(|host| host.play.get_mut(&conn)) else { return };
    let Some(pos) = play.mining.as_ref().filter(|m| m.per_tick >= 1.0).map(|m| m.pos) else { return };
    if play.digging.map(|d| d.0) != Some(pos) {
        return;
    }
    play.digging = None;
    play.mining = None;
    game.guest_destroy(conn, pos);
}
