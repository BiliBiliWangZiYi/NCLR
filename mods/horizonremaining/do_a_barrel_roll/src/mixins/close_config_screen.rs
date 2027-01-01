// ... and back to the Mods page.
fn close_config_screen(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    let ours = game.screen == Screen::Mod && game.native_mod_screen.as_deref() == Some(mod_do_a_barrel_roll::MOD_ID);
    if !ours || !mod_do_a_barrel_roll::gui::take_opened_from_mods_page() {
        return ::core::ops::ControlFlow::Continue(());
    }
    game.set_screen(Screen::Options);
    if game.screen != Screen::Mod {
        game.native_mod_screen = None;
        let _ = game.ui.options.back(&mut game.settings);
    }
    ::core::ops::ControlFlow::Break(())
}
