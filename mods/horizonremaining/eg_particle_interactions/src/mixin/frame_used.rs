// `ItemFrameMixin.interact` on a client with a server, whose clicks do not reach `interact_frame`.
fn frame_used(game: &mut Game<'_>, hand: Hand) {
    crate::game::client_ambient::pi_events_eg_particle_interactions::frame_used(game, hand);
}
