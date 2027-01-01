// The packets the hits are read from: see `game/blood.rs`.
fn hear_packet(game: &mut Game<'_>, packet: &C) {
    crate::game::client_ambient::simpleblood_blood::packet(game, packet);
}
