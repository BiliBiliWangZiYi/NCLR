// `ClientPacketListenerMixin` and the entity data the renderer reads.
fn apply_packet(game: &mut Game<'_>, packet: &C) {
    crate::game::client_ambient::mob_numerical_indicator_game::packet(game, packet);
}
