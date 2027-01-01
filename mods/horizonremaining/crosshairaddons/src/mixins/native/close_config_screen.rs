// Crosshair Addons for Horizon: closing the screen sets the parent screen again, which for one
// opened from the mod's entry in Options > Mods is that page. Horizon closes a mod's screen to the
// game or the title.
fn crosshairaddons_close_config_screen(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    let ours = game.screen == Screen::Mod && game.native_mod_screen.as_deref() == Some(mod_crosshairaddons::MOD_SCREEN);
    if !ours || !mod_crosshairaddons::take_opened_from_mods_page() {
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
