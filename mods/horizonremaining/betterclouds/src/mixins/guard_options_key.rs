fn guard_options_key(
    game: &mut Game<'_>,
    key: KeyCode,
) -> ::core::ops::ControlFlow<Result<()>> {
    if ::mod_betterclouds::bridge::is_title_overlay_open() {
        let _ = game.screen_key_pressed(key, false);
        return ::core::ops::ControlFlow::Break(Ok(()));
    }
    ::core::ops::ControlFlow::Continue(())
}
