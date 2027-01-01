// `FeatureCallbackGamma`: one of the two HUD passes runs every frame.
fn tw_gamma_hidden(game: &mut Game<'_>) {
    let gamma = mod_tweakeroo_port::flags::gamma_override().unwrap_or(game.settings.gamma);
    if let Some(renderer) = game.renderer.as_mut() {
        renderer.gamma = gamma;
    }
}
