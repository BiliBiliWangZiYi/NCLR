// A freshly opened enchanting table / anvil gets its inputs back.
fn ws_station_restore(game: &mut Game<'_>, conn: u32) {
    crate::game::lan_stations::workshow::restore_station(game, conn);
}
