// For Horizon: see the manifest.
fn buildedit_ingame_motion(before: (bool, [f64; 3], [f64; 3]), game: &mut Game<'_>, keys: &Keys) -> (bool, [f64; 3], [f64; 3]) {
    crate::game::remote::buildedit_ingame::motion(game, keys);
    before
}
