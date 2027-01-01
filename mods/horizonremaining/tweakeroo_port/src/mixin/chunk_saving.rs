// `MixinChunkMap_moonriseBreaks`: changed chunks aren't saved while ticking.
fn tw_chunk_saving() -> std::ops::ControlFlow<()> {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    if disabled(dis::CONSTANT_CHUNK_SAVING) { std::ops::ControlFlow::Break(()) } else { std::ops::ControlFlow::Continue(()) }
}
