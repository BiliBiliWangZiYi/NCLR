// As the game asks for a worn skull's profile, just before drawing it: a player head (the only
// kind with one) gets its hat as cubes, into the same sink as the head.
fn skin_cubes_head(
    value: Option<std::sync::Arc<serde_json::Value>>,
    game: &Game<'_>,
    mob: &Mob,
    pose: glam::Mat4,
    sink: &mut horizon_client::item_render::WorldSink<'_>,
) -> Option<std::sync::Arc<serde_json::Value>> {
    if let Some(profile) = value.as_deref() {
        let wearer = [mob.position.x as f64, mob.position.y as f64, mob.position.z as f64];
        crate::game::remote::skins::skin_cubes_model::head(game, wearer, profile, pose, sink);
    }
    value
}