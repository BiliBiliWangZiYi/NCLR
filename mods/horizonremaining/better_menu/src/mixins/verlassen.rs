fn verlassen(game: &mut Game<'_>, knopf: u8, normal: impl FnOnce(&mut Game<'_>, u8) -> Result<()>) -> Result<()> {
    // Knopf 2 ist „Verbindung trennen“ oder „Speichern und zum Titel“.
    if knopf != 2
        || game.replay.playing()
        || game.options.split_guest
        || game.player.is_none()
        || !::mod_better_menu::fahrt::verlassen_beginnt()
    {
        return normal(game, knopf);
    }
    // Zurück ins Spiel, damit man die Figur sieht; die Mod trennt gleich danach selbst.
    game.pause_focus = None;
    game.set_screen(Screen::Playing);
    game.capture(true);
    Ok(())
}
