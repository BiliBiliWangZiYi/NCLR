// The same mixin's inject into `addBreakingParticles`.
fn crack(game: &mut Game<'_>, pos: [i32; 3], face: [i32; 3], state: BlockStateId) -> ::core::ops::ControlFlow<()> {
    crate::game::client_ambient::pi_events_eg_particle_interactions::crack(game, pos, face, state)
}
