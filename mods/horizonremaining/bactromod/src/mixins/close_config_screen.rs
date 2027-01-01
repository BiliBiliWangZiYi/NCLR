// `onClose` sets the parent screen again.
fn close_config_screen(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    if game.screen != Screen::Mod || game.native_mod_screen.as_deref() != Some(mod_bactromod::MOD_ID) {
        return ::core::ops::ControlFlow::Continue(());
    }
    let from = mod_bactromod::take_opened_from();
    if from == mod_bactromod::FROM_NOWHERE {
        return ::core::ops::ControlFlow::Continue(());
    }
    game.set_screen(Screen::Options);
    if game.screen != Screen::Mod {
        game.native_mod_screen = None;
        if from == mod_bactromod::FROM_MODS_PAGE {
            // the page of settings rows under the screen
            let _ = game.ui.options.back(&mut game.settings);
        }
    }
    ::core::ops::ControlFlow::Break(())
}
