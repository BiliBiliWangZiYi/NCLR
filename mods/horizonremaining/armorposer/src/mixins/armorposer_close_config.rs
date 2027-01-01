// For Horizon: the config screen's close returns to its parent, the Mods page. Horizon closes a
// mod's screen to the game or the title.
fn armorposer_close_config(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    let ours = game.screen == Screen::Mod && game.native_mod_screen.as_deref() == Some(mod_armorposer::MODID);
    if !ours || !mod_armorposer::take_opened_from_mods_page() {
        return ::core::ops::ControlFlow::Continue(());
    }
    game.set_screen(Screen::Options);
    if game.screen != Screen::Mod {
        game.native_mod_screen = None;
        // the page of settings rows under the screen
        let _ = game.ui.options.back(&mut game.settings);
    }
    ::core::ops::ControlFlow::Break(())
}
