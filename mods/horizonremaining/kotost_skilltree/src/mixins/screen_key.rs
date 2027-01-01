fn skill_screen_key(game: &crate::game::Game<'_>, screen: &crate::game::kst_types::NativeScreenView<'_>, key: &str, canceled: &mut bool) {
    crate::game::kotost_skilltree::screen_key(game, screen, key, canceled);
}
