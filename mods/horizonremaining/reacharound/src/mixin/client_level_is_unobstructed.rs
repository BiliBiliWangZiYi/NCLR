fn reacharound_client_level_is_unobstructed(
    game: &Game<'_>,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockStateId,
) -> ::core::ops::ControlFlow<Result<bool, LevelReadError>> {
    // A server's level: the function's own body.
    if game.is_logical_server() {
        return ::core::ops::ControlFlow::Continue(());
    }
    // The client's `Level.isUnobstructed(state, pos, CollisionContext.empty())`: the same test on
    // the level this client shows.
    let Some(world) = game.native_level_read_world(level) else {
        return ::core::ops::ControlFlow::Break(Err(LevelReadError::Stale));
    };
    let mut scene = SceneCollisions {
        world,
        binding: game.collision,
        subject: None,
    };
    let shape = match game.collision.collision_shape_with_context(
        &mut scene,
        state,
        BlockPos::new(pos[0], pos[1], pos[2]),
        &CollisionContext::empty(false),
    ) {
        Ok(shape) => shape,
        Err(_) => return ::core::ops::ControlFlow::Break(Err(LevelReadError::Unavailable)),
    };
    if shape.is_empty() {
        return ::core::ops::ControlFlow::Break(Ok(true));
    }
    let shape = shape.moved(Vec3::new(
        f64::from(pos[0]),
        f64::from(pos[1]),
        f64::from(pos[2]),
    ));
    ::core::ops::ControlFlow::Break(game.is_shape_unobstructed(level, &shape))
}
