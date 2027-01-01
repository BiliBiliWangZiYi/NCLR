// disableLightUpdates: the client works out no light; the server's still arrives.
fn tm_light_updates(game: &mut Game<'_>) {
    if !mod_tweakermore::flags::on("disableLightUpdates") || game.remote.is_none() {
        return;
    }
    game.world.light_edits.clear();
    let Some(renderer) = game.renderer.as_ref() else { return };
    let sections = game.world.layout().sections() as i32;
    game.world.dirty_light.retain(|&(x, z)| !(0..sections).any(|y| renderer.has_section((x, y, z))));
}
