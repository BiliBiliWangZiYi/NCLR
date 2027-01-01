fn frame_fog(fog: FogData, game: &Game<'_>, camera: glam::DVec3, sky: &horizon_client::environment::Sky) -> FogData {
    let partial = game.clock.fraction() as f32;
    let (rain_level, thunder_level) = game.view_weather(partial);
    let world_seed = match game.remote.as_ref() {
        Some(remote) => remote.hashed_seed,
        None => horizon_core::biome::obfuscate_seed(game.level.seed),
    };
    ::mod_betterclouds::bridge::update_frame(::mod_betterclouds::bridge::FrameSnapshot {
        submerged: !matches!(game.camera_submersion([camera.x, camera.y, camera.z]), FogType::Atmospheric),
        camera: [camera.x, camera.y, camera.z],
        cloud_height: sky.cloud_height,
        cloud_color: sky.cloud_color,
        fog_color: fog.color,
        cloud_end: fog.cloud_end,
        sun_angle_deg: sky.sun_angle,
        moon_phase: sky.moon_phase,
        rain_level,
        thunder_level,
        night_vision: game.night_vision_intensity(partial),
        game_time: game.world.game_time,
        day_time: game.view_day_time(),
        partial_tick: partial,
        world_seed,
        cloud_range: game.settings.cloud_range,
        improved_transparency: game.settings.improved_transparency,
    });
    fog
}
