// Chest Tracker for Horizon: `Screen.isPauseScreen`, true for each screen but `ChestTrackerScreen`.
fn chesttracker_pauses_game(value: bool, game: &Game<'_>) -> bool {
    value
        || (matches!(game.screen, Screen::Mod)
            && game.native_mod_screen.as_deref() == Some(mod_chesttracker::MOD)
            && mod_chesttracker::pauses()
            && game.has_singleplayer_server()
            && !game.is_published()
            && !game.has_split_players()
            && game.title.is_none())
}
