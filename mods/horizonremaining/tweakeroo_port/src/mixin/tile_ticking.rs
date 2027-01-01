// `MixinLevel.tickBlockEntities`.
fn tw_tile_ticking() -> std::ops::ControlFlow<Result<()>> {
    if mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::TILE_ENTITY_TICKING) {
        std::ops::ControlFlow::Break(Ok(()))
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
