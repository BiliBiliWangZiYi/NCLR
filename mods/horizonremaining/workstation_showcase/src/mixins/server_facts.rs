// Rebuild the server-side anvil snapshot from the server game's own
// registries at the start of `station_changed`, before the body computes the
// station and its anvil result. The client game is skipped: its prediction
// keeps the client snapshot built in `client_tick_pre`.
fn head(game: &Game<'_>) {
    crate::game::stations::magic_client::refresh_server_facts(game);
}
