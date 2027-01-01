// Chest Tracker for Horizon: what the mod needs of the game once a client tick.
fn chesttracker_client_tick(game: &mut Game<'_>) {
    crate::game::native_hooks::client_tick_post::chesttracker_tick::tick(game);
}
