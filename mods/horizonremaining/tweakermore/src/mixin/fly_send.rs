// disableCreativeFlyLandingExitFlying: the server hears what the player does after the change.
fn tm_fly_send(value: bool, game: &Game<'_>) -> bool {
    game.player.as_ref().map_or(value, |p| p.flying)
}
