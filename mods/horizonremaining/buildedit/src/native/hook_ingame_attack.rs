// For Horizon: see the manifest.
fn buildedit_ingame_attack(game: &mut Game<'_>) -> ::core::ops::ControlFlow<bool> {
    crate::game::remote::buildedit_ingame::start_attack(game)
}
