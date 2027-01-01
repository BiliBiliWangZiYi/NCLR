// For Horizon: see the manifest.
fn buildedit_server_stopping(game: &mut Game<'_>) {
    crate::game::block_edits::buildedit_apply::stopping(game);
}
