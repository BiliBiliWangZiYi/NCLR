// For Horizon: see the manifest.
fn buildedit_server_level(game: &mut Game<'_>) {
    crate::game::block_edits::buildedit_apply::tick(game);
}
