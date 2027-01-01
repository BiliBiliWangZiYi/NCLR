// For Horizon: `DrawContext::entity` with an armor stand type, turned and tilted by the view's look
// as a mob is. Everything else goes to the game's own code.
fn armorposer_draw_stand(
    game: &Game<'_>,
    batch: &mut HudBatch,
    entity: &GuiEntity,
    view: GuiEntityView,
    scratch: &mut Scratch,
) -> ::core::ops::ControlFlow<Result<(), GuiEntityError>> {
    let GuiEntity::Kind { kind, data } = entity else {
        return ::core::ops::ControlFlow::Continue(());
    };
    if kind != "minecraft:armor_stand" {
        return ::core::ops::ControlFlow::Continue(());
    }
    let Some(centre) = view_centre(view) else {
        return ::core::ops::ControlFlow::Break(Err(GuiEntityError::BadView));
    };
    let turned = turn(view.look, centre);
    scratch.verts.clear();
    let height = crate::game::armor_stands::armorposer_preview::vertices(game, data, turned.0, &mut scratch.verts);
    ::core::ops::ControlFlow::Break(match height {
        Some(height) => emit_gui_geometry(batch, scratch, view, centre, height, turned.3, Some(game.glint_frame)),
        None => Err(GuiEntityError::BadData),
    })
}
