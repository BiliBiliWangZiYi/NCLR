// f3IUseRelatedCoordinate: F3+I's /summon with relative coordinates.
fn tm_copy_entity(game: &mut Game<'_>, kind: &str, tag: &Option<Tag>) -> std::ops::ControlFlow<()> {
    use mod_tweakermore::flags::on;
    if !on("f3IUseRelatedCoordinate") {
        return std::ops::ControlFlow::Continue(());
    }
    let y = if on("f3IUseRelatedCoordinateShift1") { "~1" } else { "~" };
    let mut command = format!("/summon {kind} ~ {y} ~");
    if let Some(mut tag) = tag.clone() {
        if let Tag::Compound(c) = &mut tag {
            for key in ["UUID", "Pos"] {
                c.remove(&key.into());
            }
        }
        command.push(' ');
        command.push_str(&horizon_client::snbt::pretty(&tag).plain());
    }
    game.set_clipboard(&command);
    std::ops::ControlFlow::Break(())
}
