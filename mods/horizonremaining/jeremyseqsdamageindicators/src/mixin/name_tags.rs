// `LevelRenderEvents.COLLECT_SUBMITS`
fn name_tags(game: &mut Game<'_>, camera: glam::DVec3, alpha: f64, see_through: &mut Vec<Vertex>) {
    crate::game::client_ambient::damage_indicators_game::render(game, camera, alpha, see_through);
}
