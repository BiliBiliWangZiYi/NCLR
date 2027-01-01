// Jade for Horizon: `Screen.isPauseScreen`, true for its config screens and false for `PinScreen`.
fn jade_pauses_game(game: &Game<'_>, value: bool) -> bool {
    value
        || (matches!(game.screen, Screen::Mod)
            && game.native_mod_screen.as_deref() == Some(mod_jade_port::MOD)
            && mod_jade_port::pauses()
            && game.has_singleplayer_server()
            && !game.is_published()
            && !game.has_split_players()
            && game.title.is_none())
}
