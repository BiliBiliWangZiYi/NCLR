// `MixinBaseSpawner`: no spin or flames.
fn tw_spawner_tick() -> std::ops::ControlFlow<()> {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    if disabled(dis::MOB_SPAWNER_MOB_RENDERING) { std::ops::ControlFlow::Break(()) } else { std::ops::ControlFlow::Continue(()) }
}
