// `ClientLevelMixin`: what a block was before it changed.
fn block_changed(pos: horizon_core::position::BlockPos, old: horizon_world::registry::BlockStateId) {
    crate::game::client_ambient::simpleblood_surface::block_changed(pos, old);
}
