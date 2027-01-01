// `DebugScreenEntryListMixin.onSetOverlayVisible`: with animations, closing keeps the overlay open
// while the columns slide out.
fn overlay_visible(game: &mut Game<'_>, visible: bool) -> ::core::ops::ControlFlow<()> {
    if mod_betterf3_port::set_overlay_visible(game.debug, visible) {
        ::core::ops::ControlFlow::Continue(())
    } else {
        ::core::ops::ControlFlow::Break(())
    }
}
