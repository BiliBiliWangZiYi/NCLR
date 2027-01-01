// disableCameraFrustumCulling: entities and block entities are drawn wherever the camera looks.
fn tm_entity_frustum(game: &mut Game<'_>) -> ::core::ops::ControlFlow<Option<horizon_client::gfx::JoinedFrusta>> {
    if !mod_tweakermore::flags::on("disableCameraFrustumCulling") {
        return ::core::ops::ControlFlow::Continue(());
    }
    let own_level = game.client_own_level();
    if let Some(renderer) = game.renderer.as_mut() {
        renderer.set_world_view_own_level(own_level);
    }
    ::core::ops::ControlFlow::Break(None)
}
