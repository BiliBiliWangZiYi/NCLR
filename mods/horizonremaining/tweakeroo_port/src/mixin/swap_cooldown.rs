// disableItemSwitchRenderCooldown: getItemSwapScale reads full, so a held item rises at once.
fn tw_swap_cooldown(game: &mut Game<'_>) {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    if disabled(dis::ITEM_SWITCH_RENDER_COOLDOWN) {
        game.hand_strength.swap_ticker = i32::MAX / 2;
    }
}
