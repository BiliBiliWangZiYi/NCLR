fn pause_config(paused: bool, game: &Game<'_>) -> bool {
    if paused {
        return true;
    }
    game.has_singleplayer_server()
        && !game.is_published()
        && !game.has_split_players()
        && game.title.is_none()
        && !game.dialog_open()
        && game.book.is_none()
        && game.mod_screen() == Some("betterclouds")
}
