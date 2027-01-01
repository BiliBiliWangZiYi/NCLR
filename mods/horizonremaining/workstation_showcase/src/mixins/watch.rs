// A kept block that is gone drops its contents (once a tick).
fn ws_watch(game: &mut Game<'_>) {
    crate::game::lan_stations::workshow::watch(game);
}
