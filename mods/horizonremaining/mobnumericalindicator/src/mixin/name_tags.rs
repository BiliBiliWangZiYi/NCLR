// `LivingEntityRendererMixin.submit` (TAIL), drawn with the level's name tags.
fn name_tags(game: &mut Game<'_>, camera: glam::DVec3, alpha: f64, out: &mut Vec<Vertex>) {
    crate::game::client_ambient::mob_numerical_indicator_game::render(game, camera, alpha, out);
}
