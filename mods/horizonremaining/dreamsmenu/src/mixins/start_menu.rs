// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
// Before the game exists it shows a plain title, which no mod hears of. Its loading screen stays instead.
fn dreams_start_menu(loading: &mut Loading, batch: &mut HudBatch) -> ::core::ops::ControlFlow<()> {
    if !fnr_dreams_start::hides(loading) {
        return ::core::ops::ControlFlow::Continue(());
    }
    let Some(gui) = &loading.gui else { return ::core::ops::ControlFlow::Continue(()) };
    Game::draw_native_loading_overlay(
        batch,
        &gui.atlas,
        loading.progress.line(),
        loading.progress.fraction(),
        loading.settings.file.bool("darkMojangStudiosBackground"),
        mod_api::LoadingOverlayPhase::Startup,
    );
    let (bars, lines) = super::startup_progress::shown();
    horizon_client::level_loading::draw_mod_progress(batch, &gui.atlas, &bars, &lines);
    ::core::ops::ControlFlow::Break(())
}
