// shaderGameTimeAsWorldTime: a shader pack's `worldTime` from the game time; the day count stays. `shader_time_back` ends it.
fn tm_shader_time_set(game: &mut Game<'_>) {
    if ::mod_tweakermore::flags::on("shaderGameTimeAsWorldTime") {
        let day = game.world.day_time;
        ::mod_tweakermore::flags::SHADER_DAY.store(day, ::core::sync::atomic::Ordering::Relaxed);
        game.world.day_time = day.div_euclid(24000) * 24000 + game.world.game_time.rem_euclid(24000);
    }
}
