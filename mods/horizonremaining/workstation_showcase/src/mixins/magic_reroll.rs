// Menu button 4 on an enchanting table is the re-roll; every other menu's
// button 4 goes back to the game's dispatcher.
fn magic_reroll(
    game: &mut Game<'_>,
    conn: u32,
    window: i32,
    id: i32,
) -> ::core::ops::ControlFlow<()> {
    if crate::game::lan_stations::workshow::reroll(game, conn, window, id) {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
