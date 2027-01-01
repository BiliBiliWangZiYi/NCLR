fn anmeldung(
    game: &Game<'_>,
) -> ::core::ops::ControlFlow<Option<std::sync::Arc<horizon_client::auth::AuthSession>>> {
    // Eigene Welten gehören dem Konto, mit dem das Spiel gestartet wurde.
    if game.options.split_guest || game.integrated.is_some() || game.replay.standalone {
        return ::core::ops::ControlFlow::Continue(());
    }
    match ::mod_better_menu::konto::gewaehlt().and_then(|s| s.downcast::<horizon_client::auth::AuthSession>().ok()) {
        Some(s) => ::core::ops::ControlFlow::Break(Some(s)),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
