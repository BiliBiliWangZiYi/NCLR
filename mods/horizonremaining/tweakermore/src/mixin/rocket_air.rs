// `fireworkRocketThrottler_cancelIfCooldown_useAtAir`, then the cooldown of a use that will boost.
fn tm_rocket_air(this: &mut Game<'_>, hand: Hand) -> ::core::ops::ControlFlow<bool> {
    if crate::game::client_tick::tweakermore_more::throttled(this, hand) {
        return ::core::ops::ControlFlow::Break(false);
    }
    if this.player.as_ref().is_some_and(|p| p.fall_flying) && this.with_hand(hand, |g| g.held().is_some_and(|s| &*s.item == "minecraft:firework_rocket")) {
        ::mod_tweakermore::flags::rocket_used();
    }
    ::core::ops::ControlFlow::Continue(())
}
