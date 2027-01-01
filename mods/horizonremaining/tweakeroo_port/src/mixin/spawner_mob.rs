// `MixinSpawnerRenderer`.
fn tw_spawner_mob() -> std::ops::ControlFlow<()> {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    if disabled(dis::MOB_SPAWNER_MOB_RENDERING) || disabled(dis::TILE_ENTITY_RENDERING) { std::ops::ControlFlow::Break(()) } else { std::ops::ControlFlow::Continue(()) }
}
