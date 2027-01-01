fn tick(value: (), game: &Game<'_>) {
    crate::game::stations::fnr_hit::tick(game);
    value
}
