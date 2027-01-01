// After the game has given every player its skin for the frame.
fn skin_cubes_far(value: (), game: &mut Game<'_>) {
    crate::game::remote::skins::skin_cubes_model::thin(game);
    value
}
