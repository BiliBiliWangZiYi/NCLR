// `events/ClientTickHandler`
fn client_tick(game: &mut Game<'_>) {
    crate::game::client_ambient::damage_indicators_game::tick(game);
}
