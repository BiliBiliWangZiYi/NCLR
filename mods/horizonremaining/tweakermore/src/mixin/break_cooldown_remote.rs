// blockBreakingCooldownOverride, on a server's client.
fn tm_break_cooldown_remote(value: bool, game: &mut Game<'_>) -> bool {
    let creative = game.creative;
    if let Some(remote) = game.remote.as_mut() {
        let before = mod_tweakermore::stash::take::<u32>("destroy_delay_remote");
        if creative && remote.destroy_delay == 5 && before != Some(6) && mod_tweakermore::flags::on("blockBreakingCooldownOverride") {
            remote.destroy_delay = mod_tweakermore::flags::number("blockBreakingCooldownOverrideValue") as u32;
        }
    }
    value
}
