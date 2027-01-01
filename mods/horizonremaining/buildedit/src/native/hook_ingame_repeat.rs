// For Horizon: see the manifest.
fn buildedit_ingame_repeat(game: &mut Game<'_>, down: bool) {
    crate::game::remote::buildedit_ingame::held_use(game, down);
}
