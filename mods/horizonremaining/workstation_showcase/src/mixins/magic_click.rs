// A click on the re-roll button is the button's; any other click stays with the
// original station_click.
fn magic_click(game: &mut Game<'_>, right: bool) -> core::ops::ControlFlow<bool> {
    match crate::game::stations::magic_client::click(game, right) {
        Some(used) => core::ops::ControlFlow::Break(used),
        None => core::ops::ControlFlow::Continue(()),
    }
}
