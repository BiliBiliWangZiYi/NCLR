// `ClientPacketListener`: what the mod reads off the packets (`di_game::packet`).
fn apply_packet(game: &mut Game<'_>, packet: &C) {
    crate::game::client_ambient::damage_indicators_game::packet(game, packet);
}
