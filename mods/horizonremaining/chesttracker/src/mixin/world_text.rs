// Chest Tracker for Horizon: a label's styled text and its own ground.
fn chesttracker_world_text(
    game: &Game<'_>,
    draw: &mut horizon_client::world_geometry::WorldGeometry,
    text: &mod_api::WorldText,
) -> ::core::ops::ControlFlow<Result<(), DrawError>> {
    crate::game::native_custom_geometry::chesttracker_label::draw(game, draw, text)
}
