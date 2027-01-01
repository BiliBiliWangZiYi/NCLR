// The mod's particles, extracted with the engine's.
fn draw(game: &mut Game<'_>, camera: glam::DVec3, alpha: f64, out: &mut Vec<Vertex>) {
    crate::game::client_ambient::simpleblood_blood::draw(game, camera, alpha, out);
}
