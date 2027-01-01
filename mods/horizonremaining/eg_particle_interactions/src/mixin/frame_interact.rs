// `ItemFrameMixin.spawnParticlesOnInteract`
fn frame_interact(game: &mut Game<'_>, target: Option<InteractTarget>) {
    crate::game::client_ambient::pi_events_eg_particle_interactions::frame_interact(game, target);
}
