// `OpenGuiMixin.upgradeControlScreen`
fn open_screen(game: &mut Game<'_>) {
    use horizon_client::options_ui::Page;
    if game.screen != Screen::Options || game.ui.options.page() != Page::KeyBinds {
        return;
    }
    let names = mod_controlling::KEYS
        .iter()
        .map(|(name, _)| ((*name).to_owned(), horizon_client::keybinds::display_name(name).plain().to_string()))
        .collect();
    // The page under the screen is Controls.
    let _ = game.ui.options.back(&mut game.settings);
    game.native_mod_screen = Some(mod_controlling::MODID.to_owned());
    game.native_replaced_screen = None;
    game.set_screen(Screen::Mod);
    if game.screen != Screen::Mod {
        game.native_mod_screen = None;
    } else {
        mod_controlling::opened(names);
    }
}
