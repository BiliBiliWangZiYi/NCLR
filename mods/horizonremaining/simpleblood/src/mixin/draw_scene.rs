// `SceneRenderer`: an empty scene the settings asked for shows their own little one.
fn draw_scene(game: &Game<'_>, batch: &mut HudBatch, frame: &SceneFrame) -> ::core::ops::ControlFlow<Result<(), SceneError>> {
    if crate::game::client_ambient::simpleblood_scene::draw(game, batch, frame.rect) {
        ::core::ops::ControlFlow::Break(Ok(()))
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
