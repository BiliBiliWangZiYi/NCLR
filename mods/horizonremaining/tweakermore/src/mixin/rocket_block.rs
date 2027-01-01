// `fireworkRocketThrottler_updateCooldown_useOnBlock` on a server.
fn tm_rocket_block(this: &mut Game<'_>, stack: &ItemStack) {
    if &*stack.item == "minecraft:firework_rocket" && !this.player.as_ref().is_some_and(|p| p.fall_flying) {
        ::mod_tweakermore::flags::rocket_used();
    }
}
