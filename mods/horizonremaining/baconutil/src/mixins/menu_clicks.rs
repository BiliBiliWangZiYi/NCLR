fn menu_clicks(game: &mut Game<'_>) {
    const MENU_MISS_TIME: i32 = 10000;

    // Horizon skips the normal click hook with a screen open
    if (game.screen == Screen::Playing && !game.screen_over_playing())
        || game.screen == Screen::Dead
        || game.sleeping.is_some()
        || game.title.is_some()
        || game.player.is_none()
        || !game
            .remote
            .as_ref()
            .is_some_and(|remote| remote.loaded_sent)
    {
        return;
    }
    let [attack, use_item] = mod_baconutil::menu_clicks();
    if (!attack && !use_item) || game.using.is_some() {
        return;
    }
    game.pick_tick_targets();
    if attack {
        // An open menu sets miss_time to 10000 every tick
        if game.clicks.miss_time == MENU_MISS_TIME {
            game.clicks.miss_time = 0;
        }
        game.remote_start_attack();
    }
    if use_item {
        game.remote_use(mod_api::InteractionAttempt::Press);
    }
    game.release_tick_targets();
}
