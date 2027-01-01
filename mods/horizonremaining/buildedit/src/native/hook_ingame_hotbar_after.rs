// For Horizon: see the manifest.
fn buildedit_ingame_hotbar_after(game: &mut Game<'_>) {
    crate::game::remote::buildedit_ingame::hotbar(game, false)
}
