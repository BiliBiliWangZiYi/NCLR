// f3IUseRelatedCoordinate: F3+I's /setblock with relative coordinates.
fn tm_copy_block(game: &mut Game<'_>, state: &str, tag: Option<&Tag>) -> std::ops::ControlFlow<()> {
    use mod_tweakermore::flags::on;
    if !on("f3IUseRelatedCoordinate") {
        return std::ops::ControlFlow::Continue(());
    }
    let y = if on("f3IUseRelatedCoordinateShift1") { "~1" } else { "~" };
    let data = tag.map(horizon_client::snbt::to_snbt).unwrap_or_default();
    game.set_clipboard(&format!("/setblock ~ {y} ~ {state}{data}"));
    std::ops::ControlFlow::Break(())
}
