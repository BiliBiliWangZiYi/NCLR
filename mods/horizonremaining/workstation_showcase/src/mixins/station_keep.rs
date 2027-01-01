// A closed enchanting table / anvil keeps its inputs.
fn ws_station_keep(game: &mut Game<'_>, conn: u32, window: Option<i32>) {
    crate::game::lan_stations::workshow::keep_station(game, conn, window);
}
