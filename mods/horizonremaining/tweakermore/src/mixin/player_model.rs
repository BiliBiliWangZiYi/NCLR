// disableInventoryScreenPlayerModelRendering.
fn tm_player_model() -> std::ops::ControlFlow<()> {
    if mod_tweakermore::flags::on("disableInventoryScreenPlayerModelRendering") {
        std::ops::ControlFlow::Break(())
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
