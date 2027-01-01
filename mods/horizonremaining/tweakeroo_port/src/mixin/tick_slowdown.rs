// disableTickRatePlayerSlowdown: a slowed server does not slow this client below 20 ticks.
fn tw_tick_slowdown(game: &Game<'_>, value: f32) -> f32 {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    if game.remote.is_some() && disabled(dis::TICK_RATE_PLAYER_SLOWDOWN) { value.min(50.0) } else { value }
}
