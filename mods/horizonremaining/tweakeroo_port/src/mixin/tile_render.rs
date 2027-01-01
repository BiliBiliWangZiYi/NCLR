// `MixinBlockEntityRenderDispatcher`: the models drawn by the block entity renderer.
fn tw_tile_render(value: bool) -> bool {
    value && !mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::TILE_ENTITY_RENDERING)
}
