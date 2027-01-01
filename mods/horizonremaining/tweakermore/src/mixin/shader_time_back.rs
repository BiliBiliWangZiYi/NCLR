// shaderGameTimeAsWorldTime: the world's own time again.
fn tm_shader_time_back(value: i32, game: &mut Game<'_>) -> i32 {
    let day = ::mod_tweakermore::flags::SHADER_DAY.swap(i64::MIN, ::core::sync::atomic::Ordering::Relaxed);
    if day != i64::MIN {
        game.world.day_time = day;
    }
    value
}
