// `ParticleUtilsMixin`: the mace's dust pillars.
fn smash(game: &mut Game<'_>, pos: horizon_core::position::BlockPos, count: i32) -> ::core::ops::ControlFlow<()> {
    crate::game::client_ambient::pi_events_eg_particle_interactions::smash(game, pos, count)
}
