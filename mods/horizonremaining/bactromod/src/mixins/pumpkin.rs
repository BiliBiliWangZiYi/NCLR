// `MixinHud`: a carved pumpkin on the head reads as no item. The head comes last in the list.
fn pumpkin(mut value: Vec<String>, game: &Game<'_>) -> Vec<String> {
    if mod_bactromod::pumpkin_overlay_hidden()
        && game.armor[0].as_ref().is_some_and(|stack| {
            &*stack.item == "minecraft:carved_pumpkin"
                && horizon_client::item_sync::equippable(stack, game.res.items())
                    .is_some_and(|e| e.slot == "head" && e.camera_overlay.is_some())
        })
    {
        value.pop();
    }
    value
}
