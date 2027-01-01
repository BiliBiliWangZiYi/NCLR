fn apply_gamma(game: &mut Game<'_>) {
    let gamma = if mod_freecam_lite::gamma_active() {
        mod_freecam_lite::gamma_level() as f32
    } else {
        game.settings.gamma
    };
    if let Some(renderer) = game.renderer.as_mut() {
        renderer.gamma = gamma;
    }
}