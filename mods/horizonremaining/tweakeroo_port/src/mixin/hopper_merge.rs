// `MixinHopperBlockEntity` (`stackableShulkersInHopperFix`), `canMergeItems`: nothing merges with
// or into a shulker box.
fn tweakeroo_hopper_merge(game: &Game<'_>, view: &View, stack: &ItemStack, slot: usize) -> ::core::ops::ControlFlow<Option<ItemStack>> {
    let taken = mod_tweakeroo_port::flags::bool("stackableShulkersInHopperFix")
        && game.containers().get(view, slot).is_some_and(|there| {
            there.count > 0 && (there.item.ends_with("shulker_box") || stack.item.ends_with("shulker_box"))
        });
    if taken { ::core::ops::ControlFlow::Break(Some(stack.clone())) } else { ::core::ops::ControlFlow::Continue(()) }
}
