// `mixin/PlayerAttackMixin`
fn attack(game: &mut Game<'_>) {
    crate::game::client_ambient::damage_indicators_game::attack(game);
}
