// The item and block use mixins: what is around the clicked block before the click.
fn before_use(game: &mut Game<'_>, hit: &crate::game::Hit) {
    crate::game::client_ambient::pi_events_eg_particle_interactions::before_use(game, Some(hit));
}
