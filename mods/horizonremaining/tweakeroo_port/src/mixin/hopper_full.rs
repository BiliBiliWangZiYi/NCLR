// `MixinHopperBlockEntity` (`stackableShulkersInHopperFix`), `isFullContainer`: a shulker box's
// largest stack counts as one.
fn tweakeroo_hopper_full(game: &mut Game<'_>, view: &View, face: Direction) -> ::core::ops::ControlFlow<bool> {
    if !mod_tweakeroo_port::flags::bool("stackableShulkersInHopperFix") {
        return ::core::ops::ControlFlow::Continue(());
    }
    let mut prepared = None;
    for slot in view.slots_for_face_iter(Some(face)) {
        game.unpack_next_inventory_part(view, slot, &mut prepared);
        let c = game.containers();
        if !c.insertion_item(view, slot).is_some_and(|s| s.item.ends_with("shulker_box") || s.count >= c.max_stack(&s)) {
            return ::core::ops::ControlFlow::Break(false);
        }
    }
    ::core::ops::ControlFlow::Break(true)
}
