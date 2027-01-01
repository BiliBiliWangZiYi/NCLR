// `MiscUtils.handlePlayerDeceleration`: flying with no movement key held slows by the factor.
fn tw_fly_deceleration(game: &mut Game<'_>) {
    use mod_tweakeroo_port::{flags, options::tw};
    if let Some(player) = game.player.as_ref() {
        flags::set_grounded(player.ground.on_ground);
    }
    if !flags::tweak(tw::CUSTOM_FLY_DECELERATION) {
        return;
    }
    let moving = [Action::Forward, Action::Back, Action::Left, Action::Right, Action::Jump, Action::Sneak]
        .into_iter()
        .any(|a| game.keys.held(a));
    let factor = flags::double("flyDecelerationFactor");
    if let Some(player) = game.player.as_mut()
        && player.flying
        && !moving
    {
        player.velocity.x *= factor;
        player.velocity.y *= factor;
        player.velocity.z *= factor;
    }
}
