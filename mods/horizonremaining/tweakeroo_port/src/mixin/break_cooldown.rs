// `MixinMultiPlayerGameMode`: no wait before the next block breaks.
fn tw_break_cooldown(game: &mut Game<'_>) {
    if mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::BLOCK_BREAK_COOLDOWN) {
        game.destroy_delay = 0;
    }
}
