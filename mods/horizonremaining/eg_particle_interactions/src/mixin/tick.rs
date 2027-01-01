// The mod's particles and the entity ticks it injects into.
fn tick(value: (), game: &mut Game<'_>) {
    crate::game::client_ambient::pi_events_eg_particle_interactions::tick(game);
}
