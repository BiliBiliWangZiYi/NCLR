// particleLimit: Horizon refuses new particles when a group is full, the Java's queue drops the oldest. While the option
// is changed nothing is refused, and what is over the limit goes from the front once the new ones are in.
fn tm_particle_tick(_value: (), this: &mut Game<'_>) {
    if mod_tweakermore::flags::ask_particle_room() {
        use horizon_client_render::particles::{ParticleOptions, ParticleType};
        this.particles.add(&ParticleOptions::simple(ParticleType::EndRod), [0.0; 3], [0.0; 3]);
    }
}
