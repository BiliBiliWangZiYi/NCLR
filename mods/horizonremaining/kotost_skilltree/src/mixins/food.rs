fn skill_food(player: u128, from: i32, to: &mut i32, cancel: &mut bool) {
    crate::game::kotost_skilltree::food_changed(player, from, to, cancel);
}
