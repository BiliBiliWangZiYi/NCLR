// A closed crafting table keeps its 3x3 grid.
fn ws_craft_keep(game: &mut Game<'_>, conn: u32, window: Option<i32>) {
    crate::game::lan_stations::workshow::keep_crafting(game, conn, window);
}
