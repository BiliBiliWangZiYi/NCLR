// `MixinBeaconRenderer`.
fn tw_beacon() -> std::ops::ControlFlow<()> {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    if disabled(dis::BEACON_BEAM_RENDERING) || disabled(dis::TILE_ENTITY_RENDERING) { std::ops::ControlFlow::Break(()) } else { std::ops::ControlFlow::Continue(()) }
}
