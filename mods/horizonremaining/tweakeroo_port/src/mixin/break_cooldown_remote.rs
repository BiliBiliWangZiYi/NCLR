// `MixinMultiPlayerGameMode`, on a server's client.
fn tw_break_cooldown_remote(game: &mut Game<'_>) {
    if mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::BLOCK_BREAK_COOLDOWN)
        && let Some(remote) = game.remote.as_mut()
    {
        remote.destroy_delay = 0;
    }
}
