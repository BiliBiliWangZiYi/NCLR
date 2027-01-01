// The station screen as always, then the re-roll button (magic_client re-enters
// draw_station, so the original draw runs with the button on top).
fn magic_draw(game: &mut Game<'_>, batch: &mut HudBatch) -> core::ops::ControlFlow<bool> {
    match crate::game::stations::magic_client::draw(game, batch) {
        Some(shown) => core::ops::ControlFlow::Break(shown),
        None => core::ops::ControlFlow::Continue(()),
    }
}
