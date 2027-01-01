fn reise(game: &mut Game<'_>, batch: &mut HudBatch) -> ::core::ops::ControlFlow<bool> {
    if !game.remote_screen_up() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let (w, h) = (batch.width, batch.height);
    let Some(r) = &game.remote else {
        return ::core::ops::ControlFlow::Continue(());
    };
    // Portale und das Umkonfigurieren haben eigene Bildschirme.
    if r.reconfiguring.is_some() || r.level_load.reason != horizon_client::level_loading::Reason::Other {
        return ::core::ops::ControlFlow::Continue(());
    }
    let anteil = game
        .integrated
        .as_ref()
        .map(|i| i.load_view())
        .filter(|v| v.has_progress())
        .map(|_| game.loading_progress);
    let lage = ::mod_better_menu::fahrt::Reise {
        neu: game.player.is_none(),
        server: game.integrated.is_none(),
        beigetreten: r.joined,
        status: if r.joined { "" } else { r.status.as_str() },
        anteil,
        abbrechen: game.connect_cancel((w, h)).map(|(x, y)| [x, y, 200.0, 20.0]),
        maus: {
            let (x, y) = game.cursor.pixel();
            [x, y]
        },
    };
    let gezeichnet = {
        let mut draw = crate::game::host::draw::GameDrawContext::new(&*game, batch);
        ::mod_better_menu::fahrt::reise(&mut draw, &lage)
    };
    if gezeichnet {
        horizon_client::widgets::begin_screen(|| horizon_client::widgets::ScreenInfo::new("connect", ""));
        ::core::ops::ControlFlow::Break(true)
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
