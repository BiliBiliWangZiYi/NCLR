// `ModMenuIntegration`: the Config button opens the screen.
fn open_config_screen(game: &mut Game<'_>, i: usize) -> ::core::ops::ControlFlow<()> {
    let id = mod_bactromod::MOD_ID;
    if game.settings.mods.installed.get(i).is_none_or(|m| m.id != id) {
        return ::core::ops::ControlFlow::Continue(());
    }
    game.native_mod_screen = Some(id.to_owned());
    game.native_replaced_screen = None;
    game.set_screen(Screen::Mod);
    if game.screen != Screen::Mod {
        game.native_mod_screen = None;
    } else {
        mod_bactromod::opened_from(mod_bactromod::FROM_MODS_PAGE);
    }
    ::core::ops::ControlFlow::Break(())
}
