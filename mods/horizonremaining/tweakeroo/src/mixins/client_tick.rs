fn client_tick(game: &mut crate::game::Game<'_>) {
    let tick = tweakeroo_horizon::native_tick();
    if let Some(renderer) = game.renderer.as_mut() {
        if let Some(gamma) = tick.gamma {
            renderer.gamma = gamma;
        } else if tick.restore_gamma {
            renderer.gamma = game.settings.gamma;
        }
    }
    if tick.no_break_cooldown {
        game.destroy_delay = 0;
        if let Some(remote) = game.remote.as_mut() {
            *remote.__horizon_mixins_tweakeroo_remote_destroy_delay() = 0;
        }
    }
}
