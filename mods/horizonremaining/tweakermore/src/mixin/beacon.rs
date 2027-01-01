// disableBeaconBeamRendering.
fn tm_beacon() -> std::ops::ControlFlow<()> {
    if mod_tweakermore::flags::on("disableBeaconBeamRendering") { std::ops::ControlFlow::Break(()) } else { std::ops::ControlFlow::Continue(()) }
}
