// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
fn dreams_lay(game: &Game<'_>, batch: &mut HudBatch) {
    crate::game::native_hooks::render_frame_pre::fnr_dreams_monitor::lay(game, batch);
}
