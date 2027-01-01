// `Screen.isPauseScreen`: an `OptionsSubScreen` pauses a single-player game.
fn pauses_game(game: &Game<'_>, value: bool) -> bool {
    value
        || (matches!(game.screen, Screen::Mod)
            && game.native_mod_screen.as_deref() == Some(mod_bactromod::MOD_ID)
            && game.has_singleplayer_server()
            && !game.is_published()
            && !game.has_split_players()
            && game.title.is_none())
}
