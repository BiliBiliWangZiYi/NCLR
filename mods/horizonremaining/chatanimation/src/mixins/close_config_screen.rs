// For Horizon: `ClothConfigScreen`'s close sets the parent screen again, which for a screen
// opened from the mod's entry in Options > Mods is that page. Horizon closes a mod's screen to the
// game or the title.
fn close_config_screen(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    let ours = game.screen == Screen::Mod && game.native_mod_screen.as_deref() == Some(mod_chatanimation::chat_animation::MOD_ID);
    if !ours || !mod_chatanimation::chat_animation::take_opened_from_mods_page() {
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
