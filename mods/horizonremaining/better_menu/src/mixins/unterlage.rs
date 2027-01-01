fn unterlage(game: &Game<'_>, batch: &mut HudBatch) -> ::core::ops::ControlFlow<bool> {
    // Fragt das Spiel etwas über dem Hauptmenü (ob ein Link geöffnet werden darf, zum Beispiel),
    // ruft es für das Menü darunter keine Mods; dann käme das normale Menü zum Vorschein.
    let haupt = game
        .title
        .as_ref()
        .is_some_and(|t| matches!(t.mode, horizon_client::title::Mode::Main));
    if !haupt || game.title_screen_render_uncovered() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let mut draw = crate::game::host::draw::GameDrawContext::new(game, batch);
    if ::mod_better_menu::lager().zeichne_unterlage(&mut draw, ::std::time::Instant::now()) {
        ::core::ops::ControlFlow::Break(false)
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
