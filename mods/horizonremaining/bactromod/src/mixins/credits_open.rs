// The Credits & Attribution button's press: `setScreen(ConfigScreen.getConfigScreen(screen))`.
fn credits_open(game: &mut Game<'_>) -> ::core::ops::ControlFlow<bool> {
    if game.screen != Screen::Options || game.ui.options.page() != horizon_client::options_ui::Page::Credits {
        return ::core::ops::ControlFlow::Continue(());
    }
    let over = game.screen_view_now().is_some_and(|view| mod_bactromod::over_credits_button([view.rect[2], view.rect[3]], view.mouse));
    if !over {
        return ::core::ops::ControlFlow::Continue(());
    }
    game.native_mod_screen = Some(mod_bactromod::MOD_ID.to_owned());
    game.native_replaced_screen = None;
    game.set_screen(Screen::Mod);
    if game.screen == Screen::Mod {
        mod_bactromod::opened_from(mod_bactromod::FROM_CREDITS);
        mod_bactromod::button_sound();
    } else {
        game.native_mod_screen = None;
    }
    ::core::ops::ControlFlow::Break(true)
}
