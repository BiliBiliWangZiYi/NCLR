// `PreviewSplashOverlay`: a whole `LoadingOverlay` over the screen, with its fades.
fn preview_overlay(game: &mut Game<'_>, size: [u32; 2]) {
    let Some(preview) = mod_dark_loading_screen::fade::preview_frame() else { return };
    let mut overlay = horizon_client::level_loading::ReloadOverlay::default();
    let _ = overlay.frame(preview.start, preview.progress / (1.0 - 0.95), mod_dark_loading_screen::fade::ONE_EASE);
    if let Some(finish) = preview.finish {
        overlay.finish(finish);
    }
    let frame = overlay.frame(preview.now, preview.actual, mod_dark_loading_screen::fade::ONE_EASE);
    let mut batch = HudBatch::new(size, game.settings.gui_scale_inputs());
    let (style, logo) = Game::native_loading_overlay_brand(
        game.settings.file.bool("darkMojangStudiosBackground"),
        batch.width,
        batch.height,
        mod_api::LoadingOverlayPhase::Preview,
        frame.progress,
    );
    frame.draw(&mut batch, &game.gui.atlas, &style, &logo);
    game.reload_overlay_draw = Some(batch);
}
