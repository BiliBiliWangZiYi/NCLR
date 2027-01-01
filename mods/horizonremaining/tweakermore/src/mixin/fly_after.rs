// flyDrag and disableCreativeFlyLandingExitFlying: `LivingEntity.travelInAir`'s drag and the end of `LocalPlayer.aiStep`.
fn tm_fly_after(game: &mut Game<'_>) {
    let (Some((on_ground, trigger)), Some(player)) = (::mod_tweakermore::flags::take_flying(), game.player.as_mut()) else { return };
    if trigger >= 2 && player.jump_trigger_time == 0 {
        // Two jumps have just switched flying off.
        return;
    }
    if !player.flying && player.ground.on_ground && ::mod_tweakermore::flags::on("disableCreativeFlyLandingExitFlying") {
        player.flying = true;
    }
    if let Some(drag) = ::mod_tweakermore::flags::modified("flyDrag").filter(|_| !on_ground) {
        // The game has just applied its own 0.91.
        let factor = f64::from((1.0 - drag) as f32) / f64::from(0.91f32);
        player.velocity.x *= factor;
        player.velocity.z *= factor;
    }
}
