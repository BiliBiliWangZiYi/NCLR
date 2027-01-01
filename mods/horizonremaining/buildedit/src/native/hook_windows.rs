// For Horizon: see the manifest.
fn buildedit_windows(game: &Game<'_>, batch: &mut HudBatch) {
    crate::game::client_ambient::buildedit_client::windows(game, batch);
}
