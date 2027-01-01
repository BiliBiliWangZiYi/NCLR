// flyDrag and disableCreativeFlyLandingExitFlying: what the player was doing before this tick's move.
fn tm_fly_before(this: &mut Game<'_>) {
    let free = this.riding.is_none() && this.sleeping.is_none();
    let flying = this.player.as_ref().filter(|p| free && p.flying && !p.spectator && p.may_fly);
    ::mod_tweakermore::flags::set_flying(flying.map(|p| (p.ground.on_ground, p.jump_trigger_time)));
}
