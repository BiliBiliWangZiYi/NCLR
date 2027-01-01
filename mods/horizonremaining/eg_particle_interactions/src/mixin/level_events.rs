// `AnvilBlock` / `GrindstoneBlock` use sparks, from their level events.
fn level_events(game: &mut Game<'_>, events: &[horizon_world::level::LevelEvent]) {
    crate::game::client_ambient::pi_events_eg_particle_interactions::level_events(game, events);
}
