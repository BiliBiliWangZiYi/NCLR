// blockBreakingCooldownOverride: creative mode's 5 ticks, when the tick before set them.
fn tm_break_cooldown_before(game: &mut Game<'_>) {
    let now = game.destroy_delay;
    let before = mod_tweakermore::stash::take::<u32>("destroy_delay");
    if game.creative && now == 5 && before != Some(6) && mod_tweakermore::flags::on("blockBreakingCooldownOverride") {
        game.destroy_delay = mod_tweakermore::flags::number("blockBreakingCooldownOverrideValue") as u32;
    }
    mod_tweakermore::stash::put("destroy_delay", game.destroy_delay);
}
