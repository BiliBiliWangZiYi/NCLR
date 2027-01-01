// `ItemFrameMixin.spawnParticlesOnDamage`
fn frame_hurt(game: &mut Game<'_>, i: usize) {
    crate::game::client_ambient::pi_events_eg_particle_interactions::frame_hurt(game, i);
}
