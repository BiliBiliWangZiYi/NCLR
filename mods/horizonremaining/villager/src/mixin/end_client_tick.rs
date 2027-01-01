fn end_client_tick(game: &mut Game<'_>) {
    mod_villager::names::load_catalog(|p| crate::game::native_client_session::villager_access::novice_trades(game, p));
    mod_villager::end_client_tick(&mut crate::game::native_client_session::villager_access::GameAccess(game));
}
