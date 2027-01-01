// `schematicProPlace` and the sign tweaks, for the window's own world.
fn tm_use_local(game: &mut Game<'_>) -> ::core::ops::ControlFlow<horizon_client::Result<bool>> {
    let hand = game.hand;
    if game.lan_acting.is_none() && crate::game::client_tick::tweakermore_more::throttled(game, hand) {
        return ::core::ops::ControlFlow::Break(Ok(true));
    }
    if game.lan_acting.is_none() && crate::game::client_tick::tweakermore_more::piston_click(game, hand) {
        return ::core::ops::ControlFlow::Break(Ok(true));
    }
    if game.lan_acting.is_none() && crate::game::client_ambient::tweakermore_native::refuses(game, game.hand) {
        return ::core::ops::ControlFlow::Break(Ok(true));
    }
    ::core::ops::ControlFlow::Continue(())
}
