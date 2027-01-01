fn skill_item_spawn(game: &mut crate::game::Game<'_>, item: &str, count: i32) {
    crate::game::kotost_skilltree::item_spawn(game, item, count);
}
