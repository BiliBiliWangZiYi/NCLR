fn skill_press(game: &crate::game::Game<'_>, screen: &crate::game::kst_types::NativeScreenView<'_>, button: i32, canceled: &mut bool) {
    crate::game::kotost_skilltree::press(game, screen, button, canceled);
}
