fn wiederkehr(game: &mut Game<'_>) {
    use horizon_client::multiplayer::Screen;
    use horizon_hooks::Hooks as _;
    use ::std::time::{Duration, Instant};
    // Wie viele Versuche schon vor dieser Runde waren, und der zuletzt gesehene.
    static STAND: ::std::sync::Mutex<(usize, Option<Instant>)> = ::std::sync::Mutex::new((0, None));
    let mut stand = STAND.lock().unwrap_or_else(::std::sync::PoisonError::into_inner);
    if game.player.is_some() {
        *stand = (0, None);
        return;
    }
    let Some(title) = game.title.as_mut() else { return };
    let horizon_client::title::Mode::Multiplayer(Screen::Disconnected { retry: Some(plan), .. }) = &mut title.mode else { return };
    if stand.1 == Some(plan.at) {
        return;
    }
    let vorher = stand.0;
    if plan.attempt >= plan.attempts {
        // Der letzte, den das Spiel macht: es fängt danach von vorn an zu zählen.
        let hooks = &horizon_client::reconnect::HOOKS;
        hooks.left();
        hooks.connecting(&horizon_hooks::Server::new(&plan.address, &plan.name, plan.lan));
        stand.0 += plan.attempts;
    }
    if vorher > 0 {
        plan.at = Instant::now() + Duration::from_secs(30);
        plan.attempt += vorher;
        plan.attempts = plan.attempt;
    }
    stand.1 = Some(plan.at);
}
