// ItemSwapper for Horizon: `gameMode.handleCreativeModeItemAdd(stack, 36 + selected)`. The API's
// creative give only fills free slots, so for that one give the stack goes into the hand.
fn itemswapper_creative(game: &mut Game<'_>, stack: &ItemStack) -> ::core::ops::ControlFlow<Option<ItemStack>> {
    if !mod_itemswapper::itemswapper_take_overwrite() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let before = game.creative_stacks();
    let held = game.selected;
    if let Some(place) = game.inventory.get_mut(held) {
        *place = Some(stack.clone());
    }
    game.send_creative_slots_since(&before);
    ::core::ops::ControlFlow::Break(None)
}
