// `SimpleBloodClient.clientTick`
fn client_tick(game: &mut Game<'_>) {
    crate::game::client_ambient::simpleblood_blood::tick(game);
}
