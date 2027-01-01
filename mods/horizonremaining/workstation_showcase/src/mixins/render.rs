// Draw the kept items on top of their blocks with the item display path.
fn ws_render(
    game: &mut Game<'_>,
    camera: glam::DVec3,
    partial: f64,
    out: &mut Vec<horizon_client::mesher::Vertex>,
) {
    crate::game::lan_stations::workshow::render_geometry(game, camera, partial, out);
}
