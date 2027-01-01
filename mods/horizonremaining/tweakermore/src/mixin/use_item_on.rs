// `ClientPlayerInteractionManagerMixin.schematicProPlace`: before the click with this hand is used.
fn tm_use_item_on(game: &mut Game<'_>, hand: Hand) -> ::core::ops::ControlFlow<bool> {
    if game.pick().is_some() && crate::game::client_tick::tweakermore_more::throttled(game, hand) {
        return ::core::ops::ControlFlow::Break(true);
    }
    if crate::game::client_tick::tweakermore_more::piston_click(game, hand) {
        return ::core::ops::ControlFlow::Break(true);
    }
    if crate::game::client_ambient::tweakermore_native::refuses(game, hand) {
        return ::core::ops::ControlFlow::Break(true);
    }
    ::core::ops::ControlFlow::Continue(())
}
