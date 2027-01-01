fn extract_entity_in_inventory(
    game: &Game<'_>,
    batch: &mut HudBatch,
    entity: &GuiEntity,
    view: GuiEntityView,
) -> ::core::ops::ControlFlow<Result<(), GuiEntityError>> {
    let Some(state) = mod_paperdoll::client::util::paper_doll_renderer::extracting() else {
        return ::core::ops::ControlFlow::Continue(());
    };
    let GuiEntity::Existing(handle) = entity else {
        return ::core::ops::ControlFlow::Continue(());
    };
    let Some(centre) = view_centre(view) else {
        return ::core::ops::ControlFlow::Break(Err(GuiEntityError::BadView));
    };
    ::core::ops::ControlFlow::Break(game.existing_gui_entity(*handle).map(|mut mob| {
        pose(&mut mob, (state.body_rot, state.body_rot + state.y_rot, state.x_rot, state.camera_x_rot));
        crate::game::perspective::paperdoll_entity::draw(game, batch, mob, view, centre, state.camera_x_rot);
    }))
}
