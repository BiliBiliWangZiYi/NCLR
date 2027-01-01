// Rebuild the server-side anvil snapshot from the server game's own
// registries before `lan_station_created` asks the mods (`anvil_update`).
// This is the owner/LAN station click path, which does not go through
// `station_changed` on the server.
fn head(game: &Game<'_>) {
    crate::game::stations::magic_client::refresh_server_facts(game);
}
