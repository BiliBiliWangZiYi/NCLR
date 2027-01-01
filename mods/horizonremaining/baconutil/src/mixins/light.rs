fn session_light(result: (), game: &mut Game<'_>) {
    if game.settings.fullbright_held && mod_baconutil::session_light() {
        if let Some(renderer) = game.renderer.as_mut() {
            renderer.fullbright = true;
        }
    }
    result
}
