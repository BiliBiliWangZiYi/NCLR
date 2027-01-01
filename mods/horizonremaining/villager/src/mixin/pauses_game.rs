fn pauses_game(game: &Game<'_>, value: bool) -> bool {
    value
        || (matches!(game.screen, Screen::Mod)
            && game.native_mod_screen.as_deref() == Some(mod_villager::MOD_ID)
            && mod_villager::screen_pauses()
            && game.has_singleplayer_server()
            && !game.is_published()
            && !game.has_split_players()
            && game.title.is_none())
}
