// The block and fluid `animateTick` mixins.
fn animate(game: &mut Game<'_>, state: horizon_world::registry::BlockStateId, pos: [i32; 3]) {
    crate::game::client_ambient::pi_events_eg_particle_interactions::animate(game, state, pos);
}
