// Opening a crafting table puts its kept grid back.
fn ws_craft_open(game: &mut Game<'_>, conn: u32, pos: [i32; 3]) -> ::core::ops::ControlFlow<()> {
    crate::game::lan_stations::workshow::open_crafting(game, conn, pos);
    ::core::ops::ControlFlow::Break(())
}
