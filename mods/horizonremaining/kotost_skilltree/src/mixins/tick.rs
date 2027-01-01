fn skill_tick(game: &mut crate::game::Game<'_>) {
    crate::game::kotost_skilltree::tick(game);
}
