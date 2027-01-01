// `PlayerMixin`: the charge and the point of the player's own swing.
fn remember_charge(game: &mut Game<'_>, id: i32, distance: f64) {
    crate::game::client_ambient::simpleblood_blood::attack(game, id, distance);
}
