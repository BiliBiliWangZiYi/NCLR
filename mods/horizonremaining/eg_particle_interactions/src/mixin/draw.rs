// The mod's particle group, extracted with the engine's (`ParticleEngineMixin`). At the start: the
// engine returns early when it holds no particle of its own.
fn draw(game: &mut Game<'_>, camera: glam::DVec3, alpha: f64, out: &mut Vec<Vertex>) {
    crate::game::client_ambient::pi_events_eg_particle_interactions::draw(game, camera, alpha, out);
}
