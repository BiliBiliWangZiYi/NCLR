fn chat_screen_frame(game: &Game<'_>) {
    use mod_chatanimation::mixin::chat_screen_mixin as mixin;
    mixin::begin_frame(&mixin::Client {
        has_player: game.player.is_some(),
        player_sleeping: game.sleeping.is_some(),
        window_height: game.renderer.as_ref().map_or(720, |r| r.config.height),
    });
}
