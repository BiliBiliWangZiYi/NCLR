// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
fn dreams_starting(game: &mut Game<'_>) -> ::core::ops::ControlFlow<Result<bool>> {
    let Some(batch) = crate::game::native_hooks::render_frame_pre::fnr_dreams_space::starting(game) else {
        return ::core::ops::ControlFlow::Continue(());
    };
    match &mut game.renderer {
        Some(renderer) => ::core::ops::ControlFlow::Break(renderer.render(&loading_frame(&batch))),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
