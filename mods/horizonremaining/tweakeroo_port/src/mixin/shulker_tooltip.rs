// disableShulkerBoxTooltip: a shulker box's contents are not listed.
fn tw_shulker_tooltip(
    game: &Game<'_>,
    stack: &ItemStack,
    nested: bool,
    creative: bool,
    advanced: bool,
    callbacks: bool,
    operation: impl FnOnce(&Game<'_>, &ItemStack, bool, bool, bool, bool) -> Vec<(horizon_client::text::Text, u32)>,
) -> Vec<(horizon_client::text::Text, u32)> {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    if disabled(dis::SHULKER_BOX_TOOLTIP) && stack.item.ends_with("shulker_box") {
        let mut bare = stack.clone();
        bare.data_mut().container.clear();
        return operation(game, &bare, nested, creative, advanced, callbacks);
    }
    operation(game, stack, nested, creative, advanced, callbacks)
}
