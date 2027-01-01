// Jade for Horizon: `ModMenuCompat` gives Mod Menu the config screen. On Horizon the Config
// button of the mod's entry in Options > Mods opens a page of settings rows; for this mod it
// opens the screen instead.
fn jade_open_config(game: &mut Game<'_>, i: usize) -> ::core::ops::ControlFlow<()> {
    let id = mod_jade_port::MOD;
    if game.settings.mods.installed.get(i).is_none_or(|m| m.id != id) {
        return ::core::ops::ControlFlow::Continue(());
    }
    game.native_mod_screen = Some(id.to_owned());
    game.native_replaced_screen = None;
    game.set_screen(Screen::Mod);
    if game.screen != Screen::Mod {
        game.native_mod_screen = None;
    } else {
        mod_jade_port::opened_from_mods();
    }
    ::core::ops::ControlFlow::Break(())
}
