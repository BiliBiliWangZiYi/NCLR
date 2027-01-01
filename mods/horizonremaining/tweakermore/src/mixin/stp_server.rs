// spectatorTeleportCommand in an own world: vanilla's `handleTeleportToEntityPacket` finds any entity by its UUID,
// Horizon's only players. Here the mobs of the level in play.
fn tm_stp_server(game: &mut Game<'_>, gi: usize, uuid: u128) -> ::core::ops::ControlFlow<()> {
    if !mod_tweakermore::flags::on("spectatorTeleportCommand") {
        return ::core::ops::ControlFlow::Continue(());
    }
    let id = game.persist.uuids.iter().find(|(_, u)| u.iter().fold(0u128, |a, i| (a << 32) | u128::from(*i as u32)) == uuid).map(|(id, _)| *id);
    let found = id.and_then(|id| game.mobs.iter().find(|m| m.id == id as u32)).map(|m| (m.position.components(), m.yaw, m.head_pitch));
    let (Some((at, yaw, pitch)), Some(host)) = (found, game.lan.as_mut()) else {
        return ::core::ops::ControlFlow::Continue(());
    };
    if host.hub.guests.iter().any(|g| g.uuid == uuid) {
        return ::core::ops::ControlFlow::Continue(());
    }
    host.hub.guests.update(gi, |g| {
        (g.yaw, g.pitch) = (yaw, pitch);
        g.new_body(true);
    });
    host.hub.teleport(gi, Some(at));
    ::core::ops::ControlFlow::Break(())
}
