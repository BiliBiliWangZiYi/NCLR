// `MixinHopperBlockEntity` (`stackableShulkersInHopperFix`), `inventoryFull`: any shulker box
// fills its slot, whatever its count.
fn tweakeroo_hopper_stacked(game: &Game<'_>, view: &View) -> ::core::ops::ControlFlow<bool> {
    if !mod_tweakeroo_port::flags::bool("stackableShulkersInHopperFix") {
        return ::core::ops::ControlFlow::Continue(());
    }
    let c = game.containers();
    ::core::ops::ControlFlow::Break((0..view.len()).all(|slot| {
        c.get(view, slot).is_some_and(|stack| stack.item.ends_with("shulker_box") || stack.count == c.max_stack(stack))
    }))
}
