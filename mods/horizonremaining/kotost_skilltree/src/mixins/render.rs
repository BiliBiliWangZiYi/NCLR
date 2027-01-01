fn skill_render(game: &crate::game::Game<'_>, batch: &mut HudBatch, screen: &crate::game::kst_types::NativeScreenView<'_>) {
    crate::game::kotost_skilltree::render(game, batch, screen);
}
