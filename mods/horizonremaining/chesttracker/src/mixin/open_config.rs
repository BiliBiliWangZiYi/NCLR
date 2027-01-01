// Chest Tracker for Horizon: `ModMenuIntegration` gives Mod Menu the config screen. On Horizon the
// Config button of the mod's entry in Options > Mods opens a page of settings rows; for this mod it
// opens the screen instead.
fn chesttracker_open_config(game: &mut Game<'_>, i: usize) -> ::core::ops::ControlFlow<()> {
    let id = mod_chesttracker::MOD;
    if game.settings.mods.installed.get(i).is_none_or(|m| m.id != id) {
        return ::core::ops::ControlFlow::Continue(());
    }
    game.native_mod_screen = Some(id.to_owned());
    game.native_replaced_screen = None;
    mod_chesttracker::opening_from_mods();
    game.set_screen(Screen::Mod);
    if game.screen != Screen::Mod {
        game.native_mod_screen = None;
        mod_chesttracker::not_opened();
    }
    ::core::ops::ControlFlow::Break(())
}
