// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
fn dreams_leave(game: &mut Game<'_>) -> ::core::ops::ControlFlow<Result<()>> {
    if crate::game::native_hooks::render_frame_pre::fnr_dreams_space::leave(game) {
        return ::core::ops::ControlFlow::Break(Ok(()));
    }
    ::core::ops::ControlFlow::Continue(())
}
