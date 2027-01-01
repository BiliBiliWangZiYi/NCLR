// `BlockBreakAndCrackingParticle_ClientLevelMixin`: the mod's particles for a broken block.
fn destroy(game: &mut Game<'_>, pos: [i32; 3], state: BlockStateId) -> ::core::ops::ControlFlow<()> {
    crate::game::client_ambient::pi_events_eg_particle_interactions::destroy(game, pos, state)
}
