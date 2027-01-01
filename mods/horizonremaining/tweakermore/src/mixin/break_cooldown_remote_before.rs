// blockBreakingCooldownOverride, on a server's client: the delay before the tick.
fn tm_break_cooldown_remote_before(game: &mut Game<'_>) {
    if let Some(remote) = game.remote.as_ref() {
        mod_tweakermore::stash::put("destroy_delay_remote", remote.destroy_delay);
    }
}
