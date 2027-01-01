// The game's own slabs are never built: the body with cubes is returned in their place.
fn skin_cubes_body(
    game: &Game<'_>,
    kind: &::std::sync::Arc<horizon_client::mobs::MobType>,
    skin: &str,
    slim: bool,
) -> ::core::ops::ControlFlow<Option<std::sync::Arc<horizon_client::mobs::Part>>> {
    ::core::ops::ControlFlow::Break(crate::game::remote::skins::skin_cubes_model::body(
        game, kind, skin, slim,
    ))
}