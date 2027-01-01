// `Screen.onClose`: back to the screen the key binds were opened from.
fn close_screen(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    let ours = game.screen == Screen::Mod && game.native_mod_screen.as_deref() == Some(mod_controlling::MODID);
    if !ours {
        return ::core::ops::ControlFlow::Continue(());
    }
    mod_controlling::closed();
    game.set_screen(Screen::Options);
    if game.screen != Screen::Mod {
        game.native_mod_screen = None;
    }
    ::core::ops::ControlFlow::Break(())
}
