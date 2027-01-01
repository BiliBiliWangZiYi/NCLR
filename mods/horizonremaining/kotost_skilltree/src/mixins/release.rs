fn skill_release(game: &crate::game::Game<'_>, screen: &crate::game::kst_types::NativeScreenView<'_>, canceled: &mut bool) {
    crate::game::kotost_skilltree::release(game, screen, canceled);
}
