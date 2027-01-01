fn tw_command_key(
    game: &mut Game<'_>,
    key: KeyCode,
    shortcut: Option<horizon_client::clipboard::EditShortcut>,
    text: Option<&str>,
) -> ::core::ops::ControlFlow<()> {
    if tw_command_fields_tweakeroo::key(game, key, shortcut, text) {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
