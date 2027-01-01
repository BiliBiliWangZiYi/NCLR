// What a server tells about its living entities (`src/seen.rs`).
fn apply_packet(game: &mut Game<'_>, packet: &C) {
    crate::game::native_hooks::client_tick_post::jade_tick::packet(game, packet);
}
