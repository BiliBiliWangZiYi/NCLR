// The clicks of a client with a server: what the block and the items do is told from here.
fn before_remote_use(game: &mut Game<'_>, hand: Hand) {
    crate::game::client_ambient::pi_events_eg_particle_interactions::before_use(game, None);
    crate::game::client_ambient::pi_events_eg_particle_interactions::remote_honey(game, hand);
}
