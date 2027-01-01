// `fireworkRocketThrottler_cancelIfCooldown_useAtAir`, for the window's own world.
fn tm_rocket_air_local(this: &mut Game<'_>, block_hit: Option<&Hit>) -> ::core::ops::ControlFlow<horizon_client::Result<bool>> {
    if block_hit.is_none() && this.lan_acting.is_none() && this.remote.is_none() {
        let hand = this.hand;
        if crate::game::client_tick::tweakermore_more::throttled(this, hand) {
            return ::core::ops::ControlFlow::Break(Ok(false));
        }
    }
    ::core::ops::ControlFlow::Continue(())
}
