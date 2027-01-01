// `MixinClientLevel.addDestroyBlockEffect`.
fn tw_break_particles() -> std::ops::ControlFlow<()> {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    if disabled(dis::BLOCK_BREAKING_PARTICLES) { std::ops::ControlFlow::Break(()) } else { std::ops::ControlFlow::Continue(()) }
}
