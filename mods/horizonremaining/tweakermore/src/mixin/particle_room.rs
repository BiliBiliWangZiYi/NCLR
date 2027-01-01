// particleLimit: this call carries the limit into the engine, which drops the oldest particles of each group beyond it
// (`EvictingQueue`); see particle_tick.rs.
fn tm_particle_room(this: &mut ParticleEngine) -> ::core::ops::ControlFlow<()> {
    let Some(most) = mod_tweakermore::flags::take_particle_room() else { return ::core::ops::ControlFlow::Continue(()) };
    let over = this.particles.len().saturating_sub(most);
    this.particles.drain(..over);
    for group in &mut this.groups {
        let over = group.particles.len().saturating_sub(most);
        group.particles.drain(..over);
    }
    let over = this.starters.len().saturating_sub(most);
    this.starters.drain(..over);
    let over = this.elder_guardians.len().saturating_sub(most);
    this.elder_guardians.drain(..over);
    ::core::ops::ControlFlow::Break(())
}
