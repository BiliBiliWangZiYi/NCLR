// `MixinLevel.tickBlockEntities`.
fn tw_tile_ticking_servers() -> std::ops::ControlFlow<()> {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    if disabled(dis::TILE_ENTITY_TICKING) { std::ops::ControlFlow::Break(()) } else { std::ops::ControlFlow::Continue(()) }
}
