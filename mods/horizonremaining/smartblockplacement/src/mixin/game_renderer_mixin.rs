fn sbp_tick_use(game: &mut Game<'_>) {
    // ((MinecraftAccessor) minecraft).callStartUseItem()
    if mod_smartblockplacement::take_start_use() && game.remote.is_some() {
        game.remote_use(mod_api::InteractionAttempt::Press);
    }
}
