// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
fn dreams_frame(game: &mut Game<'_>, elapsed: Duration, value: ()) {
    crate::game::native_hooks::render_frame_pre::fnr_dreams_menu::frame(game, elapsed);
    value
}
