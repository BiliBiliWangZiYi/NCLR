// For Horizon: see the manifest.
fn buildedit_ingame_hold(game: &mut Game<'_>, down: bool) -> ::core::ops::ControlFlow<()> {
    crate::game::remote::buildedit_ingame::hold_attack(game, down)
}
