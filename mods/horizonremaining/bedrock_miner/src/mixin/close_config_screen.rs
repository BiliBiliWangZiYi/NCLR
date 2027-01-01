// The config screen opened from Options > Mods goes back to that page.
fn bedrock_miner_close_config_screen(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    let ours = game.screen == Screen::Mod && game.native_mod_screen.as_deref() == Some(mod_bedrock_miner::ID);
    if !ours || !mod_bedrock_miner::take_opened_from_mods_page() {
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
