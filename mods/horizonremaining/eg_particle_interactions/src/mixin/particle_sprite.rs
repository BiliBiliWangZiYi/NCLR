// The state whose crumbs are about to be added: every caller asks for the sprite, then adds.
fn particle_sprite(state: BlockStateId) {
    mod_eg_particle_interactions::bridge::remember_state(state.0);
}
