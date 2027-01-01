// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
fn dreams_loading(game: &Game<'_>, batch: &mut HudBatch, covered: bool) -> bool {
    if covered {
        crate::game::native_hooks::render_frame_pre::fnr_dreams_space::over(game, batch);
    }
    covered
}
