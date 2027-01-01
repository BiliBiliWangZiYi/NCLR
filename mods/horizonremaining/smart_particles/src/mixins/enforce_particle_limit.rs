fn enforce_particle_limit(game: &mut Game<'_>) {
    use mod_smart_particles::mixin::particle_manager_mixin as mixin;
    // `Minecraft.getInstance()` reads: `player`, `gameRenderer.mainCamera` (this frame's camera),
    // `options.fov()` and the level's weather (`Level.isRaining` / `isThundering`).
    let camera = game.camera();
    let (rain, thunder) = game.weather_levels(1.0);
    let client = mixin::Client {
        player: game.player.as_ref().map(|p| [p.position.x, p.position.y, p.position.z]),
        camera_position: camera.as_ref().map_or(game.particles.camera, |c| c.position),
        camera_y_rot: camera.as_ref().map_or(0.0, |c| c.yaw),
        camera_x_rot: camera.as_ref().map_or(0.0, |c| c.pitch),
        fov: f64::from(game.settings.fov),
        raining_or_thundering: rain > 0.2 || (game.can_have_weather() && thunder > 0.9),
    };
    // `@Shadow particles`: the engine's own list, then each render group's.
    let engine = &mut game.particles;
    let mut queues: Vec<&mut Vec<horizon_client::particles::Particle>> = vec![&mut engine.particles];
    queues.extend(engine.groups.iter_mut().map(|g| &mut g.particles));
    mixin::enforce_particle_limit(
        &client,
        &mut queues,
        &mixin::SPAccessor {
            get_xyz: &|p: &horizon_client::particles::Particle| p.position,
            remove: &|p: &mut horizon_client::particles::Particle| p.remove(),
        },
    );
}

